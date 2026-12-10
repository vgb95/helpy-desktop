#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::CStr;
    use std::os::raw::{c_char, c_int, c_void};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{Sample, SampleFormat};

    use crate::audio::wav::{downmix_to_mono, resample_linear};
    use crate::audio::{
        compute_rms, AudioCapturer, AudioFrame, AudioLevels, FRAME_DURATION_MS,
        SAMPLES_PER_FRAME, TARGET_SAMPLE_RATE_HZ,
    };
    use crate::domain::Speaker;
    use crate::error::{HelpyError, HelpyResult};

    type SckAudioCallback =
        unsafe extern "C" fn(samples: *const f32, len: usize, user_data: *mut c_void);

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

    struct SckCallbackContext {
        accumulator: Mutex<FrameAccumulator>,
    }

    unsafe extern "C" fn sck_audio_trampoline(
        samples: *const f32,
        len: usize,
        user_data: *mut c_void,
    ) {
        if samples.is_null() || len == 0 || user_data.is_null() {
            return;
        }
        let ctx = &*(user_data as *const SckCallbackContext);
        let slice = std::slice::from_raw_parts(samples, len);
        if let Ok(mut acc) = ctx.accumulator.lock() {
            acc.push_mono_16khz(slice);
        }
    }

    /// Dual-channel macOS audio capturer using `cpal` for microphone (`Speaker::Me`)
    /// and ScreenCaptureKit FFI for system audio (`Speaker::Others`).
    pub struct MacOsAudioCapturer {
        capture_system_audio: bool,
        running: Arc<AtomicBool>,
        mic_rms_bits: Arc<AtomicU32>,
        system_rms_bits: Arc<AtomicU32>,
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
                mic_stop_tx: None,
                mic_thread: None,
                sck_ctx_ptr: None,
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
                            device.build_input_stream(
                                &stream_config,
                                move |data: &[f32], _| {
                                    let mono = downmix_to_mono(data, channels);
                                    let resampled =
                                        resample_linear(&mono, sample_rate, TARGET_SAMPLE_RATE_HZ);
                                    if let Ok(mut guard) = acc_c.lock() {
                                        guard.push_mono_16khz(&resampled);
                                    }
                                },
                                err_fn,
                                None,
                            )
                        }
                        SampleFormat::I16 => {
                            let acc_c = Arc::clone(&acc);
                            device.build_input_stream(
                                &stream_config,
                                move |data: &[i16], _| {
                                    let floats: Vec<f32> =
                                        data.iter().map(|&s| s.to_sample::<f32>()).collect();
                                    let mono = downmix_to_mono(&floats, channels);
                                    let resampled =
                                        resample_linear(&mono, sample_rate, TARGET_SAMPLE_RATE_HZ);
                                    if let Ok(mut guard) = acc_c.lock() {
                                        guard.push_mono_16khz(&resampled);
                                    }
                                },
                                err_fn,
                                None,
                            )
                        }
                        SampleFormat::U16 => {
                            let acc_c = Arc::clone(&acc);
                            device.build_input_stream(
                                &stream_config,
                                move |data: &[u16], _| {
                                    let floats: Vec<f32> =
                                        data.iter().map(|&s| s.to_sample::<f32>()).collect();
                                    let mono = downmix_to_mono(&floats, channels);
                                    let resampled =
                                        resample_linear(&mono, sample_rate, TARGET_SAMPLE_RATE_HZ);
                                    if let Ok(mut guard) = acc_c.lock() {
                                        guard.push_mono_16khz(&resampled);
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
                self.running.store(true, Ordering::Release);
                return Ok(());
            }

            let sck_ctx = Box::new(SckCallbackContext {
                accumulator: Mutex::new(FrameAccumulator::new(
                    Speaker::Others,
                    Arc::clone(&self.system_rms_bits),
                    frame_tx,
                )),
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
                self.running.store(true, Ordering::Release);
                return Ok(());
            }

            self.sck_ctx_ptr = Some(ctx_ptr);
            self.running.store(true, Ordering::Release);
            Ok(())
        }

        fn stop(&mut self) -> HelpyResult<()> {
            unsafe {
                if helpy_sck_is_running() || self.sck_ctx_ptr.is_some() {
                    helpy_sck_stop();
                }
            }
            if let Some(ptr) = self.sck_ctx_ptr.take() {
                unsafe {
                    drop(Box::from_raw(ptr));
                }
            }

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
