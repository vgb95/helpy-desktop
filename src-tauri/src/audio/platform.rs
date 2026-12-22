#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::CStr;
    use std::os::raw::{c_char, c_int, c_void};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex, Once};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{Sample, SampleFormat};

    use crate::audio::wav::{downmix_to_mono_into, resample_linear_into};
    use crate::audio::{
        compute_rms, AudioCapturer, AudioFrame, AudioLevels, FRAME_DURATION_MS,
        SAMPLES_PER_FRAME, TARGET_SAMPLE_RATE_HZ,
    };
    use crate::domain::Speaker;
    use crate::error::{HelpyError, HelpyResult};

    type SckAudioCallback = unsafe extern "C" fn(
        samples: *const f32,
        len: usize,
        sample_rate: f64,
        user_data: *mut c_void,
    );

    /// If ScreenCaptureKit reports running but delivers no audio buffer for this long,
    /// the system channel is reported inactive instead of pretending to capture.
    const SCK_AUDIO_WATCHDOG_TIMEOUT_MS: u64 = 5_000;

    extern "C" {
        fn helpy_sck_start(
            callback: SckAudioCallback,
            user_data: *mut c_void,
            err_buf: *mut c_char,
            err_buf_len: usize,
        ) -> c_int;
        fn helpy_sck_stop();
        fn helpy_sck_is_running() -> bool;
        fn helpy_sck_preflight_access() -> c_int;
        fn helpy_sck_request_access_once() -> c_int;
        fn helpy_mic_auth_status() -> c_int;
        fn helpy_mic_request_auth() -> c_int;
    }

    pub fn macos_mic_auth_status() -> i32 {
        unsafe { helpy_mic_auth_status() }
    }

    pub fn macos_mic_request_auth() -> i32 {
        unsafe { helpy_mic_request_auth() }
    }

    pub fn macos_sck_preflight_access() -> bool {
        unsafe { helpy_sck_preflight_access() == 1 }
    }

    pub fn macos_sck_request_access_once() -> bool {
        unsafe { helpy_sck_request_access_once() == 1 }
    }

    struct FrameAccumulator {
        speaker: Speaker,
        pending: Vec<f32>,
        frame_index: u64,
        rms_bits: Arc<AtomicU32>,
        tx: Sender<AudioFrame>,
    }

    impl FrameAccumulator {
        fn new(speaker: Speaker, rms_bits: Arc<AtomicU32>, tx: Sender<AudioFrame>) -> Self {
            Self {
                speaker,
                pending: Vec::with_capacity(SAMPLES_PER_FRAME * 2),
                frame_index: 0,
                rms_bits,
                tx,
            }
        }

        fn push_mono_16khz(&mut self, samples: &[f32]) {
            if samples.is_empty() {
                return;
            }
            self.pending.extend_from_slice(samples);
            while self.pending.len() >= SAMPLES_PER_FRAME {
                let frame_samples: Vec<f32> = self.pending.drain(..SAMPLES_PER_FRAME).collect();
                let rms = compute_rms(&frame_samples);
                self.rms_bits.store(rms.to_bits(), Ordering::Release);
                let frame = AudioFrame {
                    speaker: self.speaker,
                    samples: frame_samples,
                    timestamp_ms: self.frame_index * FRAME_DURATION_MS,
                };
                if self.tx.send(frame).is_err() {
                    break;
                }
                self.frame_index += 1;
            }
        }
    }

    /// Reusable conversion buffers for the microphone callback so the realtime
    /// audio thread does not allocate on every buffer.
    struct MicProcessor {
        channels: usize,
        source_rate: u32,
        raw: Vec<f32>,
        mono: Vec<f32>,
        resampled: Vec<f32>,
    }

    impl MicProcessor {
        fn new(channels: usize, source_rate: u32) -> Self {
            Self {
                channels,
                source_rate,
                raw: Vec::new(),
                mono: Vec::new(),
                resampled: Vec::new(),
            }
        }

        fn process_f32(&mut self, data: &[f32]) -> &[f32] {
            downmix_to_mono_into(data, self.channels, &mut self.mono);
            resample_linear_into(
                &self.mono,
                self.source_rate,
                TARGET_SAMPLE_RATE_HZ,
                &mut self.resampled,
            );
            &self.resampled
        }

        fn process_i16(&mut self, data: &[i16]) -> &[f32] {
            self.raw.clear();
            self.raw.extend(data.iter().map(|&s| s.to_sample::<f32>()));
            self.process_raw()
        }

        fn process_u16(&mut self, data: &[u16]) -> &[f32] {
            self.raw.clear();
            self.raw.extend(data.iter().map(|&s| s.to_sample::<f32>()));
            self.process_raw()
        }

        fn process_raw(&mut self) -> &[f32] {
            downmix_to_mono_into(&self.raw, self.channels, &mut self.mono);
            resample_linear_into(
                &self.mono,
                self.source_rate,
                TARGET_SAMPLE_RATE_HZ,
                &mut self.resampled,
            );
            &self.resampled
        }
    }

    /// State owned by one ScreenCaptureKit audio callback context.
    struct SckState {
        accumulator: FrameAccumulator,
        /// Reused resampling buffer so the audio callback does not allocate per buffer.
        scratch: Vec<f32>,
    }

    struct SckCallbackContext {
        state: Mutex<SckState>,
        frames: Arc<AtomicU64>,
    }

    /// Tracks whether the system stream is actually delivering audio buffers.
    struct SckWatchdog {
        last_frames: u64,
        last_activity: Instant,
    }

    /// True when no ScreenCaptureKit audio buffer arrived for `SCK_AUDIO_WATCHDOG_TIMEOUT_MS`.
    fn sck_audio_watchdog_stalled(idle: Duration) -> bool {
        idle > Duration::from_millis(SCK_AUDIO_WATCHDOG_TIMEOUT_MS)
    }

    fn sck_source_sample_rate(sample_rate: f64) -> u32 {
        if sample_rate.is_finite() && sample_rate > 0.0 {
            return sample_rate.round() as u32;
        }
        static WARNED: Once = Once::new();
        WARNED.call_once(|| {
            tracing::warn!(
                sample_rate,
                "ScreenCaptureKit reported an invalid sample rate; assuming 16 kHz"
            );
        });
        TARGET_SAMPLE_RATE_HZ
    }

    unsafe extern "C" fn sck_audio_trampoline(
        samples: *const f32,
        len: usize,
        sample_rate: f64,
        user_data: *mut c_void,
    ) {
        if samples.is_null() || len == 0 || user_data.is_null() {
            return;
        }
        let ctx = &*(user_data as *const SckCallbackContext);
        ctx.frames.fetch_add(1, Ordering::AcqRel);

        let source_rate = sck_source_sample_rate(sample_rate);
        let slice = std::slice::from_raw_parts(samples, len);
        if let Ok(mut state) = ctx.state.lock() {
            let SckState {
                accumulator,
                scratch,
            } = &mut *state;
            if source_rate == TARGET_SAMPLE_RATE_HZ {
                accumulator.push_mono_16khz(slice);
            } else {
                resample_linear_into(slice, source_rate, TARGET_SAMPLE_RATE_HZ, scratch);
                accumulator.push_mono_16khz(scratch);
            }
        }
    }

    /// Dual-channel macOS audio capturer using `cpal` for microphone (`Speaker::Me`)
    /// and ScreenCaptureKit FFI for system audio (`Speaker::Others`).
    pub struct MacOsAudioCapturer {
        capture_system_audio: bool,
        running: Arc<AtomicBool>,
        mic_rms_bits: Arc<AtomicU32>,
        system_rms_bits: Arc<AtomicU32>,
        /// ScreenCaptureKit started successfully and has not been stopped.
        sck_started: Arc<AtomicBool>,
        /// Why system audio is unavailable, kept so callers can surface it.
        system_audio_error: Option<String>,
        sck_frames: Arc<AtomicU64>,
        sck_watchdog: Mutex<SckWatchdog>,
        mic_stop_tx: Option<Sender<()>>,
        mic_thread: Option<JoinHandle<()>>,
        sck_ctx_ptr: Option<*mut SckCallbackContext>,
    }

    // Safety: `sck_ctx_ptr` is exclusively owned by `MacOsAudioCapturer`, passed to the C shim
    // while running, and only reclaimed after `helpy_sck_stop()` completes synchronously.
    unsafe impl Send for MacOsAudioCapturer {}
    unsafe impl Sync for MacOsAudioCapturer {}

    impl Default for MacOsAudioCapturer {
        fn default() -> Self {
            Self::new()
        }
    }

    impl MacOsAudioCapturer {
        pub fn new() -> Self {
            Self::with_mode(true)
        }

        pub fn new_mic_only() -> Self {
            Self::with_mode(false)
        }

        fn with_mode(capture_system_audio: bool) -> Self {
            Self {
                capture_system_audio,
                running: Arc::new(AtomicBool::new(false)),
                mic_rms_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
                system_rms_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
                sck_started: Arc::new(AtomicBool::new(false)),
                system_audio_error: None,
                sck_frames: Arc::new(AtomicU64::new(0)),
                sck_watchdog: Mutex::new(SckWatchdog {
                    last_frames: 0,
                    last_activity: Instant::now(),
                }),
                mic_stop_tx: None,
                mic_thread: None,
                sck_ctx_ptr: None,
            }
        }

        /// Number of ScreenCaptureKit audio buffers received since start (watchdog input).
        pub fn system_audio_frames(&self) -> u64 {
            self.sck_frames.load(Ordering::Acquire)
        }

        /// Reason the system audio channel is unavailable, if ScreenCaptureKit failed.
        pub fn system_audio_error(&self) -> Option<&str> {
            self.system_audio_error.as_deref()
        }

        /// Computes whether the system channel is genuinely capturing right now.
        fn system_audio_active_now(&self) -> bool {
            if !self.capture_system_audio || !self.sck_started.load(Ordering::Acquire) {
                return false;
            }
            let running = unsafe { helpy_sck_is_running() };
            let frames = self.sck_frames.load(Ordering::Acquire);
            let stalled = match self.sck_watchdog.lock() {
                Ok(mut watchdog) => {
                    if watchdog.last_frames != frames {
                        watchdog.last_frames = frames;
                        watchdog.last_activity = Instant::now();
                    }
                    sck_audio_watchdog_stalled(watchdog.last_activity.elapsed())
                }
                Err(_) => false,
            };
            running && !stalled
        }

        fn reset_sck_watchdog(&self) {
            self.sck_frames.store(0, Ordering::Release);
            if let Ok(mut watchdog) = self.sck_watchdog.lock() {
                watchdog.last_frames = 0;
                watchdog.last_activity = Instant::now();
            }
        }

        fn start_mic_thread(
            &mut self,
            frame_tx: Sender<AudioFrame>,
        ) -> HelpyResult<()> {
            let (init_tx, init_rx) = mpsc::channel::<HelpyResult<()>>();
            let (stop_tx, stop_rx) = mpsc::channel::<()>();
            let mic_rms_bits = Arc::clone(&self.mic_rms_bits);

            let handle = thread::Builder::new()
                .name("helpy-macos-mic".to_string())
                .spawn(move || {
                    let host = cpal::default_host();
                    let Some(device) = host.default_input_device() else {
                        let _ = init_tx.send(Err(HelpyError::Audio(
                            "no default microphone input device found".to_string(),
                        )));
                        return;
                    };

                    let supported = match device.default_input_config() {
                        Ok(cfg) => cfg,
                        Err(e) => {
                            let _ = init_tx.send(Err(HelpyError::Audio(format!(
                                "failed to query default input config: {e}"
                            ))));
                            return;
                        }
                    };

                    let channels = usize::from(supported.channels().max(1));
                    let sample_rate = supported.sample_rate().0;
                    let sample_format = supported.sample_format();
                    tracing::info!(
                        device = %device.name().unwrap_or_else(|_| "unknown".to_string()),
                        sample_rate,
                        channels,
                        format = ?sample_format,
                        "opened microphone input device"
                    );
                    let stream_config: cpal::StreamConfig = supported.into();

                    let acc = Arc::new(Mutex::new(FrameAccumulator::new(
                        Speaker::Me,
                        mic_rms_bits,
                        frame_tx,
                    )));

                    let err_fn = |err| {
                        tracing::error!("microphone input stream error: {err}");
                    };

                    let stream_res = match sample_format {
                        SampleFormat::F32 => {
                            let acc_c = Arc::clone(&acc);
                            let mut proc = MicProcessor::new(channels, sample_rate);
                            device.build_input_stream(
                                &stream_config,
                                move |data: &[f32], _| {
                                    let processed = proc.process_f32(data);
                                    if let Ok(mut guard) = acc_c.lock() {
                                        guard.push_mono_16khz(processed);
                                    }
                                },
                                err_fn,
                                None,
                            )
                        }
                        SampleFormat::I16 => {
                            let acc_c = Arc::clone(&acc);
                            let mut proc = MicProcessor::new(channels, sample_rate);
                            device.build_input_stream(
                                &stream_config,
                                move |data: &[i16], _| {
                                    let processed = proc.process_i16(data);
                                    if let Ok(mut guard) = acc_c.lock() {
                                        guard.push_mono_16khz(processed);
                                    }
                                },
                                err_fn,
                                None,
                            )
                        }
                        SampleFormat::U16 => {
                            let acc_c = Arc::clone(&acc);
                            let mut proc = MicProcessor::new(channels, sample_rate);
                            device.build_input_stream(
                                &stream_config,
                                move |data: &[u16], _| {
                                    let processed = proc.process_u16(data);
                                    if let Ok(mut guard) = acc_c.lock() {
                                        guard.push_mono_16khz(processed);
                                    }
                                },
                                err_fn,
                                None,
                            )
                        }
                        other => {
                            let _ = init_tx.send(Err(HelpyError::Audio(format!(
                                "unsupported microphone sample format: {other:?}"
                            ))));
                            return;
                        }
                    };

                    let stream = match stream_res {
                        Ok(s) => s,
                        Err(e) => {
                            let _ = init_tx.send(Err(HelpyError::Audio(format!(
                                "failed to build microphone input stream: {e}"
                            ))));
                            return;
                        }
                    };

                    if let Err(e) = stream.play() {
                        let _ = init_tx.send(Err(HelpyError::Audio(format!(
                            "failed to start microphone input stream: {e}"
                        ))));
                        return;
                    }

                    let _ = init_tx.send(Ok(()));
                    let _ = stop_rx.recv();
                    drop(stream);
                })
                .map_err(|e| HelpyError::Audio(format!("failed to spawn mic thread: {e}")))?;

            match init_rx.recv() {
                Ok(Ok(())) => {
                    self.mic_stop_tx = Some(stop_tx);
                    self.mic_thread = Some(handle);
                    Ok(())
                }
                Ok(Err(err)) => {
                    let _ = handle.join();
                    Err(err)
                }
                Err(_) => {
                    let _ = handle.join();
                    Err(HelpyError::Audio(
                        "microphone initialization thread exited unexpectedly".to_string(),
                    ))
                }
            }
        }
    }

    impl AudioCapturer for MacOsAudioCapturer {
        fn start(&mut self, frame_tx: Sender<AudioFrame>) -> HelpyResult<()> {
            if self.running.load(Ordering::Acquire) {
                return Err(HelpyError::Audio(
                    "MacOsAudioCapturer is already running".to_string(),
                ));
            }

            self.start_mic_thread(frame_tx.clone())?;

            if !self.capture_system_audio {
                self.sck_ctx_ptr = None;
                self.sck_started.store(false, Ordering::Release);
                self.system_audio_error = None;
                self.running.store(true, Ordering::Release);
                return Ok(());
            }

            self.reset_sck_watchdog();
            let sck_ctx = Box::new(SckCallbackContext {
                state: Mutex::new(SckState {
                    accumulator: FrameAccumulator::new(
                        Speaker::Others,
                        Arc::clone(&self.system_rms_bits),
                        frame_tx,
                    ),
                    scratch: Vec::new(),
                }),
                frames: Arc::clone(&self.sck_frames),
            });
            let ctx_ptr = Box::into_raw(sck_ctx);

            let mut err_buf = [0 as c_char; 512];
            let rc = unsafe {
                helpy_sck_start(
                    sck_audio_trampoline,
                    ctx_ptr as *mut c_void,
                    err_buf.as_mut_ptr(),
                    err_buf.len(),
                )
            };

            if rc != 0 {
                // Reclaim SCK context and continue capturing live microphone audio even when
                // Screen Recording permission has not been granted yet.
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                let msg = unsafe {
                    CStr::from_ptr(err_buf.as_ptr())
                        .to_string_lossy()
                        .into_owned()
                };
                tracing::warn!(
                    rc = rc,
                    reason = %msg,
                    "ScreenCaptureKit system audio unavailable; continuing with live microphone capture"
                );
                self.sck_ctx_ptr = None;
                self.sck_started.store(false, Ordering::Release);
                self.system_audio_error = Some(msg);
                self.running.store(true, Ordering::Release);
                return Ok(());
            }

            self.sck_ctx_ptr = Some(ctx_ptr);
            self.sck_started.store(true, Ordering::Release);
            self.system_audio_error = None;
            // Anchor the watchdog at the moment capture actually succeeded.
            self.reset_sck_watchdog();
            self.running.store(true, Ordering::Release);
            Ok(())
        }

        fn stop(&mut self) -> HelpyResult<()> {
            // The Objective-C shim drains the ScreenCaptureKit audio queue before
            // returning, so no callback can still dereference `sck_ctx_ptr` after this.
            unsafe {
                helpy_sck_stop();
            }
            if let Some(ptr) = self.sck_ctx_ptr.take() {
                unsafe {
                    drop(Box::from_raw(ptr));
                }
            }
            self.sck_started.store(false, Ordering::Release);
            self.reset_sck_watchdog();

            if let Some(stop_tx) = self.mic_stop_tx.take() {
                let _ = stop_tx.send(());
            }
            if let Some(handle) = self.mic_thread.take() {
                let _ = handle.join();
            }

            self.running.store(false, Ordering::Release);
            self.mic_rms_bits.store(0.0f32.to_bits(), Ordering::Release);
            self.system_rms_bits
                .store(0.0f32.to_bits(), Ordering::Release);
            Ok(())
        }

        fn levels(&self) -> AudioLevels {
            AudioLevels {
                mic_rms: f32::from_bits(self.mic_rms_bits.load(Ordering::Acquire)),
                system_rms: f32::from_bits(self.system_rms_bits.load(Ordering::Acquire)),
                system_audio_active: self.system_audio_active_now(),
            }
        }

        fn is_running(&self) -> bool {
            self.running.load(Ordering::Acquire)
        }
    }

    impl Drop for MacOsAudioCapturer {
        fn drop(&mut self) {
            let _ = self.stop();
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn frame_accumulator_emits_480_sample_frames_with_30ms_timestamps() {
            let (tx, rx) = mpsc::channel();
            let rms = Arc::new(AtomicU32::new(0));
            let mut acc = FrameAccumulator::new(Speaker::Me, Arc::clone(&rms), tx);
            acc.push_mono_16khz(&[0.5f32; 960]);

            let first = rx.recv().expect("first frame");
            let second = rx.recv().expect("second frame");
            assert_eq!(first.samples.len(), SAMPLES_PER_FRAME);
            assert_eq!(second.samples.len(), SAMPLES_PER_FRAME);
            assert_eq!(first.timestamp_ms, 0);
            assert_eq!(second.timestamp_ms, FRAME_DURATION_MS);
            assert!((f32::from_bits(rms.load(Ordering::Acquire)) - 0.5).abs() < 1e-6);
        }

        #[test]
        fn watchdog_flags_a_running_stream_only_after_the_timeout_without_buffers() {
            assert!(!sck_audio_watchdog_stalled(Duration::ZERO));
            assert!(!sck_audio_watchdog_stalled(Duration::from_millis(
                SCK_AUDIO_WATCHDOG_TIMEOUT_MS
            )));
            assert!(sck_audio_watchdog_stalled(Duration::from_millis(
                SCK_AUDIO_WATCHDOG_TIMEOUT_MS + 1
            )));
        }

        #[test]
        fn mic_processor_downmixes_and_resamples_to_16khz_mono() {
            let mut proc = MicProcessor::new(2, 48_000);
            // 2400 stereo frames of L=+0.5 / R=-0.5 average to silence.
            let stereo: Vec<f32> = (0..4_800)
                .map(|i| if i % 2 == 0 { 0.5 } else { -0.5 })
                .collect();
            let out = proc.process_f32(&stereo);
            assert_eq!(out.len(), 800); // 2400 frames * 16000 / 48000
            assert!(out.iter().all(|s| s.abs() < 1e-6));

            // A shorter second buffer must not leak stale samples from the first one.
            let out = proc.process_f32(&stereo[..480]);
            assert_eq!(out.len(), 80);
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::{
    macos_mic_auth_status, macos_mic_request_auth, macos_sck_preflight_access,
    macos_sck_request_access_once, MacOsAudioCapturer,
};

#[cfg(target_os = "macos")]
pub type PlatformAudioCapturer = MacOsAudioCapturer;

#[cfg(target_os = "windows")]
mod windows {
    use std::sync::mpsc::Sender;

    use crate::audio::{AudioCapturer, AudioFrame, AudioLevels};
    use crate::error::{HelpyError, HelpyResult};

    /// Windows WASAPI loopback audio capturer adapter stub (scheduled post-MVP).
    #[derive(Debug, Default)]
    pub struct WindowsAudioCapturer;

    impl WindowsAudioCapturer {
        pub fn new() -> Self {
            Self
        }

        pub fn new_mic_only() -> Self {
            Self
        }
    }

    impl AudioCapturer for WindowsAudioCapturer {
        fn start(&mut self, _frame_tx: Sender<AudioFrame>) -> HelpyResult<()> {
            Err(HelpyError::Audio(
                "Windows WASAPI loopback audio capture is not implemented in MVP v0.1".to_string(),
            ))
        }

        fn stop(&mut self) -> HelpyResult<()> {
            Ok(())
        }

        fn levels(&self) -> AudioLevels {
            AudioLevels::default()
        }

        fn is_running(&self) -> bool {
            false
        }
    }
}

#[cfg(target_os = "windows")]
pub use windows::WindowsAudioCapturer;

#[cfg(target_os = "windows")]
pub type PlatformAudioCapturer = WindowsAudioCapturer;

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::mpsc::Sender;

    use crate::audio::{AudioCapturer, AudioFrame, AudioLevels};
    use crate::error::{HelpyError, HelpyResult};

    /// Linux PipeWire audio capturer adapter stub (scheduled post-MVP).
    #[derive(Debug, Default)]
    pub struct LinuxAudioCapturer;

    impl LinuxAudioCapturer {
        pub fn new() -> Self {
            Self
        }

        pub fn new_mic_only() -> Self {
            Self
        }
    }

    impl AudioCapturer for LinuxAudioCapturer {
        fn start(&mut self, _frame_tx: Sender<AudioFrame>) -> HelpyResult<()> {
            Err(HelpyError::Audio(
                "Linux PipeWire audio capture is not implemented in MVP v0.1".to_string(),
            ))
        }

        fn stop(&mut self) -> HelpyResult<()> {
            Ok(())
        }

        fn levels(&self) -> AudioLevels {
            AudioLevels::default()
        }

        fn is_running(&self) -> bool {
            false
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::LinuxAudioCapturer;

#[cfg(target_os = "linux")]
pub type PlatformAudioCapturer = LinuxAudioCapturer;
