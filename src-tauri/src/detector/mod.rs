use std::collections::{HashMap, HashSet};
use std::process::Command;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{HelpyError, HelpyResult};

/// Default cooldown window (in seconds) before re-alerting for the same call application.
pub const DEFAULT_DETECTOR_COOLDOWN_SECS: i64 = 300;

/// Event emitted when an active audio/video call application is detected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedCallEvent {
    pub app_name: String,
    pub suggested_title: String,
    pub detected_at: i64,
}

/// Abstraction over OS process enumeration for deterministic testing and platform probing.
pub trait ProcessProbe: Send + Sync {
    fn running_process_names(&self) -> HelpyResult<Vec<String>>;
}

/// Production process probe using `ps -A -o comm=` without invoking a shell.
#[derive(Debug, Clone, Default)]
pub struct SystemProcessProbe;

impl SystemProcessProbe {
    pub fn new() -> Self {
        Self
    }
}

impl ProcessProbe for SystemProcessProbe {
    fn running_process_names(&self) -> HelpyResult<Vec<String>> {
        let output = Command::new("ps")
            .args(["-A", "-o", "comm="])
            .output()
            .map_err(HelpyError::Io)?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(HelpyError::Audio(format!(
                "process probe failed with status {}: {}",
                output.status,
                stderr.trim()
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let names = stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(ToString::to_string)
            .collect();
        Ok(names)
    }
}

/// Configurable process probe for deterministic unit tests.
#[derive(Debug, Clone, Default)]
pub struct MockProcessProbe {
    pub processes: Vec<String>,
}

impl MockProcessProbe {
    pub fn new(processes: Vec<String>) -> Self {
        Self { processes }
    }

    pub fn set_processes(&mut self, processes: Vec<String>) {
        self.processes = processes;
    }
}

impl ProcessProbe for MockProcessProbe {
    fn running_process_names(&self) -> HelpyResult<Vec<String>> {
        Ok(self.processes.clone())
    }
}

const IGNORED_SYSTEM_PATH_MARKERS: &[&str] = &[
    "/privateframeworks/",
    "/usr/libexec/",
    "/system/library/frameworks/",
    "messagestored",
    "notificationcenter",
    "callservicesd",
    "avconferenced",
    "helper",
    "agent",
    "daemon",
    "updater",
    "crashpad",
    "renderer",
    "gpu",
];

const CALL_EXECUTABLES: &[(&str, &str)] = &[
    ("zoom.us", "Zoom"),
    ("cpthost", "Zoom"),
    ("msteams", "Microsoft Teams"),
    ("microsoft teams", "Microsoft Teams"),
    ("teams", "Microsoft Teams"),
    ("webex", "Cisco Webex"),
    ("cisco webex", "Cisco Webex"),
    ("cisco webex meetings", "Cisco Webex"),
    ("atmgr", "Cisco Webex"),
    ("facetime", "FaceTime"),
    ("around", "Around"),
    ("tuple", "Tuple"),
];

/// Stateful detector that inspects running processes and applies per-app cooldown deduplication.
#[derive(Debug, Clone)]
pub struct CallDetector {
    cooldown_secs: i64,
    last_seen: HashMap<String, i64>,
    dismissed_until: HashMap<String, i64>,
}

impl Default for CallDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl CallDetector {
    pub fn new() -> Self {
        Self::with_cooldown(DEFAULT_DETECTOR_COOLDOWN_SECS)
    }

    pub fn with_cooldown(cooldown_secs: i64) -> Self {
        Self {
            cooldown_secs: cooldown_secs.max(0),
            last_seen: HashMap::new(),
            dismissed_until: HashMap::new(),
        }
    }

    pub fn cooldown_secs(&self) -> i64 {
        self.cooldown_secs
    }

    /// Polls running processes using the current UTC wall-clock timestamp.
    pub fn poll(&mut self, probe: &dyn ProcessProbe) -> HelpyResult<Option<DetectedCallEvent>> {
        self.poll_at(probe, Utc::now().timestamp())
    }

    /// Polls running processes at an explicit epoch timestamp (`now_epoch`).
    pub fn poll_at(
        &mut self,
        probe: &dyn ProcessProbe,
        now_epoch: i64,
    ) -> HelpyResult<Option<DetectedCallEvent>> {
        let processes = probe.running_process_names()?;
        let mut seen_apps = HashSet::new();

        for proc_name in processes {
            let Some(app_name) = match_call_app(&proc_name) else {
                continue;
            };
            if !seen_apps.insert(app_name) {
                continue;
            }
            if self.is_suppressed(app_name, now_epoch) {
                continue;
            }

            let app = app_name.to_string();
            self.last_seen.insert(app.clone(), now_epoch);
            return Ok(Some(DetectedCallEvent {
                suggested_title: format!("{app} Meeting"),
                app_name: app,
                detected_at: now_epoch,
            }));
        }

        Ok(None)
    }

    /// Suppresses re-alerting for `app_name` for `cooldown_secs` starting at `now_epoch`.
    pub fn dismiss(&mut self, app_name: &str, now_epoch: i64) {
        self.dismissed_until
            .insert(app_name.to_string(), now_epoch + self.cooldown_secs);
    }

    fn is_suppressed(&self, app_name: &str, now_epoch: i64) -> bool {
        if let Some(&until) = self.dismissed_until.get(app_name) {
            if now_epoch < until {
                return true;
            }
        }
        if let Some(&prev_seen) = self.last_seen.get(app_name) {
            if now_epoch >= prev_seen && (now_epoch - prev_seen) < self.cooldown_secs {
                return true;
            }
        }
        false
    }
}

/// Maps a process path or executable name to a canonical active-call application name.
///
/// Filters out macOS background frameworks/daemons (e.g. `facetimemessagestored`, `avconferenced`,
/// `callservicesd`) and passive chat apps (`slack`, `discord`) to eliminate false call alerts.
pub fn match_call_app(process_name: &str) -> Option<&'static str> {
    let trimmed = process_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.to_ascii_lowercase();
    if IGNORED_SYSTEM_PATH_MARKERS
        .iter()
        .any(|marker| normalized.contains(marker))
    {
        return None;
    }
    let basename = normalized
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .unwrap_or("");
    if basename.is_empty() {
        return None;
    }
    let stem = basename.strip_suffix(".exe").unwrap_or(basename);
    for &(exe_name, canonical_name) in CALL_EXECUTABLES {
        if stem == exe_name {
            return Some(canonical_name);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v02_p2_call_detector_identifies_video_apps_with_cooldown_dedup() {
        let mut detector = CallDetector::with_cooldown(300);

        // Unrelated processes should not trigger an event
        let idle_probe = MockProcessProbe::new(vec![
            "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder".to_string(),
            "/usr/sbin/cfprefsd".to_string(),
        ]);
        assert_eq!(detector.poll_at(&idle_probe, 1_000).unwrap(), None);

        // Zoom detection via zoom.us path
        let zoom_probe = MockProcessProbe::new(vec![
            "/Applications/zoom.us.app/Contents/MacOS/zoom.us".to_string(),
            "/Applications/zoom.us.app/Contents/Frameworks/CptHost.app/Contents/MacOS/CptHost"
                .to_string(),
        ]);
        let first = detector.poll_at(&zoom_probe, 1_000).unwrap().unwrap();
        assert_eq!(first.app_name, "Zoom");
        assert_eq!(first.detected_at, 1_000);
        assert!(first.suggested_title.contains("Zoom"));

        // Repeated polls within cooldown window (300s) must deduplicate
        assert_eq!(detector.poll_at(&zoom_probe, 1_050).unwrap(), None);
        assert_eq!(detector.poll_at(&zoom_probe, 1_299).unwrap(), None);

        // Another call app (Microsoft Teams) can still alert independently while Zoom is in cooldown
        let both_probe = MockProcessProbe::new(vec![
            "zoom.us".to_string(),
            "/Applications/Microsoft Teams.app/Contents/MacOS/MSTeams".to_string(),
        ]);
        let teams_event = detector.poll_at(&both_probe, 1_100).unwrap().unwrap();
        assert_eq!(teams_event.app_name, "Microsoft Teams");
        assert_eq!(teams_event.detected_at, 1_100);

        // After cooldown elapses (>= 300s from 1000), Zoom resets and alerts again
        let second_zoom = detector.poll_at(&zoom_probe, 1_300).unwrap().unwrap();
        assert_eq!(second_zoom.app_name, "Zoom");
        assert_eq!(second_zoom.detected_at, 1_300);

        // Explicit dismiss suppresses re-alerting for cooldown_secs from dismiss timestamp
        detector.dismiss("Zoom", 1_310);
        assert_eq!(detector.poll_at(&zoom_probe, 1_600).unwrap(), None);
        assert_eq!(detector.poll_at(&zoom_probe, 1_609).unwrap(), None);

        // At dismiss_time + cooldown_secs, dismissal expires and Zoom can alert again
        let after_dismiss = detector.poll_at(&zoom_probe, 1_610).unwrap().unwrap();
        assert_eq!(after_dismiss.app_name, "Zoom");
        assert_eq!(after_dismiss.detected_at, 1_610);
    }

    #[test]
    fn v15_call_detector_ignores_macos_facetime_daemons_and_idle_chat_apps() {
        assert_eq!(
            match_call_app("/System/Library/PrivateFrameworks/FaceTimeMessageStore.framework/facetimemessagestored"),
            None
        );
        assert_eq!(match_call_app("/usr/libexec/avconferenced"), None);
        assert_eq!(
            match_call_app("/System/Library/PrivateFrameworks/TelephonyUtilities.framework/callservicesd"),
            None
        );
        assert_eq!(
            match_call_app("/Applications/Slack.app/Contents/MacOS/Slack"),
            None
        );
        assert_eq!(match_call_app("Discord"), None);

        assert_eq!(
            match_call_app("/System/Applications/FaceTime.app/Contents/MacOS/FaceTime"),
            Some("FaceTime")
        );
        assert_eq!(
            match_call_app("/Applications/zoom.us.app/Contents/MacOS/zoom.us"),
            Some("Zoom")
        );
        assert_eq!(match_call_app("CptHost"), Some("Zoom"));
        assert_eq!(
            match_call_app("/Applications/Microsoft Teams.app/Contents/MacOS/MSTeams"),
            Some("Microsoft Teams")
        );
    }
}
