use std::collections::BTreeMap;

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::repository::MeetingRepository;
use crate::domain::{DispatchStatus, Speaker};
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::{MeetingInsights, SuggestionType};

const ACTION_CHECKS_KEY_PREFIX: &str = "meeting_action_checks:";
pub const MEETING_PROJECT_KEY_PREFIX: &str = "meeting_project:";
const TELEMETRY_SCHEMA_VERSION: &str = "helpy.edge_telemetry.v1";
const MONOLOGUE_MERGE_GAP_MS: i64 = 3_000;

/// Per-meeting conversation and execution metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeetingAnalytics {
    pub meeting_id: String,
    pub title: String,
    pub started_at: i64,
    pub duration_seconds: i64,
    pub me_talk_ms: i64,
    pub others_talk_ms: i64,
    pub talk_to_listen_ratio: f64,
    pub longest_me_monologue_ms: i64,
    pub action_items_total: usize,
    pub action_items_completed: usize,
    pub speed_to_follow_up_seconds: Option<i64>,
    pub risk_alert_count: usize,
}

/// Daily call volume and duration rollup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyMeetingStat {
    pub date: String,
    pub meeting_count: usize,
    pub total_minutes: f64,
}

/// Keyword/tracker frequency across local meetings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerHit {
    pub keyword: String,
    pub match_count: usize,
    pub meeting_ids: Vec<String>,
}

/// Per-project aggregated telemetry metrics for B2B manager visibility (zero raw content).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectTelemetryRollup {
    pub project_name: String,
    pub meeting_count: usize,
    pub total_minutes: f64,
    pub action_items_total: usize,
    pub action_items_completed: usize,
    pub action_completion_rate: f64,
}

/// Aggregated workspace conversation and management analytics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceAnalytics {
    pub total_meetings: usize,
    pub total_call_minutes: f64,
    pub avg_duration_minutes: f64,
    pub avg_talk_to_listen_ratio: f64,
    pub action_completion_rate: f64,
    pub avg_speed_to_follow_up_seconds: Option<f64>,
    pub total_dispatches_sent: usize,
    pub meetings_by_day: Vec<DailyMeetingStat>,
    pub tracker_hits: Vec<TrackerHit>,
    pub per_meeting: Vec<MeetingAnalytics>,
    #[serde(default)]
    pub project_rollups: Vec<ProjectTelemetryRollup>,
}

/// Aggregate keyword count free of meeting identifiers or content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerKeywordCount {
    pub keyword: String,
    pub match_count: usize,
}

/// Level 1 Enterprise Edge Telemetry export containing strictly aggregate, PII-free metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrivacySafeTelemetryExport {
    pub schema_version: String,
    pub total_meetings: usize,
    pub total_call_minutes: f64,
    pub avg_duration_minutes: f64,
    pub avg_talk_to_listen_ratio: f64,
    pub action_completion_rate: f64,
    pub avg_speed_to_follow_up_seconds: Option<f64>,
    pub total_dispatches_sent: usize,
    pub total_action_items: usize,
    pub total_action_items_completed: usize,
    pub total_risk_alerts: usize,
    pub meetings_by_day: Vec<DailyMeetingStat>,
    pub tracker_keyword_counts: Vec<TrackerKeywordCount>,
    #[serde(default)]
    pub project_rollups: Vec<ProjectTelemetryRollup>,
}

/// Computes workspace-wide and per-meeting conversation, action, dispatch, and tracker analytics.
pub fn compute_workspace_analytics(
    repo: &MeetingRepository,
    tracker_keywords: &[String],
) -> HelpyResult<WorkspaceAnalytics> {
    let meetings = repo.list_meetings()?;

    let mut per_meeting = Vec::with_capacity(meetings.len());
    let mut daily_map: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut project_map: BTreeMap<String, (usize, f64, usize, usize)> = BTreeMap::new();
    let mut meeting_searchable_texts: Vec<(String, String)> = Vec::with_capacity(meetings.len());

    let mut total_duration_seconds: i64 = 0;
    let mut ratio_sum: f64 = 0.0;
    let mut ratio_count: usize = 0;
    let mut total_actions: usize = 0;
    let mut total_actions_completed: usize = 0;
    let mut follow_up_sum: i64 = 0;
    let mut follow_up_count: usize = 0;
    let mut total_dispatches_sent: usize = 0;

    for meeting in &meetings {
        let segments = repo.list_transcript_segments(&meeting.id)?;
        let dispatch_logs = repo.list_dispatch_logs(&meeting.id)?;

        let parsed_insights = meeting
            .insights_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<MeetingInsights>(raw).ok());

        let title = meeting
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                parsed_insights
                    .as_ref()
                    .map(|ins| ins.title.trim().to_string())
                    .filter(|t| !t.is_empty())
            })
            .unwrap_or_else(|| "Untitled Meeting".to_string());

        let duration_seconds = match meeting.ended_at {
            Some(ended_at) => (ended_at - meeting.started_at).max(0),
            None => segments.iter().map(|s| s.end_ms.max(0)).max().unwrap_or(0) / 1000,
        };
        total_duration_seconds += duration_seconds;

        let mut me_talk_ms: i64 = 0;
        let mut others_talk_ms: i64 = 0;
        let mut longest_me_monologue_ms: i64 = 0;
        let mut active_me_span: Option<(i64, i64)> = None;

        for seg in &segments {
            let start = seg.start_ms.max(0);
            let end = seg.end_ms.max(start);
            let seg_dur = end - start;

            match seg.speaker {
                Speaker::Me => {
                    me_talk_ms += seg_dur;
                    match active_me_span {
                        Some((cur_start, cur_end)) if start - cur_end <= MONOLOGUE_MERGE_GAP_MS => {
                            active_me_span = Some((cur_start, cur_end.max(end)));
                        }
                        _ => {
                            if let Some((cur_start, cur_end)) = active_me_span {
                                longest_me_monologue_ms =
                                    longest_me_monologue_ms.max(cur_end - cur_start);
                            }
                            active_me_span = Some((start, end));
                        }
                    }
                }
                Speaker::Others => {
                    others_talk_ms += seg_dur;
                    if let Some((cur_start, cur_end)) = active_me_span.take() {
                        longest_me_monologue_ms =
                            longest_me_monologue_ms.max(cur_end - cur_start);
                    }
                }
            }
        }
        if let Some((cur_start, cur_end)) = active_me_span {
            longest_me_monologue_ms = longest_me_monologue_ms.max(cur_end - cur_start);
        }

        let total_talk_ms = me_talk_ms + others_talk_ms;
        let talk_to_listen_ratio = if total_talk_ms > 0 {
            me_talk_ms as f64 / total_talk_ms as f64
        } else {
            0.0
        };
        if total_talk_ms > 0 {
            ratio_sum += talk_to_listen_ratio;
            ratio_count += 1;
        }

        let (action_items_total, risk_alert_count) = match &parsed_insights {
            Some(insights) => {
                let risks = insights
                    .follow_up_suggestions
                    .iter()
                    .filter(|s| s.kind == SuggestionType::RiskAlert)
                    .count();
                (insights.action_items.len(), risks)
            }
            None => (0, 0),
        };

        let checks_key = format!("{ACTION_CHECKS_KEY_PREFIX}{}", meeting.id);
        let checks: Vec<bool> = match repo.get_setting(&checks_key)? {
            Some(raw) => serde_json::from_str::<Vec<bool>>(&raw).unwrap_or_default(),
            None => Vec::new(),
        };
        let action_items_completed = checks
            .into_iter()
            .take(action_items_total)
            .filter(|&checked| checked)
            .count();

        total_actions += action_items_total;
        total_actions_completed += action_items_completed;

        let mut first_sent_at: Option<i64> = None;
        for log in &dispatch_logs {
            if log.status == DispatchStatus::Sent {
                total_dispatches_sent += 1;
                if let Some(sent_at) = log.sent_at {
                    first_sent_at = Some(match first_sent_at {
                        Some(existing) => existing.min(sent_at),
                        None => sent_at,
                    });
                }
            }
        }

        let speed_to_follow_up_seconds = match (meeting.ended_at, first_sent_at) {
            (Some(ended_at), Some(sent_at)) => {
                let delta = (sent_at - ended_at).max(0);
                follow_up_sum += delta;
                follow_up_count += 1;
                Some(delta)
            }
            _ => None,
        };

        let date_str = DateTime::from_timestamp(meeting.started_at, 0)
            .map(|dt| dt.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| "1970-01-01".to_string());
        let minutes = duration_seconds as f64 / 60.0;
        daily_map
            .entry(date_str)
            .and_modify(|(count, mins)| {
                *count += 1;
                *mins += minutes;
            })
            .or_insert((1, minutes));

        let project_name = infer_meeting_project(repo, &meeting.id, &title, &meeting.manual_notes);
        project_map
            .entry(project_name)
            .and_modify(|(count, mins, tot_act, done_act)| {
                *count += 1;
                *mins += minutes;
                *tot_act += action_items_total;
                *done_act += action_items_completed;
            })
            .or_insert((1, minutes, action_items_total, action_items_completed));

        let searchable = build_meeting_searchable_text(
            &title,
            &meeting.manual_notes,
            meeting.insights_json.as_deref(),
            &segments,
        );
        meeting_searchable_texts.push((meeting.id.clone(), searchable));

        per_meeting.push(MeetingAnalytics {
            meeting_id: meeting.id.clone(),
            title,
            started_at: meeting.started_at,
            duration_seconds,
            me_talk_ms,
            others_talk_ms,
            talk_to_listen_ratio,
            longest_me_monologue_ms,
            action_items_total,
            action_items_completed,
            speed_to_follow_up_seconds,
            risk_alert_count,
        });
    }

    let tracker_hits = compute_tracker_hits(&meeting_searchable_texts, tracker_keywords);

    let total_meetings = per_meeting.len();
    let total_call_minutes = total_duration_seconds as f64 / 60.0;
    let avg_duration_minutes = if total_meetings > 0 {
        total_call_minutes / total_meetings as f64
    } else {
        0.0
    };
    let avg_talk_to_listen_ratio = if ratio_count > 0 {
        ratio_sum / ratio_count as f64
    } else {
        0.0
    };
    let action_completion_rate = if total_actions > 0 {
        total_actions_completed as f64 / total_actions as f64
    } else {
        0.0
    };
    let avg_speed_to_follow_up_seconds = if follow_up_count > 0 {
        Some(follow_up_sum as f64 / follow_up_count as f64)
    } else {
        None
    };

    let meetings_by_day = daily_map
        .into_iter()
        .map(|(date, (meeting_count, total_minutes))| DailyMeetingStat {
            date,
            meeting_count,
            total_minutes,
        })
        .collect();

    let mut project_rollups: Vec<ProjectTelemetryRollup> = project_map
        .into_iter()
        .map(|(project_name, (meeting_count, total_minutes, action_items_total, action_items_completed))| {
            let rate = if action_items_total > 0 {
                action_items_completed as f64 / action_items_total as f64
            } else {
                0.0
            };
            ProjectTelemetryRollup {
                project_name,
                meeting_count,
                total_minutes,
                action_items_total,
                action_items_completed,
                action_completion_rate: rate,
            }
        })
        .collect();
    project_rollups.sort_by(|a, b| {
        b.total_minutes
            .partial_cmp(&a.total_minutes)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.project_name.cmp(&b.project_name))
    });

    Ok(WorkspaceAnalytics {
        total_meetings,
        total_call_minutes,
        avg_duration_minutes,
        avg_talk_to_listen_ratio,
        action_completion_rate,
        avg_speed_to_follow_up_seconds,
        total_dispatches_sent,
        meetings_by_day,
        tracker_hits,
        per_meeting,
        project_rollups,
    })
}

/// Exports strictly aggregate, PII-free Level 1 Enterprise Edge Telemetry JSON.
pub fn export_privacy_safe_telemetry_json(analytics: &WorkspaceAnalytics) -> HelpyResult<String> {
    let total_action_items: usize = analytics
        .per_meeting
        .iter()
        .map(|m| m.action_items_total)
        .sum();
    let total_action_items_completed: usize = analytics
        .per_meeting
        .iter()
        .map(|m| m.action_items_completed)
        .sum();
    let total_risk_alerts: usize = analytics
        .per_meeting
        .iter()
        .map(|m| m.risk_alert_count)
        .sum();

    let tracker_keyword_counts = analytics
        .tracker_hits
        .iter()
        .map(|hit| TrackerKeywordCount {
            keyword: hit.keyword.clone(),
            match_count: hit.match_count,
        })
        .collect();

    let export = PrivacySafeTelemetryExport {
        schema_version: TELEMETRY_SCHEMA_VERSION.to_string(),
        total_meetings: analytics.total_meetings,
        total_call_minutes: analytics.total_call_minutes,
        avg_duration_minutes: analytics.avg_duration_minutes,
        avg_talk_to_listen_ratio: analytics.avg_talk_to_listen_ratio,
        action_completion_rate: analytics.action_completion_rate,
        avg_speed_to_follow_up_seconds: analytics.avg_speed_to_follow_up_seconds,
        total_dispatches_sent: analytics.total_dispatches_sent,
        total_action_items,
        total_action_items_completed,
        total_risk_alerts,
        meetings_by_day: analytics.meetings_by_day.clone(),
        tracker_keyword_counts,
        project_rollups: analytics.project_rollups.clone(),
    };

    serde_json::to_string_pretty(&export)
        .map_err(|e| HelpyError::Validation(format!("failed to serialize telemetry export: {e}")))
}

/// Resolves the project/client label for a meeting from explicit settings or structural markers.
pub fn infer_meeting_project(
    repo: &MeetingRepository,
    meeting_id: &str,
    title: &str,
    manual_notes: &str,
) -> String {
    let key = format!("{MEETING_PROJECT_KEY_PREFIX}{meeting_id}");
    if let Ok(Some(raw)) = repo.get_setting(&key) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(clean) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return clean.chars().take(48).collect();
            }
        }
    }

    for line in manual_notes.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        for prefix in ["project:", "client:", "proyecto:", "cliente:"] {
            if lower.starts_with(prefix) {
                let candidate = trimmed[prefix.len()..].trim();
                if !candidate.is_empty() {
                    return candidate.chars().take(48).collect();
                }
            }
        }
    }

    let trimmed_title = title.trim();
    if trimmed_title.starts_with('[') {
        if let Some(end_idx) = trimmed_title.find(']') {
            let tag = trimmed_title[1..end_idx].trim();
            if !tag.is_empty() && tag.len() <= 40 {
                return tag.to_string();
            }
        }
    }

    for sep in [" - ", " | ", ": "] {
        if let Some(pos) = trimmed_title.find(sep) {
            let prefix = trimmed_title[..pos].trim();
            if prefix.len() >= 2 && prefix.len() <= 36 {
                return prefix.to_string();
            }
        }
    }

    "General".to_string()
}

/// Persists an explicit project/client tag for `meeting_id` in `app_settings`.
pub fn set_meeting_project_setting(
    repo: &MeetingRepository,
    meeting_id: &str,
    project_name: &str,
) -> HelpyResult<String> {
    let _ = repo.get_meeting(meeting_id)?;
    let normalized: String = project_name.trim().chars().take(48).collect();
    let final_name = if normalized.is_empty() {
        "General".to_string()
    } else {
        normalized
    };
    let key = format!("{MEETING_PROJECT_KEY_PREFIX}{meeting_id}");
    let json_val = serde_json::to_string(&final_name).map_err(|e| {
        HelpyError::Validation(format!("failed to encode project name: {e}"))
    })?;
    repo.set_setting(&key, &json_val)?;
    Ok(final_name)
}

fn build_meeting_searchable_text(
    title: &str,
    manual_notes: &str,
    insights_json: Option<&str>,
    segments: &[crate::domain::TranscriptSegment],
) -> String {
    let mut parts = Vec::new();
    if !title.trim().is_empty() {
        parts.push(title.trim().to_string());
    }
    if !manual_notes.trim().is_empty() {
        parts.push(manual_notes.trim().to_string());
    }
    if let Some(raw_insights) = insights_json {
        if let Ok(val) = serde_json::from_str::<Value>(raw_insights) {
            collect_json_strings(&val, &mut parts);
        }
    }
    for seg in segments {
        if !seg.text.trim().is_empty() {
            parts.push(seg.text.trim().to_string());
        }
    }
    parts.join("\n").to_ascii_lowercase()
}

fn collect_json_strings(val: &Value, out: &mut Vec<String>) {
    match val {
        Value::String(s) => {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_json_strings(item, out);
            }
        }
        Value::Object(map) => {
            for v in map.values() {
                collect_json_strings(v, out);
            }
        }
        _ => {}
    }
}

fn compute_tracker_hits(
    meeting_texts: &[(String, String)],
    tracker_keywords: &[String],
) -> Vec<TrackerHit> {
    let mut hits = Vec::new();
    for raw_kw in tracker_keywords {
        let trimmed = raw_kw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let needle = trimmed.to_ascii_lowercase();
        let mut match_count: usize = 0;
        let mut meeting_ids = Vec::new();

        for (meeting_id, haystack) in meeting_texts {
            let count = haystack.matches(&needle).count();
            if count > 0 {
                match_count += count;
                meeting_ids.push(meeting_id.clone());
            }
        }

        hits.push(TrackerHit {
            keyword: trimmed.to_string(),
            match_count,
            meeting_ids,
        });
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::domain::{Connector, MeetingStatus};
    use crate::llm::schema::{
        ActionItem, ActionOwner, ActionPriority, FollowUpSuggestion, MeetingLanguage,
    };

    #[test]
    fn v02_p2_analytics_computes_talk_ratio_minutes_speed_to_followup_and_edge_telemetry() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        // Meeting 1: 10 minutes (600s), started_at = 1_700_000_000, ended_at = 1_700_000_600
        repo.create_meeting(
            "mtg-ana-1",
            Some("Confidential Enterprise Pricing Call"),
            1_700_000_000,
        )
        .unwrap();
        {
            let conn = db.lock_conn().unwrap();
            conn.execute(
                "UPDATE meetings SET status = ?1, ended_at = ?2 WHERE id = ?3",
                rusqlite::params![
                    MeetingStatus::Completed.as_str(),
                    1_700_000_600_i64,
                    "mtg-ana-1"
                ],
            )
            .unwrap();
        }
        repo.update_manual_notes(
            "mtg-ana-1",
            "Secret customer contact: Jane Doe <jane@secretcorp.invalid>. Discussed pricing.",
        )
        .unwrap();

        // Transcript segments:
        // Me [0..4000] + Me [5500..9000] -> gap 1500ms <= 3000ms -> merged monologue 9000ms!
        // Others [10000..15000] -> 5000ms (breaks Me monologue)
        // Me [16000..18500] -> 2500ms
        // Total Me = 4000 + 3500 + 2500 = 10000ms; Total Others = 5000ms; ratio = 10000/15000 = 2/3
        repo.append_transcript_segment(
            "mtg-ana-1",
            Speaker::Me,
            0,
            4_000,
            "Hello team, let us review the enterprise pricing tier today.",
        )
        .unwrap();
        repo.append_transcript_segment(
            "mtg-ana-1",
            Speaker::Me,
            5_500,
            9_000,
            "Specifically we should check the annual discount budget.",
        )
        .unwrap();
        repo.append_transcript_segment(
            "mtg-ana-1",
            Speaker::Others,
            10_000,
            15_000,
            "Our procurement team needs SOC2 documentation before Friday.",
        )
        .unwrap();
        repo.append_transcript_segment(
            "mtg-ana-1",
            Speaker::Me,
            16_000,
            18_500,
            "Understood, I will share the SOC2 packet right after this call.",
        )
        .unwrap();

        let insights = MeetingInsights {
            title: "Confidential Enterprise Pricing Call".to_string(),
            language: MeetingLanguage::En,
            executive_summary: "Discussed enterprise pricing and SOC2 requirements.".to_string(),
            key_decisions: vec!["Send annual pricing quote".to_string()],
            action_items: vec![
                ActionItem {
                    task: "Send SOC2 packet".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Today".to_string()),
                    priority: ActionPriority::High,
                },
                ActionItem {
                    task: "Confirm legal redlines".to_string(),
                    owner: ActionOwner::Other,
                    due_hint: Some("Friday".to_string()),
                    priority: ActionPriority::Medium,
                },
            ],
            follow_up_suggestions: vec![
                FollowUpSuggestion {
                    kind: SuggestionType::RiskAlert,
                    title: "Procurement timeline risk".to_string(),
                    suggested_content: "SOC2 packet required before Friday cutoff.".to_string(),
                },
                FollowUpSuggestion {
                    kind: SuggestionType::EmailDraft,
                    title: "Follow-up email".to_string(),
                    suggested_content: "Sharing the pricing proposal.".to_string(),
                },
            ],
            open_questions: vec![],
            ..Default::default()
        };
        repo.set_insights_json("mtg-ana-1", &serde_json::to_string(&insights).unwrap())
            .unwrap();
        repo.set_setting("meeting_action_checks:mtg-ana-1", "[true, false]")
            .unwrap();

        // Dispatch sent 120s after meeting ended
        repo.upsert_connector(&Connector {
            id: "conn-1".to_string(),
            connector_type: "markdown".to_string(),
            name: "Local Vault".to_string(),
            config_json: r#"{"output_dir":"/tmp/vault"}"#.to_string(),
            enabled: true,
            auto_dispatch: false,
        })
        .unwrap();
        repo.insert_pending_dispatch("disp-1", "mtg-ana-1", "conn-1", "idem-ana-1")
            .unwrap();
        repo.mark_dispatch_sent("disp-1", 1_700_000_720).unwrap();

        let trackers = vec!["pricing".to_string(), "SOC2".to_string(), "competitor".to_string()];
        let analytics = compute_workspace_analytics(&repo, &trackers).unwrap();

        assert_eq!(analytics.total_meetings, 1);
        assert!((analytics.total_call_minutes - 10.0).abs() < 1e-6);
        assert!((analytics.avg_duration_minutes - 10.0).abs() < 1e-6);
        assert!((analytics.avg_talk_to_listen_ratio - (10_000.0 / 15_000.0)).abs() < 1e-6);
        assert!((analytics.action_completion_rate - 0.5).abs() < 1e-6);
        assert_eq!(analytics.avg_speed_to_follow_up_seconds, Some(120.0));
        assert_eq!(analytics.total_dispatches_sent, 1);
        assert_eq!(analytics.meetings_by_day.len(), 1);
        assert_eq!(analytics.meetings_by_day[0].meeting_count, 1);

        let m = &analytics.per_meeting[0];
        assert_eq!(m.me_talk_ms, 10_000);
        assert_eq!(m.others_talk_ms, 5_000);
        assert!((m.talk_to_listen_ratio - (10_000.0 / 15_000.0)).abs() < 1e-6);
        assert_eq!(m.longest_me_monologue_ms, 9_000);
        assert_eq!(m.action_items_total, 2);
        assert_eq!(m.action_items_completed, 1);
        assert_eq!(m.speed_to_follow_up_seconds, Some(120));
        assert_eq!(m.risk_alert_count, 1);

        let pricing_hit = analytics
            .tracker_hits
            .iter()
            .find(|h| h.keyword == "pricing")
            .unwrap();
        assert!(pricing_hit.match_count >= 3);
        assert_eq!(pricing_hit.meeting_ids, vec!["mtg-ana-1".to_string()]);

        let soc2_hit = analytics
            .tracker_hits
            .iter()
            .find(|h| h.keyword == "SOC2")
            .unwrap();
        assert!(soc2_hit.match_count >= 4);

        let competitor_hit = analytics
            .tracker_hits
            .iter()
            .find(|h| h.keyword == "competitor")
            .unwrap();
        assert_eq!(competitor_hit.match_count, 0);
        assert!(competitor_hit.meeting_ids.is_empty());

        // Verify Level 1 Enterprise Edge Telemetry contains aggregate metrics and ZERO PII/raw content
        let telemetry_json = export_privacy_safe_telemetry_json(&analytics).unwrap();
        let parsed: PrivacySafeTelemetryExport = serde_json::from_str(&telemetry_json).unwrap();
        assert_eq!(parsed.schema_version, TELEMETRY_SCHEMA_VERSION);
        assert_eq!(parsed.total_meetings, 1);
        assert_eq!(parsed.total_action_items, 2);
        assert_eq!(parsed.total_action_items_completed, 1);
        assert_eq!(parsed.total_risk_alerts, 1);

        assert!(!telemetry_json.contains("Confidential Enterprise Pricing Call"));
        assert!(!telemetry_json.contains("Jane Doe"));
        assert!(!telemetry_json.contains("jane@secretcorp.invalid"));
        assert!(!telemetry_json.contains("Hello team"));
        assert!(!telemetry_json.contains("procurement team"));
        assert!(!telemetry_json.contains("mtg-ana-1"));
        assert_eq!(parsed.project_rollups.len(), 1);
        assert_eq!(parsed.project_rollups[0].project_name, "General");
    }

    #[test]
    fn v10_project_rollups_aggregate_explicit_and_prefixed_client_projects() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        repo.create_meeting("mtg-proj-1", Some("Acme Corp - Kickoff"), 1_700_010_000)
            .unwrap();
        repo.transition_meeting_status("mtg-proj-1", MeetingStatus::Recording)
            .unwrap();
        repo.update_meeting_timestamps("mtg-proj-1", 1_700_010_000, Some(1_700_011_800))
            .unwrap();

        repo.create_meeting("mtg-proj-2", Some("Sprint Retro"), 1_700_020_000)
            .unwrap();
        repo.transition_meeting_status("mtg-proj-2", MeetingStatus::Recording)
            .unwrap();
        repo.update_meeting_timestamps("mtg-proj-2", 1_700_020_000, Some(1_700_020_600))
            .unwrap();
        set_meeting_project_setting(&repo, "mtg-proj-2", "Platform v1").unwrap();

        let analytics = compute_workspace_analytics(&repo, &[]).unwrap();
        assert_eq!(analytics.project_rollups.len(), 2);
        assert_eq!(analytics.project_rollups[0].project_name, "Acme Corp");
        assert!((analytics.project_rollups[0].total_minutes - 30.0).abs() < 1e-6);
        assert_eq!(analytics.project_rollups[1].project_name, "Platform v1");
        assert!((analytics.project_rollups[1].total_minutes - 10.0).abs() < 1e-6);
    }
}
