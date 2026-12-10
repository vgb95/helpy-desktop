use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::db::repository::MeetingRepository;
use crate::domain::{DispatchLog, DispatchStatus, Speaker, TranscriptSegment};
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::{MeetingInsights, SuggestionType};

const ACTION_CHECKS_KEY_PREFIX: &str = "meeting_action_checks:";
pub const MEETING_PROJECT_KEY_PREFIX: &str = "meeting_project:";
pub const MEETING_FOLLOWUP_AT_KEY_PREFIX: &str = "meeting_followup_at:";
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
    let all_segments = repo.list_all_transcript_segments()?;
    let all_dispatch_logs = repo.list_all_dispatch_logs()?;
    let meeting_settings = repo.list_settings_with_prefix("meeting_")?;

    let mut segments_by_meeting: HashMap<String, Vec<TranscriptSegment>> = HashMap::new();
    for seg in all_segments {
        segments_by_meeting
            .entry(seg.meeting_id.clone())
            .or_default()
            .push(seg);
    }

    let mut dispatches_by_meeting: HashMap<String, Vec<DispatchLog>> = HashMap::new();
    for log in all_dispatch_logs {
        dispatches_by_meeting
            .entry(log.meeting_id.clone())
            .or_default()
            .push(log);
    }

    let mut checks_by_meeting: HashMap<String, Vec<bool>> = HashMap::new();
    let mut project_by_meeting: HashMap<String, String> = HashMap::new();
    let mut followup_by_meeting: HashMap<String, i64> = HashMap::new();

    for (key, raw_json) in meeting_settings {
        if let Some(meeting_id) = key.strip_prefix(ACTION_CHECKS_KEY_PREFIX) {
            if let Ok(parsed) = serde_json::from_str::<Vec<bool>>(&raw_json) {
                checks_by_meeting.insert(meeting_id.to_string(), parsed);
            }
        } else if let Some(meeting_id) = key.strip_prefix(MEETING_PROJECT_KEY_PREFIX) {
            if let Ok(parsed) = serde_json::from_str::<String>(&raw_json) {
                let clean: String = parsed.trim().chars().take(48).collect();
                if !clean.is_empty() {
                    project_by_meeting.insert(meeting_id.to_string(), clean);
                }
            }
        } else if let Some(meeting_id) = key.strip_prefix(MEETING_FOLLOWUP_AT_KEY_PREFIX) {
            if let Ok(ts) = serde_json::from_str::<i64>(&raw_json) {
                followup_by_meeting.insert(meeting_id.to_string(), ts);
            }
        }
    }

    let mut per_meeting = Vec::with_capacity(meetings.len());
    let mut daily_map: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut project_map: BTreeMap<String, (usize, f64, usize, usize)> = BTreeMap::new();
    let mut meeting_searchable_texts: Vec<(String, String)> = Vec::with_capacity(meetings.len());

    let mut total_duration_seconds: i64 = 0;
    let mut timed_call_count: usize = 0;
    let mut weighted_me_talk_ms: i64 = 0;
    let mut weighted_total_talk_ms: i64 = 0;
    let mut total_actions: usize = 0;
    let mut total_actions_completed: usize = 0;
    let mut follow_up_sum: i64 = 0;
    let mut follow_up_count: usize = 0;
    let mut total_dispatches_sent: usize = 0;

    for meeting in &meetings {
        let segments = segments_by_meeting
            .remove(&meeting.id)
            .unwrap_or_default();
        let dispatch_logs = dispatches_by_meeting
            .remove(&meeting.id)
            .unwrap_or_default();
        let is_solo_note = meeting.id.starts_with("note-");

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

        // Never use wall-clock (ended_at - started_at) on text-only solo notes edited hours later.
        let segment_span_seconds = segments.iter().map(|s| s.end_ms.max(0)).max().unwrap_or(0) / 1000;
        let duration_seconds = if is_solo_note {
            segment_span_seconds
        } else {
            match meeting.ended_at {
                Some(ended_at) => (ended_at - meeting.started_at).max(0),
                None => segment_span_seconds,
            }
        };
        total_duration_seconds += duration_seconds;
        if !is_solo_note || duration_seconds > 0 {
            timed_call_count += 1;
        }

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
        if total_talk_ms > 0 && (!is_solo_note || others_talk_ms > 0) {
            weighted_me_talk_ms += me_talk_ms;
            weighted_total_talk_ms += total_talk_ms;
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

        let checks = checks_by_meeting.remove(&meeting.id).unwrap_or_default();
        let action_items_completed = checks
            .into_iter()
            .take(action_items_total)
            .filter(|&checked| checked)
            .count();

        total_actions += action_items_total;
        total_actions_completed += action_items_completed;

        let mut first_sent_at: Option<i64> = followup_by_meeting.remove(&meeting.id);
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
            .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| "1970-01-01".to_string());
        let minutes = duration_seconds as f64 / 60.0;
        daily_map
            .entry(date_str)
            .and_modify(|(count, mins)| {
                *count += 1;
                *mins += minutes;
            })
            .or_insert((1, minutes));

        let project_name = project_by_meeting
            .remove(&meeting.id)
            .unwrap_or_else(|| resolve_project_from_text(&title, &meeting.manual_notes));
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
            parsed_insights.as_ref(),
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
    let avg_duration_minutes = if timed_call_count > 0 {
        total_call_minutes / timed_call_count as f64
    } else {
        0.0
    };
    let avg_talk_to_listen_ratio = if weighted_total_talk_ms > 0 {
        weighted_me_talk_ms as f64 / weighted_total_talk_ms as f64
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
        if let Ok(val) = serde_json::from_str::<String>(&raw) {
            let clean = val.trim();
            if !clean.is_empty() {
                return clean.chars().take(48).collect();
            }
        }
    }

    resolve_project_from_text(title, manual_notes)
}

fn resolve_project_from_text(title: &str, manual_notes: &str) -> String {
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
            let prefix_lower = prefix.to_ascii_lowercase();
            let is_generic_colon = sep == ": "
                && matches!(
                    prefix_lower.as_str(),
                    "re" | "fw" | "fwd" | "1:1" | "1-1" | "follow-up" | "followup" | "note" | "nota" | "sync"
                );
            if !is_generic_colon && prefix.len() >= 2 && prefix.len() <= 36 {
                return prefix.to_string();
            }
        }
    }

    "General".to_string()
}

/// Persists the earliest smart-action follow-up timestamp for `meeting_id` so follow-up speed works
/// even without legacy connector dispatch logs.
pub fn record_smart_followup_timestamp(
    repo: &MeetingRepository,
    meeting_id: &str,
    sent_at: i64,
) -> HelpyResult<()> {
    let key = format!("{MEETING_FOLLOWUP_AT_KEY_PREFIX}{meeting_id}");
    if let Ok(Some(raw)) = repo.get_setting(&key) {
        if let Ok(existing) = serde_json::from_str::<i64>(&raw) {
            if existing <= sent_at {
                return Ok(());
            }
        }
    }
    let val = serde_json::to_string(&sent_at)
        .map_err(|e| HelpyError::Validation(format!("failed to encode followup timestamp: {e}")))?;
    repo.set_setting(&key, &val)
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
    insights: Option<&MeetingInsights>,
    segments: &[TranscriptSegment],
) -> String {
    let mut parts = Vec::new();
    if !title.trim().is_empty() {
        parts.push(title.trim().to_string());
    }
    if !manual_notes.trim().is_empty() {
        parts.push(manual_notes.trim().to_string());
    }
    if let Some(ins) = insights {
        if !ins.executive_summary.trim().is_empty() {
            parts.push(ins.executive_summary.trim().to_string());
        }
        for d in &ins.key_decisions {
            if !d.trim().is_empty() {
                parts.push(d.trim().to_string());
            }
        }
        for item in &ins.action_items {
            if !item.task.trim().is_empty() {
                parts.push(item.task.trim().to_string());
            }
        }
        for sug in &ins.follow_up_suggestions {
            if !sug.title.trim().is_empty() {
                parts.push(sug.title.trim().to_string());
            }
            if !sug.suggested_content.trim().is_empty() {
                parts.push(sug.suggested_content.trim().to_string());
            }
        }
        for q in &ins.open_questions {
            if !q.trim().is_empty() {
                parts.push(q.trim().to_string());
            }
        }
        for draft in &ins.email_drafts {
            if !draft.subject.trim().is_empty() {
                parts.push(draft.subject.trim().to_string());
            }
        }
        for msg in &ins.message_drafts {
            if !msg.message.trim().is_empty() {
                parts.push(msg.message.trim().to_string());
            }
        }
        for prop in &ins.proposal_drafts {
            if !prop.title.trim().is_empty() {
                parts.push(prop.title.trim().to_string());
            }
            if !prop.scope_summary.trim().is_empty() {
                parts.push(prop.scope_summary.trim().to_string());
            }
        }
        for rem in &ins.reminder_tasks {
            if !rem.title.trim().is_empty() {
                parts.push(rem.title.trim().to_string());
            }
        }
    }
    for seg in segments {
        if !seg.text.trim().is_empty() {
            parts.push(seg.text.trim().to_string());
        }
    }
    parts.join("\n").to_ascii_lowercase()
}

fn count_word_boundary_matches(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut count = 0;
    let mut start = 0;
    let needle_first_alnum = needle.chars().next().is_some_and(char::is_alphanumeric);
    let needle_last_alnum = needle.chars().next_back().is_some_and(char::is_alphanumeric);

    while let Some(rel_idx) = haystack[start..].find(needle) {
        let abs_idx = start + rel_idx;
        let end_idx = abs_idx + needle.len();
        let left_ok = !needle_first_alnum
            || haystack[..abs_idx]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
        let right_ok = !needle_last_alnum
            || haystack[end_idx..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric());
        if left_ok && right_ok {
            count += 1;
        }
        start = abs_idx + needle.len().max(1);
    }
    count
}

fn compute_tracker_hits(
    meeting_texts: &[(String, String)],
    tracker_keywords: &[String],
) -> Vec<TrackerHit> {
    let mut hits = Vec::new();
    let mut seen_keywords = HashSet::new();
    for raw_kw in tracker_keywords {
        let trimmed = raw_kw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let needle = trimmed.to_ascii_lowercase();
        if !seen_keywords.insert(needle.clone()) {
            continue;
        }
        let mut match_count: usize = 0;
        let mut meeting_ids = Vec::new();

        for (meeting_id, haystack) in meeting_texts {
            let count = count_word_boundary_matches(haystack, &needle);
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

    #[test]
    fn v20_analytics_excludes_solo_note_durations_weights_talk_ratio_and_dedups_trackers() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        // Solo note created 4 hours earlier should have 0 call duration and not bias talk ratio.
        repo.create_meeting("note-solo-1", Some("1:1: Founder notes"), 1_700_000_000)
            .unwrap();
        repo.update_manual_notes("note-solo-1", "Said email daily ai pricing Pricing")
            .unwrap();
        repo.update_meeting_timestamps("note-solo-1", 1_700_000_000, Some(1_700_014_400))
            .unwrap();

        // Call 1: 10s quick call, 100% me
        repo.create_meeting("mtg-short", Some("Quick ping"), 1_700_020_000)
            .unwrap();
        repo.update_meeting_timestamps("mtg-short", 1_700_020_000, Some(1_700_020_010))
            .unwrap();
        repo.append_transcript_segment("mtg-short", Speaker::Me, 0, 2_000, "Hey")
            .unwrap();

        // Call 2: 20s others + 18s me -> total weighted me = 20_000ms / 40_000ms = 0.50
        repo.create_meeting("mtg-main", Some("Client review"), 1_700_030_000)
            .unwrap();
        repo.update_meeting_timestamps("mtg-main", 1_700_030_000, Some(1_700_030_600))
            .unwrap();
        repo.append_transcript_segment("mtg-main", Speaker::Me, 0, 18_000, "Proposal walkthrough")
            .unwrap();
        repo.append_transcript_segment("mtg-main", Speaker::Others, 18_000, 38_000, "Sounds good")
            .unwrap();

        let analytics = compute_workspace_analytics(
            &repo,
            &[
                "pricing".to_string(),
                "ai".to_string(),
                "Pricing".to_string(),
            ],
        )
        .unwrap();

        let note_stats = analytics
            .per_meeting
            .iter()
            .find(|m| m.meeting_id == "note-solo-1")
            .unwrap();
        assert_eq!(note_stats.duration_seconds, 0);
        // Weighted ratio = (2_000 + 18_000) / (2_000 + 18_000 + 20_000) = 0.50
        assert!((analytics.avg_talk_to_listen_ratio - 0.5).abs() < 1e-6);
        // Average call duration divides by the 2 actual calls (~610s / 2), not diluted by solo note.
        assert!((analytics.total_call_minutes - (610.0 / 60.0)).abs() < 1e-6);
        assert!((analytics.avg_duration_minutes - (305.0 / 60.0)).abs() < 1e-6);
        // Tracker keywords deduplicated (2 unique) and word-boundary matched ("ai" does not match "said"/"email"/"daily").
        assert_eq!(analytics.tracker_hits.len(), 2);
        let ai_hit = analytics
            .tracker_hits
            .iter()
            .find(|h| h.keyword == "ai")
            .unwrap();
        assert_eq!(ai_hit.match_count, 1);
        let pricing_hit = analytics
            .tracker_hits
            .iter()
            .find(|h| h.keyword == "pricing")
            .unwrap();
        assert_eq!(pricing_hit.match_count, 2);
        // "1:1: Founder notes" does not turn into a bogus "1:1" project.
        assert!(!analytics
            .project_rollups
            .iter()
            .any(|p| p.project_name == "1:1"));
    }
}
