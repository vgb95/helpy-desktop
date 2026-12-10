use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{HelpyError, HelpyResult};

pub const MANAGED_LLAMA_PORT: u16 = 11435;
pub const MANAGED_LLAMA_BASE_URL: &str = "http://127.0.0.1:11435/v1";
pub const PACK_ULTRA_ID: &str = "helpy-ultra-local";
pub const DEFAULT_WHISPER_MODEL_FILENAME: &str = "ggml-base-q5_1.bin";

/// Curated local Whisper GGML model specification for zero-setup transcription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhisperModelSpec {
    pub model_alias: String,
    pub filename: String,
    pub download_url: String,
    pub approx_size_mb: u64,
    pub min_valid_bytes: u64,
}

/// Returns the curated local Whisper GGML model catalog ordered from highest quality to fallback.
pub fn whisper_model_catalog() -> Vec<WhisperModelSpec> {
    vec![
        WhisperModelSpec {
            model_alias: "whisper-large-v3-turbo-q5_0".to_string(),
            filename: "ggml-large-v3-turbo-q5_0.bin".to_string(),
            download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin".to_string(),
            approx_size_mb: 574,
            min_valid_bytes: 450 * 1024 * 1024,
        },
        WhisperModelSpec {
            model_alias: "whisper-small-q5_1".to_string(),
            filename: "ggml-small-q5_1.bin".to_string(),
            download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin".to_string(),
            approx_size_mb: 190,
            min_valid_bytes: 150 * 1024 * 1024,
        },
        WhisperModelSpec {
            model_alias: "whisper-base-q5_1".to_string(),
            filename: DEFAULT_WHISPER_MODEL_FILENAME.to_string(),
            download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin"
                .to_string(),
            approx_size_mb: 60,
            min_valid_bytes: 50 * 1024 * 1024,
        },
    ]
}

/// Selects the optimal Whisper GGML model spec for host RAM or an explicit `stt_model` preference.
pub fn select_whisper_spec_for_hardware(total_ram_gb: u64, stt_model: &str) -> WhisperModelSpec {
    let catalog = whisper_model_catalog();
    let trimmed = stt_model.trim().to_ascii_lowercase();
    if !trimmed.is_empty() && trimmed != "auto" {
        if trimmed.contains("large") || trimmed.contains("turbo") {
            return catalog[0].clone();
        }
        if trimmed.contains("small") {
            return catalog[1].clone();
        }
        if trimmed.contains("base") {
            return catalog[2].clone();
        }
    }

    if total_ram_gb >= 12 {
        catalog[0].clone()
    } else {
        catalog[1].clone()
    }
}

/// Returns the default multilingual Whisper GGML model (`base-q5_1`, ~60 MB, EN+ES).
pub fn default_whisper_model_spec() -> WhisperModelSpec {
    WhisperModelSpec {
        model_alias: "whisper-base-q5_1".to_string(),
        filename: DEFAULT_WHISPER_MODEL_FILENAME.to_string(),
        download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin"
            .to_string(),
        approx_size_mb: 60,
        min_valid_bytes: 50 * 1024 * 1024,
    }
}

const GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10";

/// Real GGUF model specification downloaded or staged for local OpenAI-compatible inference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufModelSpec {
    pub pack_id: String,
    pub model_alias: String,
    pub filename: String,
    pub download_url: String,
    pub approx_size_mb: u64,
    pub min_valid_bytes: u64,
}

/// Returns the curated GGUF catalog mapped 1:1 to Helpy local runtime packs.
pub fn gguf_model_catalog() -> Vec<GgufModelSpec> {
    vec![
        GgufModelSpec {
            pack_id: "helpy-compact-local".to_string(),
            model_alias: "qwen2.5-1.5b-instruct".to_string(),
            filename: "qwen2.5-1.5b-instruct-q4_k_m.gguf".to_string(),
            download_url: "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf".to_string(),
            approx_size_mb: 1120,
            min_valid_bytes: 800 * 1024 * 1024,
        },
        GgufModelSpec {
            pack_id: "helpy-pro-local".to_string(),
            model_alias: "qwen2.5-3b-instruct".to_string(),
            filename: "qwen2.5-3b-instruct-q4_k_m.gguf".to_string(),
            download_url: "https://huggingface.co/Qwen/Qwen2.5-3B-Instruct-GGUF/resolve/main/qwen2.5-3b-instruct-q4_k_m.gguf".to_string(),
            approx_size_mb: 1930,
            min_valid_bytes: 1500 * 1024 * 1024,
        },
        GgufModelSpec {
            pack_id: PACK_ULTRA_ID.to_string(),
            model_alias: "qwen2.5-7b-instruct".to_string(),
            filename: "Qwen2.5-7B-Instruct-Q4_K_M.gguf".to_string(),
            download_url: "https://huggingface.co/bartowski/Qwen2.5-7B-Instruct-GGUF/resolve/main/Qwen2.5-7B-Instruct-Q4_K_M.gguf".to_string(),
            approx_size_mb: 4680,
            min_valid_bytes: 3800 * 1024 * 1024,
        },
    ]
}

/// Returns the GGUF model specification matching `pack_id`, defaulting to `helpy-pro-local`.
pub fn spec_for_pack_id(pack_id: &str) -> GgufModelSpec {
    let catalog = gguf_model_catalog();
    catalog
        .iter()
        .find(|spec| spec.pack_id == pack_id)
        .cloned()
        .unwrap_or_else(|| {
            catalog
                .into_iter()
                .find(|spec| spec.pack_id == "helpy-pro-local")
                .expect("helpy-pro-local exists in catalog")
        })
}

/// Resolves the `llama-server` executable from bundled app resources, runtime cache, dev manifest dir, or PATH.
pub fn resolve_llama_server_binary(
    resource_dir: Option<&Path>,
    runtime_root: &Path,
) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(res) = resource_dir {
        candidates.push(
            res.join("resources")
                .join("runtime")
                .join("bin")
                .join("llama-server"),
        );
        candidates.push(res.join("runtime").join("bin").join("llama-server"));
    }
    candidates.push(runtime_root.join("bin").join("llama-server"));
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("runtime")
            .join("bin")
            .join("llama-server"),
    );

    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Some(path_os) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_os) {
            let candidate = dir.join("llama-server");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

/// Resolves the `whisper-cli` executable from bundled app resources, runtime cache, dev manifest dir, or PATH.
pub fn resolve_whisper_cli_binary(
    resource_dir: Option<&Path>,
    runtime_root: &Path,
) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(res) = resource_dir {
        candidates.push(
            res.join("resources")
                .join("runtime")
                .join("whisper")
                .join("whisper-cli"),
        );
        candidates.push(res.join("runtime").join("whisper").join("whisper-cli"));
    }
    candidates.push(runtime_root.join("whisper").join("whisper-cli"));
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("runtime")
            .join("whisper")
            .join("whisper-cli"),
    );

    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Some(path_os) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_os) {
            for bin_name in ["whisper-cli", "whisper-cpp"] {
                let candidate = dir.join(bin_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

/// Finds the highest-quality verified Whisper GGML `.bin` model under `<runtime_root>/models/`.
pub fn resolve_whisper_model_path(runtime_root: &Path) -> Option<PathBuf> {
    let models_dir = runtime_root.join("models");
    for spec in whisper_model_catalog() {
        let candidate = models_dir.join(&spec.filename);
        if is_valid_gguf_file(&candidate, spec.min_valid_bytes) {
            return Some(candidate);
        }
    }
    None
}

/// Finds a verified `.gguf` file under `<runtime_root>/models/` matching `pack_id` (or highest-quality valid pack).
pub fn resolve_gguf_model_path(runtime_root: &Path, pack_id: &str) -> Option<(GgufModelSpec, PathBuf)> {
    let models_dir = runtime_root.join("models");
    let catalog = gguf_model_catalog();
    if let Some(preferred) = catalog.iter().find(|spec| spec.pack_id == pack_id).cloned() {
        let preferred_path = models_dir.join(&preferred.filename);
        if is_valid_gguf_file(&preferred_path, preferred.min_valid_bytes) {
            return Some((preferred, preferred_path));
        }
    }

    for spec in catalog.into_iter().rev() {
        let candidate = models_dir.join(&spec.filename);
        if is_valid_gguf_file(&candidate, spec.min_valid_bytes) {
            return Some((spec, candidate));
        }
    }

    None
}

fn is_valid_gguf_file(path: &Path, min_bytes: u64) -> bool {
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.len() >= min_bytes)
        .unwrap_or(false)
}

/// Downloads a file with HTTP Range resume into `<dest>.part`, emitting throttled byte progress callbacks.
pub fn download_file_resumable<F>(
    url: &str,
    dest_path: &Path,
    stage_name: &str,
    approx_total_mb: u64,
    progress_cb: F,
) -> HelpyResult<()>
where
    F: FnMut(&str, u8, Option<u64>, Option<u64>, Option<String>),
{
    download_file_resumable_with_range(
        url,
        dest_path,
        stage_name,
        approx_total_mb,
        20,
        70,
        "Downloading local LLM",
        progress_cb,
    )
}

/// Downloads a file with HTTP Range resume and custom progress percentage bounds `[base_pct, base_pct + span_pct]`.
#[allow(clippy::too_many_arguments)]
pub fn download_file_resumable_with_range<F>(
    url: &str,
    dest_path: &Path,
    stage_name: &str,
    approx_total_mb: u64,
    base_pct: u8,
    span_pct: u8,
    label: &str,
    mut progress_cb: F,
) -> HelpyResult<()>
where
    F: FnMut(&str, u8, Option<u64>, Option<u64>, Option<String>),
{
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let part_name = format!(
        "{}.part",
        dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download.bin")
    );
    let part_path = dest_path.with_file_name(part_name);
    let existing_len = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);

    let client = Client::builder()
        .timeout(Duration::from_secs(1800))
        .user_agent("helpy-desktop/0.7.0")
        .build()
        .map_err(|e| HelpyError::Llm(format!("failed to initialize download client: {e}")))?;

    let mut req = client.get(url);
    if existing_len > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={existing_len}-"));
    }

    let mut response = req
        .send()
        .map_err(|e| HelpyError::Llm(format!("download request failed: {e}")))?;

    let status = response.status();
    if status.as_u16() == 416 && existing_len > 0 {
        fs::rename(&part_path, dest_path)?;
        return Ok(());
    }
    if !status.is_success() {
        return Err(HelpyError::Llm(format!(
            "download failed with HTTP {status} from {url}"
        )));
    }

    let append_mode = status.as_u16() == 206 && existing_len > 0;
    let initial_bytes = if append_mode { existing_len } else { 0 };
    let content_len = response.content_length();
    let total_bytes = content_len
        .map(|len| len + initial_bytes)
        .unwrap_or(approx_total_mb * 1024 * 1024);
    let total_mb = (total_bytes / (1024 * 1024)).max(1);

    let mut file = if append_mode {
        OpenOptions::new().append(true).open(&part_path)?
    } else {
        File::create(&part_path)?
    };

    let mut downloaded_bytes = initial_bytes;
    let mut buf = vec![0u8; 128 * 1024];
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    loop {
        let read_n = response
            .read(&mut buf)
            .map_err(|e| HelpyError::Llm(format!("stream read failed while downloading: {e}")))?;
        if read_n == 0 {
            break;
        }
        file.write_all(&buf[..read_n])?;
        downloaded_bytes += read_n as u64;

        if last_emit.elapsed() >= Duration::from_millis(350) {
            let downloaded_mb = downloaded_bytes / (1024 * 1024);
            let span = f64::from(span_pct);
            let raw_pct = ((downloaded_bytes as f64 / total_bytes.max(1) as f64) * span)
                .clamp(0.0, span) as u8;
            let overall_pct = base_pct.saturating_add(raw_pct).min(95);
            progress_cb(
                stage_name,
                overall_pct,
                Some(downloaded_mb),
                Some(total_mb),
                Some(format!("{label} ({downloaded_mb} / {total_mb} MB)")),
            );
            last_emit = Instant::now();
        }
    }

    file.flush()?;
    drop(file);
    fs::rename(&part_path, dest_path)?;
    Ok(())
}

/// Ensures `llama-server` executable is available locally, downloading a prebuilt release binary
/// only if none was bundled or found in cache/PATH.
pub fn ensure_llama_server_binary<F>(
    resource_dir: Option<&Path>,
    runtime_root: &Path,
    mut progress_cb: F,
) -> HelpyResult<PathBuf>
where
    F: FnMut(&str, u8, Option<u64>, Option<u64>, Option<String>),
{
    if let Some(existing) = resolve_llama_server_binary(resource_dir, runtime_root) {
        #[cfg(target_os = "macos")]
        clear_macos_quarantine(&existing);
        return Ok(existing);
    }

    progress_cb(
        "downloading_llm_engine",
        15,
        None,
        None,
        Some("Fetching llama-server engine binary...".to_string()),
    );

    let client = Client::builder()
        .timeout(Duration::from_secs(180))
        .user_agent("helpy-desktop/0.6.0")
        .build()
        .map_err(|e| HelpyError::Llm(format!("failed to create GitHub API client: {e}")))?;

    let releases: Vec<Value> = client
        .get(GITHUB_RELEASES_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| HelpyError::Llm(format!("failed to query llama.cpp releases: {e}")))?
        .json()
        .map_err(|e| HelpyError::Llm(format!("failed to parse llama.cpp release JSON: {e}")))?;

    let target_suffix = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "bin-macos-arm64.tar.gz"
    } else if cfg!(target_os = "macos") {
        "bin-macos-x64.tar.gz"
    } else {
        "bin-ubuntu-x64.tar.gz"
    };

    let (asset_name, asset_url) = releases
        .iter()
        .filter_map(|rel| rel.get("assets").and_then(Value::as_array))
        .flatten()
        .find_map(|asset| {
            let name = asset.get("name").and_then(Value::as_str)?;
            let url = asset.get("browser_download_url").and_then(Value::as_str)?;
            if name.ends_with(target_suffix) {
                Some((name.to_string(), url.to_string()))
            } else {
                None
            }
        })
        .ok_or_else(|| {
            HelpyError::Llm(format!(
                "no prebuilt archive matching '{target_suffix}' found in llama.cpp releases"
            ))
        })?;

    let bin_dir = runtime_root.join("bin");
    fs::create_dir_all(&bin_dir)?;

    let tmp_dir = tempfile::tempdir()?;
    let archive_path = tmp_dir.path().join(&asset_name);

    let mut archive_resp = client
        .get(&asset_url)
        .send()
        .map_err(|e| HelpyError::Llm(format!("failed to download llama.cpp archive: {e}")))?;
    if !archive_resp.status().is_success() {
        return Err(HelpyError::Llm(format!(
            "failed to download llama-server archive: HTTP {}",
            archive_resp.status()
        )));
    }
    let mut out_file = File::create(&archive_path)?;
    std::io::copy(&mut archive_resp, &mut out_file)?;
    out_file.flush()?;

    let extract_dir = tmp_dir.path().join("extracted");
    fs::create_dir_all(&extract_dir)?;
    let extract_status = Command::new("/usr/bin/tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&extract_dir)
        .status()
        .map_err(|e| HelpyError::Llm(format!("failed to execute tar: {e}")))?;
    if !extract_status.success() {
        return Err(HelpyError::Llm("failed to extract llama-server tarball".to_string()));
    }

    flatten_llama_binaries(&extract_dir, &bin_dir)?;
    let final_bin = bin_dir.join("llama-server");
    if !final_bin.is_file() {
        return Err(HelpyError::NotFound(
            "llama-server executable missing after archive extraction".to_string(),
        ));
    }

    #[cfg(target_os = "macos")]
    clear_macos_quarantine(&final_bin);

    Ok(final_bin)
}

fn flatten_llama_binaries(src_dir: &Path, dst_bin_dir: &Path) -> HelpyResult<()> {
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            flatten_llama_binaries(&path, dst_bin_dir)?;
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let is_wanted = name == "llama-server"
            || name.ends_with(".dylib")
            || name.ends_with(".so")
            || name.ends_with(".metal")
            || name.ends_with(".metallib");
        if is_wanted {
            let dest = dst_bin_dir.join(name);
            fs::copy(&path, &dest)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn clear_macos_quarantine(binary_path: &Path) {
    if let Some(dir) = binary_path.parent() {
        let _ = Command::new("/usr/bin/xattr")
            .args(["-cr", &dir.to_string_lossy()])
            .status();
    }
}

const MANAGED_LLAMA_IDLE_TIMEOUT_SECS: u64 = 90;

struct RunningLlamaProcess {
    child: Child,
    model_path: PathBuf,
    port: u16,
    model_alias: String,
}

/// Manages a lazily spawned local OpenAI-compatible `llama-server` sidecar process on port 11435.
#[derive(Default)]
pub struct ManagedLlamaServer {
    inner: Arc<Mutex<Option<RunningLlamaProcess>>>,
    activity_seq: Arc<AtomicU64>,
}

impl ManagedLlamaServer {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
            activity_seq: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Marks activity on the local AI server and schedules automatic unload after 90s idle.
    pub fn schedule_idle_shutdown(&self) {
        let seq = self.activity_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let inner = Arc::clone(&self.inner);
        let seq_ref = Arc::clone(&self.activity_seq);
        let _ = thread::Builder::new()
            .name("helpy-llm-idle-reaper".to_string())
            .spawn(move || {
                thread::sleep(Duration::from_secs(MANAGED_LLAMA_IDLE_TIMEOUT_SECS));
                if seq_ref.load(Ordering::Acquire) == seq {
                    if let Ok(mut guard) = inner.lock() {
                        if let Some(mut proc_state) = guard.take() {
                            let _ = proc_state.child.kill();
                            let _ = proc_state.child.wait();
                        }
                    }
                }
            });
    }

    /// Returns `true` if a healthy `llama-server` is currently responsive on port 11435.
    pub fn is_healthy(&self) -> bool {
        check_llama_health(MANAGED_LLAMA_PORT)
    }

    /// Starts (or reuses) a local `llama-server` loaded with `model_path` and waits until `/health` passes.
    pub fn ensure_running(
        &self,
        binary_path: &Path,
        model_path: &Path,
        threads: usize,
        model_alias: &str,
    ) -> HelpyResult<String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| HelpyError::Llm("managed llama server mutex poisoned".to_string()))?;

        if let Some(ref mut proc_state) = *guard {
            let still_alive = proc_state
                .child
                .try_wait()
                .map(|exit| exit.is_none())
                .unwrap_or(false);
            if still_alive
                && proc_state.model_path == model_path
                && proc_state.model_alias == model_alias
                && check_llama_health(proc_state.port)
            {
                drop(guard);
                self.schedule_idle_shutdown();
                return Ok(MANAGED_LLAMA_BASE_URL.to_string());
            }
            let _ = proc_state.child.kill();
            let _ = proc_state.child.wait();
            *guard = None;
        }

        if check_llama_health(MANAGED_LLAMA_PORT) {
            return Ok(MANAGED_LLAMA_BASE_URL.to_string());
        }

        #[cfg(target_os = "macos")]
        clear_macos_quarantine(binary_path);

        let lib_dir = binary_path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        let (log_path, stderr_stdio) = open_llama_stderr_log(model_path);

        let mut cmd = Command::new(binary_path);
        cmd.arg("--model")
            .arg(model_path)
            .arg("--alias")
            .arg(model_alias)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(MANAGED_LLAMA_PORT.to_string())
            .arg("--ctx-size")
            .arg("4096")
            .arg("--parallel")
            .arg("1")
            .arg("--flash-attn")
            .arg("auto")
            .arg("--threads")
            .arg(threads.max(1).to_string())
            .arg("--n-gpu-layers")
            .arg("99")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr_stdio);

        if !lib_dir.is_empty() {
            cmd.env("DYLD_LIBRARY_PATH", &lib_dir);
            cmd.env("DYLD_FALLBACK_LIBRARY_PATH", &lib_dir);
        }

        let mut child = cmd.spawn().map_err(|e| {
            HelpyError::Llm(format!(
                "failed to spawn llama-server at {}: {e}",
                binary_path.display()
            ))
        })?;

        let deadline = Instant::now() + Duration::from_secs(55);
        while Instant::now() < deadline {
            if let Ok(Some(exit_status)) = child.try_wait() {
                let log_tail = read_log_tail(&log_path, 1500);
                return Err(HelpyError::Llm(format!(
                    "llama-server exited prematurely with status {exit_status}{}",
                    if log_tail.is_empty() {
                        String::new()
                    } else {
                        format!(": {log_tail}")
                    }
                )));
            }
            if check_llama_health(MANAGED_LLAMA_PORT) {
                *guard = Some(RunningLlamaProcess {
                    child,
                    model_path: model_path.to_path_buf(),
                    port: MANAGED_LLAMA_PORT,
                    model_alias: model_alias.to_string(),
                });
                drop(guard);
                self.schedule_idle_shutdown();
                return Ok(MANAGED_LLAMA_BASE_URL.to_string());
            }
            thread::sleep(Duration::from_millis(250));
        }

        let _ = child.kill();
        let _ = child.wait();
        let log_tail = read_log_tail(&log_path, 1500);
        Err(HelpyError::Llm(format!(
            "timed out waiting for local llama-server /health check{}",
            if log_tail.is_empty() {
                String::new()
            } else {
                format!(": {log_tail}")
            }
        )))
    }

    /// Stops any managed `llama-server` process so active calls run with 0 MB LLM RAM.
    pub fn stop(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(mut proc_state) = guard.take() {
                let _ = proc_state.child.kill();
                let _ = proc_state.child.wait();
            }
        }
    }
}

impl Drop for ManagedLlamaServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn check_llama_health(port: u16) -> bool {
    let url = format!("http://127.0.0.1:{port}/health");
    let Ok(client) = Client::builder()
        .timeout(Duration::from_millis(300))
        .no_proxy()
        .build()
    else {
        return false;
    };
    client
        .get(&url)
        .send()
        .map(|resp| resp.status().is_success())
        .unwrap_or(false)
}

fn open_llama_stderr_log(model_path: &Path) -> (PathBuf, Stdio) {
    let preferred_dir = model_path
        .parent()
        .and_then(|p| p.parent())
        .or_else(|| model_path.parent());
    if let Some(dir) = preferred_dir {
        let candidate = dir.join("llama-server.log");
        if let Ok(file) = File::create(&candidate) {
            return (candidate, Stdio::from(file));
        }
    }
    let fallback = std::env::temp_dir().join("helpy-llama-server.log");
    match File::create(&fallback) {
        Ok(file) => (fallback, Stdio::from(file)),
        Err(_) => (fallback, Stdio::null()),
    }
}

fn read_log_tail(path: &Path, max_bytes: usize) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let start = bytes.len().saturating_sub(max_bytes);
    String::from_utf8_lossy(&bytes[start..]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn whisper_catalog_selection_and_best_first_resolution() {
        let catalog = whisper_model_catalog();
        assert_eq!(catalog.len(), 3);
        assert_eq!(catalog[0].model_alias, "whisper-large-v3-turbo-q5_0");
        assert_eq!(catalog[1].model_alias, "whisper-small-q5_1");
        assert_eq!(catalog[2].model_alias, "whisper-base-q5_1");

        assert_eq!(
            select_whisper_spec_for_hardware(16, "auto").model_alias,
            "whisper-large-v3-turbo-q5_0"
        );
        assert_eq!(
            select_whisper_spec_for_hardware(12, "").model_alias,
            "whisper-large-v3-turbo-q5_0"
        );
        assert_eq!(
            select_whisper_spec_for_hardware(8, "auto").model_alias,
            "whisper-small-q5_1"
        );
        assert_eq!(
            select_whisper_spec_for_hardware(8, "whisper-base-q5_1").model_alias,
            "whisper-base-q5_1"
        );

        let dir = tempdir().unwrap();
        let models_dir = dir.path().join("models");
        fs::create_dir_all(&models_dir).unwrap();

        let base_file = File::create(models_dir.join(&catalog[2].filename)).unwrap();
        base_file.set_len(catalog[2].min_valid_bytes).unwrap();
        assert_eq!(
            resolve_whisper_model_path(dir.path()).unwrap(),
            models_dir.join(&catalog[2].filename)
        );

        let small_file = File::create(models_dir.join(&catalog[1].filename)).unwrap();
        small_file.set_len(catalog[1].min_valid_bytes).unwrap();
        assert_eq!(
            resolve_whisper_model_path(dir.path()).unwrap(),
            models_dir.join(&catalog[1].filename)
        );

        let turbo_file = File::create(models_dir.join(&catalog[0].filename)).unwrap();
        turbo_file.set_len(catalog[0].min_valid_bytes).unwrap();
        assert_eq!(
            resolve_whisper_model_path(dir.path()).unwrap(),
            models_dir.join(&catalog[0].filename)
        );
    }

    #[test]
    fn resolve_gguf_model_path_falls_back_best_first() {
        let dir = tempdir().unwrap();
        let models_dir = dir.path().join("models");
        fs::create_dir_all(&models_dir).unwrap();

        let catalog = gguf_model_catalog();
        for spec in &catalog {
            let f = File::create(models_dir.join(&spec.filename)).unwrap();
            f.set_len(spec.min_valid_bytes).unwrap();
        }

        // Asking for an unknown pack falls back best-first (7B -> 3B -> 1.5B).
        let (spec, _) = resolve_gguf_model_path(dir.path(), "nonexistent-pack").unwrap();
        assert_eq!(spec.pack_id, PACK_ULTRA_ID);
    }
}
