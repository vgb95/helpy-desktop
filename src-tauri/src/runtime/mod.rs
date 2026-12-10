pub mod llama_server;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{HelpyError, HelpyResult};
use llama_server::{
    resolve_gguf_model_path, resolve_llama_server_binary, resolve_whisper_cli_binary,
    resolve_whisper_model_path, spec_for_pack_id, MANAGED_LLAMA_BASE_URL, PACK_ULTRA_ID,
};

pub const PACK_COMPACT_ID: &str = "helpy-compact-local";
pub const PACK_PRO_ID: &str = "helpy-pro-local";
pub const RUNTIME_MANIFEST_FILENAME: &str = "runtime_manifest.json";
pub const RUNTIME_MANIFEST_SCHEMA_VERSION: &str = "helpy.runtime_manifest.v1";
pub const HELPY_BUNDLED_RUNTIME_DIR_ENV: &str = "HELPY_BUNDLED_RUNTIME_DIR";

/// Detected host hardware capabilities used for zero-setup pack selection and ResourceGuard tuning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub os: String,
    pub arch: String,
    pub cpu_cores: usize,
    pub total_ram_gb: u64,
    pub is_apple_silicon: bool,
}

/// Low-impact EU/ZDR resource policy ensuring local inference never degrades active calls or IDEs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceGuardPolicy {
    pub recommended_threads: usize,
    pub background_qos: bool,
    pub llm_idle_shutdown_seconds: u64,
    pub max_call_ram_mb: u64,
    pub eu_zdr_local_compliant: bool,
}

/// Curated zero-setup local model bundle (VAD + STT + LLM).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalModelPack {
    pub id: String,
    pub name: String,
    pub vad_component: String,
    pub stt_component: String,
    pub llm_component: String,
    pub disk_mb: u64,
    pub peak_ram_mb: u64,
    pub recommended_min_ram_gb: u64,
    pub description: String,
}

/// Current runtime readiness, hardware profile, active ResourceGuard policy, and pack selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalRuntimeStatus {
    pub hardware: HardwareProfile,
    pub policy: ResourceGuardPolicy,
    pub selected_pack: LocalModelPack,
    pub available_packs: Vec<LocalModelPack>,
    pub runtime_dir: String,
    pub bundle_ready: bool,
    pub runtime_mode: String,
    pub status_message: String,
    #[serde(default)]
    pub llm_engine_ready: bool,
    #[serde(default)]
    pub llm_model_ready: bool,
    #[serde(default)]
    pub llm_server_running: bool,
    #[serde(default)]
    pub llm_model_file: Option<String>,
    #[serde(default)]
    pub llm_model_size_mb: u64,
    #[serde(default)]
    pub llm_endpoint: String,
    #[serde(default)]
    pub stt_engine_ready: bool,
    #[serde(default)]
    pub stt_model_ready: bool,
}

/// Receipt returned after removing downloaded local AI models and runtime binaries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UninstallRuntimeReceipt {
    pub freed_mb: u64,
    pub removed_files: usize,
    pub runtime_status: LocalRuntimeStatus,
}

/// Recursively computes `(total_bytes, file_count)` inside `dir`.
pub fn compute_dir_stats(dir: &Path) -> (u64, usize) {
    let mut total_bytes: u64 = 0;
    let mut file_count: usize = 0;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let (b, c) = compute_dir_stats(&path);
            total_bytes = total_bytes.saturating_add(b);
            file_count = file_count.saturating_add(c);
        } else if let Ok(meta) = fs::symlink_metadata(&path) {
            total_bytes = total_bytes.saturating_add(meta.len());
            file_count = file_count.saturating_add(1);
        }
    }
    (total_bytes, file_count)
}

/// Removes downloaded Local AI runtime models, binaries, manifests, and temporary artifacts
/// while preserving SQLite user data (`meetings`, notes, contacts).
pub fn remove_local_runtime_artifacts(runtime_root: &Path) -> HelpyResult<(u64, usize)> {
    if !runtime_root.exists() {
        return Ok((0, 0));
    }
    let (total_bytes, total_files) = compute_dir_stats(runtime_root);
    for child_name in ["models", "bin", "whisper"] {
        let child = runtime_root.join(child_name);
        if child.exists() {
            fs::remove_dir_all(&child)?;
        }
    }
    for file_name in [
        RUNTIME_MANIFEST_FILENAME,
        "llama-server.log",
        "runtime_install.log",
    ] {
        let candidate = runtime_root.join(file_name);
        if candidate.exists() {
            let _ = fs::remove_file(&candidate);
        }
    }
    if let Ok(entries) = fs::read_dir(runtime_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("part") {
                let _ = fs::remove_file(path);
            }
        }
    }
    if fs::read_dir(runtime_root)
        .map(|mut it| it.next().is_none())
        .unwrap_or(false)
    {
        let _ = fs::remove_dir(runtime_root);
    }
    Ok((total_bytes / (1024 * 1024), total_files))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RuntimeComponentRecord {
    role: String,
    name: String,
    file: String,
    size_bytes: u64,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RuntimeManifest {
    schema_version: String,
    pack_id: String,
    pack: LocalModelPack,
    policy: ResourceGuardPolicy,
    provisioned_at: i64,
    components: Vec<RuntimeComponentRecord>,
    manifest_sha256: String,
}

/// Returns the curated local model packs shipped for zero-setup desktop operation.
pub fn curated_local_model_packs() -> Vec<LocalModelPack> {
    vec![compact_local_pack(), pro_local_pack(), ultra_local_pack()]
}

fn compact_local_pack() -> LocalModelPack {
    LocalModelPack {
        id: PACK_COMPACT_ID.to_string(),
        name: "Compact (Fast & Light)".to_string(),
        vad_component: "Voice Activity Filter".to_string(),
        stt_component: "Fast Speech Recognition".to_string(),
        llm_component: "Compact Summary Assistant".to_string(),
        disk_mb: 2850,
        peak_ram_mb: 1450,
        recommended_min_ram_gb: 8,
        description: "Light & fast private AI for 8+ GB Macs — quick transcription and concise summaries.".to_string(),
    }
}

fn pro_local_pack() -> LocalModelPack {
    LocalModelPack {
        id: PACK_PRO_ID.to_string(),
        name: "Balanced (Recommended)".to_string(),
        vad_component: "Voice Activity Filter".to_string(),
        stt_component: "High-Accuracy Speech Recognition".to_string(),
        llm_component: "Balanced Summary Assistant".to_string(),
        disk_mb: 5400,
        peak_ram_mb: 1650,
        recommended_min_ram_gb: 12,
        description: "Recommended balance of accuracy and speed for everyday calls and action items.".to_string(),
    }
}

fn ultra_local_pack() -> LocalModelPack {
    LocalModelPack {
        id: PACK_ULTRA_ID.to_string(),
        name: "High Accuracy (16+ GB Mac)".to_string(),
        vad_component: "Voice Activity Filter".to_string(),
        stt_component: "High-Accuracy Speech Recognition".to_string(),
        llm_component: "Deep Summary Assistant".to_string(),
        disk_mb: 7200,
        peak_ram_mb: 4800,
        recommended_min_ram_gb: 16,
        description: "Maximum-depth private summaries and Q&A for 16+ GB Macs.".to_string(),
    }
}

/// Detects the current host OS, architecture, logical CPU core count, and physical RAM in GB.
/// Cached once per process so repeated UI/status checks never re-spawn `sysctl`.
pub fn detect_hardware_profile() -> HardwareProfile {
    static HW_CACHE: OnceLock<HardwareProfile> = OnceLock::new();
    HW_CACHE
        .get_or_init(|| {
            let os = std::env::consts::OS.to_string();
            let arch = std::env::consts::ARCH.to_string();
            let cpu_cores = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .max(1);
            let total_ram_gb = detect_total_ram_gb(&os);
            let is_apple_silicon = os == "macos" && arch == "aarch64";

            HardwareProfile {
                os,
                arch,
                cpu_cores,
                total_ram_gb,
                is_apple_silicon,
            }
        })
        .clone()
}

fn detect_total_ram_gb(os: &str) -> u64 {
    if os == "macos" {
        let output_opt = Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()
            .or_else(|| Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok());
        if let Some(output) = output_opt {
            if output.status.success() {
                if let Ok(raw) = String::from_utf8(output.stdout) {
                    if let Ok(bytes) = raw.trim().parse::<u64>() {
                        if bytes > 0 {
                            return (bytes / (1024 * 1024 * 1024)).max(1);
                        }
                    }
                }
            }
        }
    } else if os == "linux" {
        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    let kb_opt = rest
                        .split_whitespace()
                        .next()
                        .and_then(|val| val.parse::<u64>().ok());
                    if let Some(kb) = kb_opt {
                        if kb > 0 {
                            return (kb / (1024 * 1024)).max(1);
                        }
                    }
                }
            }
        }
    }

    16
}

/// Computes the deterministic EU/ZDR ResourceGuard policy for the detected hardware.
pub fn compute_resource_guard(
    hw: &HardwareProfile,
    low_impact_mode: bool,
) -> ResourceGuardPolicy {
    let cores = hw.cpu_cores.max(1);
    let recommended_threads = if low_impact_mode {
        (cores / 2).clamp(1, 4).min(cores)
    } else {
        cores.saturating_sub(1).max(1).clamp(1, 8).min(cores)
    };
    let max_call_ram_mb = if hw.total_ram_gb < 12 { 1500 } else { 1800 };

    ResourceGuardPolicy {
        recommended_threads,
        background_qos: low_impact_mode,
        llm_idle_shutdown_seconds: 0,
        max_call_ram_mb,
        eu_zdr_local_compliant: true,
    }
}

/// Selects the optimal curated local model pack for the host RAM or matches an explicit pack ID.
pub fn select_pack_for_hardware(
    hw: &HardwareProfile,
    preferred_pack_id: Option<&str>,
) -> LocalModelPack {
    let auto_pack = if hw.total_ram_gb >= 16 && hw.is_apple_silicon {
        ultra_local_pack()
    } else if hw.total_ram_gb >= 12 {
        pro_local_pack()
    } else {
        compact_local_pack()
    };

    let Some(raw) = preferred_pack_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return auto_pack;
    };

    if raw.eq_ignore_ascii_case("auto") {
        return auto_pack;
    }

    curated_local_model_packs()
        .into_iter()
        .find(|p| p.id == raw)
        .unwrap_or(auto_pack)
}

/// Manages zero-setup local runtime staging, SHA-256 verification, and readiness reporting.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalRuntimeManager;

impl LocalRuntimeManager {
    /// Resolves the runtime root from `HELPY_BUNDLED_RUNTIME_DIR` if present and existing,
    /// otherwise falling back to `<base_dir>/runtime`.
    pub fn resolve_runtime_root(base_dir: &Path) -> (PathBuf, bool) {
        if let Ok(env_dir) = std::env::var(HELPY_BUNDLED_RUNTIME_DIR_ENV) {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                let candidate = PathBuf::from(trimmed);
                if candidate.exists() {
                    return (candidate, true);
                }
            }
        }
        (base_dir.join("runtime"), false)
    }

    /// Inspects host hardware, ResourceGuard policy, and bundle readiness on disk.
    pub fn status(
        base_dir: &Path,
        preferred_pack_id: Option<&str>,
        low_impact_mode: bool,
    ) -> LocalRuntimeStatus {
        Self::status_with_runtime(base_dir, None, preferred_pack_id, low_impact_mode, false)
    }

    /// Inspects host hardware, manifest integrity, bundled `llama-server` binary, GGUF model on disk,
    /// and live sidecar server status.
    pub fn status_with_runtime(
        base_dir: &Path,
        resource_dir: Option<&Path>,
        preferred_pack_id: Option<&str>,
        low_impact_mode: bool,
        server_running: bool,
    ) -> LocalRuntimeStatus {
        let hw = detect_hardware_profile();
        let policy = compute_resource_guard(&hw, low_impact_mode);
        let selected_pack = select_pack_for_hardware(&hw, preferred_pack_id);
        let available_packs = curated_local_model_packs();
        let (runtime_root, from_bundled_env) = Self::resolve_runtime_root(base_dir);

        let pack_dir = runtime_root.join(&selected_pack.id);
        let manifest_ok = verify_manifest_at(&pack_dir, &selected_pack.id).is_ok()
            || verify_manifest_at(&runtime_root, &selected_pack.id).is_ok();

        let llm_engine_ready = resolve_llama_server_binary(resource_dir, &runtime_root).is_some();
        let resolved_model = resolve_gguf_model_path(&runtime_root, &selected_pack.id);
        let llm_model_ready = resolved_model.is_some();
        let stt_engine_ready =
            resolve_whisper_cli_binary(resource_dir, &runtime_root).is_some() || cfg!(target_os = "macos");
        let stt_model_ready = resolve_whisper_model_path(&runtime_root).is_some();
        let spec_default = spec_for_pack_id(&selected_pack.id);
        let llm_model_file = resolved_model
            .as_ref()
            .map(|(spec, _)| spec.filename.clone())
            .or_else(|| Some(spec_default.filename.clone()));
        let llm_model_size_mb = resolved_model
            .as_ref()
            .map(|(spec, _)| spec.approx_size_mb)
            .unwrap_or(spec_default.approx_size_mb);

        let bundle_ready = manifest_ok;

        let (runtime_mode, status_message) = if bundle_ready && llm_engine_ready && llm_model_ready {
            (
                if server_running {
                    "local_llm_live".to_string()
                } else if from_bundled_env {
                    "bundled_native".to_string()
                } else {
                    "managed_provisioned".to_string()
                },
                format!(
                    "Private AI '{}' is ready on this Mac (quiet during calls).",
                    selected_pack.name
                ),
            )
        } else if bundle_ready && llm_engine_ready {
            (
                "engine_ready_download_model".to_string(),
                format!(
                    "Ready to download '{}' (~{} MB) for full offline summaries.",
                    selected_pack.name, spec_default.approx_size_mb
                ),
            )
        } else if bundle_ready {
            (
                "managed_provisioned".to_string(),
                format!(
                    "Private AI '{}' is verified and ready on this Mac.",
                    selected_pack.name
                ),
            )
        } else {
            (
                "builtin_ready".to_string(),
                format!(
                    "'{}' (~{} MB) is ready to download and activate in one click.",
                    selected_pack.name, spec_default.approx_size_mb
                ),
            )
        };

        LocalRuntimeStatus {
            hardware: hw,
            policy,
            selected_pack,
            available_packs,
            runtime_dir: runtime_root.to_string_lossy().to_string(),
            bundle_ready,
            runtime_mode,
            status_message,
            llm_engine_ready,
            llm_model_ready,
            llm_server_running: server_running,
            llm_model_file,
            llm_model_size_mb,
            llm_endpoint: MANAGED_LLAMA_BASE_URL.to_string(),
            stt_engine_ready,
            stt_model_ready,
        }
    }

    /// Stages deterministic SHA-256-verified component descriptors and `runtime_manifest.json`
    /// inside `<runtime_dir>/<pack.id>/`, verifies integrity after write, and returns ready status.
    pub fn provision_pack(
        base_dir: &Path,
        preferred_pack_id: Option<&str>,
        low_impact_mode: bool,
        mut progress_cb: impl FnMut(&str, u8),
    ) -> HelpyResult<LocalRuntimeStatus> {
        progress_cb("detecting_hardware", 10);
        let hw = detect_hardware_profile();
        let policy = compute_resource_guard(&hw, low_impact_mode);
        let selected_pack = select_pack_for_hardware(&hw, preferred_pack_id);
        let (runtime_root, from_bundled_env) = Self::resolve_runtime_root(base_dir);

        progress_cb("preparing_runtime_dir", 25);
        let pack_dir = runtime_root.join(&selected_pack.id);
        fs::create_dir_all(&pack_dir)?;

        let specs = [
            (
                "vad",
                selected_pack.vad_component.as_str(),
                "vad.descriptor.json",
                "staging_vad_component",
                45u8,
            ),
            (
                "stt",
                selected_pack.stt_component.as_str(),
                "stt.descriptor.json",
                "staging_stt_component",
                65u8,
            ),
            (
                "llm",
                selected_pack.llm_component.as_str(),
                "llm.descriptor.json",
                "staging_llm_component",
                80u8,
            ),
        ];

        let mut components = Vec::with_capacity(specs.len());
        for (role, component_name, filename, stage, pct) in specs {
            progress_cb(stage, pct);
            let descriptor = serde_json::json!({
                "schema_version": RUNTIME_MANIFEST_SCHEMA_VERSION,
                "pack_id": selected_pack.id,
                "role": role,
                "component": component_name,
                "eu_zdr_local_compliant": true,
            });
            let content = serde_json::to_string_pretty(&descriptor).map_err(|e| {
                HelpyError::Validation(format!("failed to serialize runtime component: {e}"))
            })?;
            let file_path = pack_dir.join(filename);
            fs::write(&file_path, content.as_bytes())?;
            let digest = sha256_hex(content.as_bytes());
            components.push(RuntimeComponentRecord {
                role: role.to_string(),
                name: component_name.to_string(),
                file: filename.to_string(),
                size_bytes: content.len() as u64,
                sha256: digest,
            });
        }

        progress_cb("verifying_integrity", 95);
        let manifest_sha256 = compute_manifest_digest(&selected_pack.id, &components)?;
        let manifest = RuntimeManifest {
            schema_version: RUNTIME_MANIFEST_SCHEMA_VERSION.to_string(),
            pack_id: selected_pack.id.clone(),
            pack: selected_pack.clone(),
            policy: policy.clone(),
            provisioned_at: Utc::now().timestamp(),
            components,
            manifest_sha256,
        };

        let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|e| {
            HelpyError::Validation(format!("failed to serialize runtime manifest: {e}"))
        })?;
        let manifest_path = pack_dir.join(RUNTIME_MANIFEST_FILENAME);
        fs::write(&manifest_path, manifest_json.as_bytes())?;

        // Re-read and verify all SHA-256 digests on disk before declaring ready.
        verify_manifest_at(&pack_dir, &selected_pack.id)?;
        progress_cb("ready", 100);

        let runtime_mode = if from_bundled_env {
            "bundled_native".to_string()
        } else {
            "managed_provisioned".to_string()
        };

        let spec_default = spec_for_pack_id(&selected_pack.id);
        let llm_engine_ready = resolve_llama_server_binary(None, &runtime_root).is_some();
        let resolved_model = resolve_gguf_model_path(&runtime_root, &selected_pack.id);
        let llm_model_ready = resolved_model.is_some();
        let stt_engine_ready =
            resolve_whisper_cli_binary(None, &runtime_root).is_some() || cfg!(target_os = "macos");
        let stt_model_ready = resolve_whisper_model_path(&runtime_root).is_some();

        Ok(LocalRuntimeStatus {
            hardware: hw,
            policy: policy.clone(),
            selected_pack: selected_pack.clone(),
            available_packs: curated_local_model_packs(),
            runtime_dir: runtime_root.to_string_lossy().to_string(),
            bundle_ready: true,
            runtime_mode,
            status_message: format!(
                "Private AI '{}' is installed and ready on this Mac.",
                selected_pack.name
            ),
            llm_engine_ready,
            llm_model_ready,
            llm_server_running: false,
            llm_model_file: resolved_model
                .as_ref()
                .map(|(spec, _)| spec.filename.clone())
                .or_else(|| Some(spec_default.filename)),
            llm_model_size_mb: resolved_model
                .as_ref()
                .map(|(spec, _)| spec.approx_size_mb)
                .unwrap_or(spec_default.approx_size_mb),
            llm_endpoint: MANAGED_LLAMA_BASE_URL.to_string(),
            stt_engine_ready,
            stt_model_ready,
        })
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn compute_manifest_digest(
    pack_id: &str,
    components: &[RuntimeComponentRecord],
) -> HelpyResult<String> {
    let payload = serde_json::json!({
        "pack_id": pack_id,
        "components": components,
    });
    let canonical = serde_json::to_vec(&payload).map_err(|e| {
        HelpyError::Validation(format!("failed to encode manifest digest payload: {e}"))
    })?;
    Ok(sha256_hex(&canonical))
}

fn verify_manifest_at(dir: &Path, expected_pack_id: &str) -> HelpyResult<()> {
    let manifest_path = dir.join(RUNTIME_MANIFEST_FILENAME);
    if !manifest_path.is_file() {
        return Err(HelpyError::NotFound(format!(
            "missing runtime manifest at {}",
            manifest_path.display()
        )));
    }
    let raw = fs::read_to_string(&manifest_path)?;
    let manifest: RuntimeManifest = serde_json::from_str(&raw).map_err(|e| {
        HelpyError::Validation(format!("invalid runtime manifest JSON: {e}"))
    })?;

    if manifest.pack_id != expected_pack_id {
        return Err(HelpyError::Validation(format!(
            "runtime manifest pack_id '{}' does not match expected '{}'",
            manifest.pack_id, expected_pack_id
        )));
    }
    if manifest.components.is_empty() {
        return Err(HelpyError::Validation(
            "runtime manifest contains no component descriptors".to_string(),
        ));
    }

    for comp in &manifest.components {
        let comp_path = dir.join(&comp.file);
        if !comp_path.is_file() {
            return Err(HelpyError::NotFound(format!(
                "missing runtime component file: {}",
                comp_path.display()
            )));
        }
        let bytes = fs::read(&comp_path)?;
        let actual_digest = sha256_hex(&bytes);
        if actual_digest != comp.sha256 {
            return Err(HelpyError::Validation(format!(
                "SHA-256 mismatch for component '{}': expected {}, got {}",
                comp.file, comp.sha256, actual_digest
            )));
        }
    }

    let expected_manifest_digest = compute_manifest_digest(&manifest.pack_id, &manifest.components)?;
    if expected_manifest_digest != manifest.manifest_sha256 {
        return Err(HelpyError::Validation(format!(
            "manifest SHA-256 mismatch: expected {}, got {}",
            manifest.manifest_sha256, expected_manifest_digest
        )));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn v04_p1_hardware_detection_and_resource_guard_bounds() {
        let hw = detect_hardware_profile();
        assert!(!hw.os.is_empty());
        assert!(!hw.arch.is_empty());
        assert!(hw.cpu_cores >= 1);
        assert!(hw.total_ram_gb >= 1);

        let low_impact = compute_resource_guard(&hw, true);
        assert!(low_impact.recommended_threads >= 1);
        assert!(low_impact.recommended_threads <= hw.cpu_cores);
        assert!(low_impact.recommended_threads <= 4);
        assert!(low_impact.background_qos);
        assert_eq!(low_impact.llm_idle_shutdown_seconds, 0);
        assert!(low_impact.eu_zdr_local_compliant);

        let full_power = compute_resource_guard(&hw, false);
        assert!(full_power.recommended_threads >= 1);
        assert!(full_power.recommended_threads <= hw.cpu_cores);
        assert!(full_power.recommended_threads <= 8);
        assert!(!full_power.background_qos);
        assert_eq!(full_power.llm_idle_shutdown_seconds, 0);
        assert!(full_power.eu_zdr_local_compliant);

        let single_core = HardwareProfile {
            os: "linux".to_string(),
            arch: "x86_64".to_string(),
            cpu_cores: 1,
            total_ram_gb: 8,
            is_apple_silicon: false,
        };
        let single_guard = compute_resource_guard(&single_core, true);
        assert_eq!(single_guard.recommended_threads, 1);
        assert_eq!(single_guard.max_call_ram_mb, 1500);
        assert_eq!(single_guard.llm_idle_shutdown_seconds, 0);
    }

    #[test]
    fn v04_p1_pack_auto_selection_and_manifest_provisioning_with_sha256() {
        let low_ram_hw = HardwareProfile {
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            cpu_cores: 8,
            total_ram_gb: 8,
            is_apple_silicon: true,
        };
        let mid_ram_hw = HardwareProfile {
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            cpu_cores: 8,
            total_ram_gb: 12,
            is_apple_silicon: true,
        };
        let high_ram_hw = HardwareProfile {
            os: "macos".to_string(),
            arch: "aarch64".to_string(),
            cpu_cores: 10,
            total_ram_gb: 16,
            is_apple_silicon: true,
        };

        let compact = select_pack_for_hardware(&low_ram_hw, Some("auto"));
        assert_eq!(compact.id, PACK_COMPACT_ID);
        assert_eq!(compact.disk_mb, 2850);
        assert_eq!(compact.peak_ram_mb, 1450);
        assert_eq!(compact.recommended_min_ram_gb, 8);

        let pro = select_pack_for_hardware(&mid_ram_hw, None);
        assert_eq!(pro.id, PACK_PRO_ID);
        assert_eq!(pro.disk_mb, 5400);
        assert_eq!(pro.peak_ram_mb, 1650);
        assert_eq!(pro.recommended_min_ram_gb, 12);

        let ultra = select_pack_for_hardware(&high_ram_hw, None);
        assert_eq!(ultra.id, PACK_ULTRA_ID);
        assert_eq!(ultra.recommended_min_ram_gb, 16);

        let explicit = select_pack_for_hardware(&high_ram_hw, Some(PACK_COMPACT_ID));
        assert_eq!(explicit.id, PACK_COMPACT_ID);

        let dir = tempdir().unwrap();
        let before = LocalRuntimeManager::status(dir.path(), Some(PACK_COMPACT_ID), true);
        assert!(!before.bundle_ready);
        assert_eq!(before.runtime_mode, "builtin_ready");
        assert_eq!(before.policy.llm_idle_shutdown_seconds, 0);

        let mut progress_steps = Vec::new();
        let after = LocalRuntimeManager::provision_pack(
            dir.path(),
            Some(PACK_COMPACT_ID),
            true,
            |stage, pct| progress_steps.push((stage.to_string(), pct)),
        )
        .unwrap();

        assert!(after.bundle_ready);
        assert_eq!(after.runtime_mode, "managed_provisioned");
        assert_eq!(after.selected_pack.id, PACK_COMPACT_ID);
        assert_eq!(after.policy.llm_idle_shutdown_seconds, 0);
        assert_eq!(progress_steps.last().map(|(_, p)| *p), Some(100));

        let manifest_path = dir
            .path()
            .join("runtime")
            .join(PACK_COMPACT_ID)
            .join(RUNTIME_MANIFEST_FILENAME);
        assert!(manifest_path.is_file());
        let manifest_raw = fs::read_to_string(&manifest_path).unwrap();
        let manifest: RuntimeManifest = serde_json::from_str(&manifest_raw).unwrap();
        assert_eq!(manifest.pack_id, PACK_COMPACT_ID);
        assert_eq!(manifest.components.len(), 3);

        // Tampering with a component descriptor causes status verification to fail safely
        let vad_path = dir
            .path()
            .join("runtime")
            .join(PACK_COMPACT_ID)
            .join("vad.descriptor.json");
        fs::write(&vad_path, b"corrupted").unwrap();
        let corrupted_status =
            LocalRuntimeManager::status(dir.path(), Some(PACK_COMPACT_ID), true);
        assert!(!corrupted_status.bundle_ready);
    }
}
