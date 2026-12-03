use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::audio::{compute_rms, write_16khz_mono_wav};
use crate::domain::Speaker;
use crate::error::{HelpyError, HelpyResult};
use crate::inference::vad::SpeechBurst;

/// Supported local Whisper quantized model variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WhisperModelVariant {
    #[default]
    LargeV3TurboQ5,
    SmallQ5,
}

impl WhisperModelVariant {
    /// Returns the canonical identifier used by local Whisper backends.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LargeV3TurboQ5 => "large-v3-turbo-q5_0",
            Self::SmallQ5 => "small-q5_0",
        }
    }
}

/// Supported local Whisper CLI backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WhisperBackend {
    #[default]
    WhisperCpp,
    MlxWhisper,
}

/// Local speech-to-text transcription interface with explicit load/unload lifecycle.
pub trait SttEngine: Send + Sync {
    /// Prepares or loads the STT model for transcription during `RECORDING`.
    fn load(&mut self) -> HelpyResult<()>;

    /// Returns `true` while the STT model handle is active.
    fn is_loaded(&self) -> bool;

    /// Transcribes a voiced `SpeechBurst` into English/UTF-8 transcript text.
    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String>;

    /// Unloads the STT model handle and frees associated runtime buffers on Stop.
    fn unload(&mut self);
}

/// Active runtime handle for `WhisperLocalStt`, dropped completely on `unload()`.
#[derive(Debug, Clone)]
struct LoadedWhisperHandle {
    binary_path: PathBuf,
    model_path: Option<PathBuf>,
    backend: WhisperBackend,
    variant: WhisperModelVariant,
    language: String,
}

/// Local Whisper STT engine supporting `whisper.cpp` CLI or `mlx_whisper` on Apple Silicon.
#[derive(Debug, Clone)]
pub struct WhisperLocalStt {
    pub variant: WhisperModelVariant,
    pub backend: WhisperBackend,
    pub binary_path: PathBuf,
    pub model_path: Option<PathBuf>,
    pub language: String,
    active_handle: Option<LoadedWhisperHandle>,
}

impl WhisperLocalStt {
    /// Creates a `WhisperLocalStt` driver configured for the chosen backend and model variant.
    pub fn new(
        variant: WhisperModelVariant,
        backend: WhisperBackend,
        binary_path: impl Into<PathBuf>,
        model_path: Option<PathBuf>,
    ) -> Self {
        Self {
            variant,
            backend,
            binary_path: binary_path.into(),
            model_path,
            language: "auto".to_string(),
            active_handle: None,
        }
    }

    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        self.language = language.into();
        self
    }

    fn validate_paths(&self) -> HelpyResult<()> {
        if self.binary_path.as_os_str().is_empty() || !self.binary_path.exists() {
            return Err(HelpyError::Inference(format!(
                "Whisper binary not found at {}",
                self.binary_path.display()
            )));
        }
        if self.backend == WhisperBackend::WhisperCpp {
            let model_path = self.model_path.as_ref().ok_or_else(|| {
                HelpyError::Validation(
                    "whisper.cpp backend requires an explicit GGML/GGUF model path".to_string(),
                )
            })?;
            if !model_path.exists() {
                return Err(HelpyError::Inference(format!(
                    "Whisper model file not found at {}",
                    model_path.display()
                )));
            }
        }
        Ok(())
    }
}

impl SttEngine for WhisperLocalStt {
    fn load(&mut self) -> HelpyResult<()> {
        self.validate_paths()?;
        self.active_handle = Some(LoadedWhisperHandle {
            binary_path: self.binary_path.clone(),
            model_path: self.model_path.clone(),
            backend: self.backend,
            variant: self.variant,
            language: self.language.clone(),
        });
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.active_handle.is_some()
    }

    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String> {
        let handle = self.active_handle.as_ref().ok_or_else(|| {
            HelpyError::Inference("WhisperLocalStt cannot transcribe before load()".to_string())
        })?;
        if burst.samples.is_empty() {
            return Ok(String::new());
        }

        let temp_wav = NamedTempFile::new().map_err(|e| {
            HelpyError::Inference(format!("failed to create temporary WAV file: {e}"))
        })?;
        write_16khz_mono_wav(temp_wav.path(), &burst.samples)?;

        let mut cmd = Command::new(&handle.binary_path);
        match handle.backend {
            WhisperBackend::WhisperCpp => {
                let model = handle.model_path.as_ref().ok_or_else(|| {
                    HelpyError::Inference("missing whisper.cpp model path".to_string())
                })?;
                cmd.arg("-m")
                    .arg(model)
                    .arg("-f")
                    .arg(temp_wav.path())
                    .arg("-l")
                    .arg(&handle.language)
                    .arg("-nt");
            }
            WhisperBackend::MlxWhisper => {
                let model_arg = handle
                    .model_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| handle.variant.as_str().to_string());
                cmd.arg(temp_wav.path())
                    .arg("--model")
                    .arg(model_arg)
                    .arg("--output-format")
                    .arg("txt");
                if handle.language != "auto" {
                    cmd.arg("--language").arg(&handle.language);
                }
            }
        }

        let output = cmd.output().map_err(|e| {
            HelpyError::Inference(format!(
                "failed to execute local Whisper binary {}: {e}",
                handle.binary_path.display()
            ))
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(HelpyError::Inference(format!(
                "Whisper process exited with {}: {}",
                output.status,
                stderr.trim()
            )));
        }

        let transcript = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok(transcript)
    }

    fn unload(&mut self) {
        self.active_handle = None;
    }
}

/// Deterministic offline STT engine for CI and integration tests.
#[derive(Debug)]
pub struct DeterministicMockStt {
    pub variant: WhisperModelVariant,
    loaded: bool,
    transcribe_calls: usize,
    internal_buffer: Vec<f32>,
}

impl Default for DeterministicMockStt {
    fn default() -> Self {
        Self::new(WhisperModelVariant::LargeV3TurboQ5)
    }
}

impl DeterministicMockStt {
    pub fn new(variant: WhisperModelVariant) -> Self {
        Self {
            variant,
            loaded: false,
            transcribe_calls: 0,
            internal_buffer: Vec::new(),
        }
    }

    /// Returns the number of bursts transcribed since creation.
    pub fn transcribe_calls(&self) -> usize {
        self.transcribe_calls
    }

    /// Returns the current capacity/length of the internal mock scratch buffer.
    pub fn buffer_len(&self) -> usize {
        self.internal_buffer.len()
    }
}

impl SttEngine for DeterministicMockStt {
    fn load(&mut self) -> HelpyResult<()> {
        self.loaded = true;
        Ok(())
    }

    fn is_loaded(&self) -> bool {
        self.loaded
    }

    fn transcribe(&mut self, burst: &SpeechBurst) -> HelpyResult<String> {
        if !self.loaded {
            return Err(HelpyError::Inference(
                "DeterministicMockStt cannot transcribe while unloaded".to_string(),
            ));
        }
        if burst.samples.is_empty() {
            return Ok(String::new());
        }

        self.internal_buffer.clear();
        self.internal_buffer.extend_from_slice(&burst.samples);
        self.transcribe_calls += 1;

        let rms = compute_rms(&self.internal_buffer);
        let duration_ms = burst.end_ms.saturating_sub(burst.start_ms);
        let topic = match burst.speaker {
            Speaker::Me => "confirmed roadmap scope and engineering tasks",
            Speaker::Others => "reviewed quarterly budget and release timeline",
        };
        Ok(format!(
            "[{}] Speaker {} {} ({}..{} ms, {} ms voiced, rms {:.3}).",
            self.variant.as_str(),
            burst.speaker.as_str(),
            topic,
            burst.start_ms,
            burst.end_ms,
            duration_ms,
            rms
        ))
    }

    fn unload(&mut self) {
        self.internal_buffer = Vec::new();
        self.loaded = false;
    }
}
