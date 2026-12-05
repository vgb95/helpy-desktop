use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::db::repository::MeetingRepository;
use crate::domain::MeetingSearchResult;
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::MeetingInsights;

const ACTION_CHECKS_KEY_PREFIX: &str = "meeting_action_checks:";
const MAX_RELATED_MEETINGS: usize = 5;
const MAX_SEARCH_TOKENS: usize = 16;

/// Participant attached to a native calendar event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarAttendee {
    pub name: Option<String>,
    pub email: Option<String>,
}

/// Normalized upcoming or active calendar event from EventKit or a mock provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub start_at: i64,
    pub end_at: i64,
    pub attendees: Vec<CalendarAttendee>,
    pub notes: Option<String>,
    pub meeting_url: Option<String>,
}

/// Response returned by a `CalendarProvider` query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarQueryResponse {
    pub status: String,
    pub events: Vec<CalendarEvent>,
}

/// Pre-meeting context assembled from local SQLite FTS5 history for an upcoming calendar event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreMeetingBrief {
    pub event: CalendarEvent,
    pub related_meetings: Vec<MeetingSearchResult>,
    pub open_action_items: Vec<String>,
    pub last_summary: Option<String>,
}

/// Abstraction over native OS calendar queries for production and deterministic tests.
pub trait CalendarProvider: Send + Sync {
    fn upcoming_events(
        &self,
        lookback_secs: i64,
        lookahead_secs: i64,
    ) -> HelpyResult<CalendarQueryResponse>;
}

/// macOS `EventKit` calendar provider backed by the Objective-C FFI shim.
#[derive(Debug, Clone, Default)]
pub struct MacOsEventKitProvider;

impl MacOsEventKitProvider {
    pub fn new() -> Self {
        Self
    }

    /// Requests interactive Calendar permission on macOS when triggered explicitly by the user.
    pub fn request_access(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            unsafe { macos_ffi::helpy_eventkit_request_access() }
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_ffi {
    use std::ffi::CStr;
    use std::os::raw::c_char;

    extern "C" {
        pub fn helpy_eventkit_upcoming_json(
            lookback_secs: i64,
            lookahead_secs: i64,
        ) -> *mut c_char;
        pub fn helpy_eventkit_request_access() -> bool;
        pub fn helpy_eventkit_free_string(ptr: *mut c_char);
    }

    pub fn query_upcoming_json(lookback_secs: i64, lookahead_secs: i64) -> Result<String, String> {
        let raw_ptr = unsafe { helpy_eventkit_upcoming_json(lookback_secs, lookahead_secs) };
        if raw_ptr.is_null() {
            return Err("EventKit FFI returned a null JSON pointer".to_string());
        }
        let json_res = unsafe { CStr::from_ptr(raw_ptr) }
            .to_str()
            .map(ToString::to_string)
            .map_err(|e| format!("EventKit FFI returned invalid UTF-8: {e}"));
        unsafe { helpy_eventkit_free_string(raw_ptr) };
        json_res
    }
}

impl CalendarProvider for MacOsEventKitProvider {
    fn upcoming_events(
        &self,
        lookback_secs: i64,
        lookahead_secs: i64,
    ) -> HelpyResult<CalendarQueryResponse> {
        #[cfg(target_os = "macos")]
        {
            let json_str = macos_ffi::query_upcoming_json(lookback_secs, lookahead_secs)
                .map_err(HelpyError::Inference)?;
            serde_json::from_str::<CalendarQueryResponse>(&json_str).map_err(|e| {
                HelpyError::Validation(format!("failed to parse EventKit response JSON: {e}"))
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (lookback_secs, lookahead_secs);
            Ok(CalendarQueryResponse {
                status: "unavailable".to_string(),
                events: Vec::new(),
            })
        }
    }
}

/// Configurable mock calendar provider for deterministic tests.
#[derive(Debug, Clone)]
pub struct MockCalendarProvider {
    pub response: CalendarQueryResponse,
}

impl MockCalendarProvider {
    pub fn new(status: impl Into<String>, events: Vec<CalendarEvent>) -> Self {
        Self {
            response: CalendarQueryResponse {
                status: status.into(),
                events,
            },
        }
    }

    pub fn with_events(events: Vec<CalendarEvent>) -> Self {
        Self::new("ok", events)
    }
}

impl CalendarProvider for MockCalendarProvider {
    fn upcoming_events(
        &self,
        _lookback_secs: i64,
        _lookahead_secs: i64,
    ) -> HelpyResult<CalendarQueryResponse> {
        Ok(self.response.clone())
    }
}

/// Builds a `PreMeetingBrief` by querying local FTS5 meeting history for tokens from the event title and attendees.
pub fn build_pre_meeting_brief(
    repo: &MeetingRepository,
    event: &CalendarEvent,
) -> HelpyResult<PreMeetingBrief> {
    let tokens = extract_search_tokens(event);

    struct AggregatedHit {
        token_hits: usize,
        best_rank: f64,
        result: MeetingSearchResult,
    }

    let mut aggregated: HashMap<String, AggregatedHit> = HashMap::new();
    for token in tokens {
        let hits = repo.search_meetings_fts(&token)?;
        let mut seen_in_token = HashSet::new();
        for hit in hits {
            let meeting_id = hit.meeting.id.clone();
            if !seen_in_token.insert(meeting_id.clone()) {
                continue;
            }
            aggregated
                .entry(meeting_id)
                .and_modify(|entry| {
                    entry.token_hits += 1;
                    if hit.rank < entry.best_rank {
                        entry.best_rank = hit.rank;
                        entry.result = hit.clone();
                    }
                })
                .or_insert(AggregatedHit {
                    token_hits: 1,
                    best_rank: hit.rank,
                    result: hit,
                });
        }
    }

    let mut ranked: Vec<AggregatedHit> = aggregated.into_values().collect();
    ranked.sort_by(|a, b| {
        b.token_hits
            .cmp(&a.token_hits)
            .then_with(|| b.result.meeting.started_at.cmp(&a.result.meeting.started_at))
            .then_with(|| {
                a.best_rank
                    .partial_cmp(&b.best_rank)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    ranked.truncate(MAX_RELATED_MEETINGS);

    let related_meetings: Vec<MeetingSearchResult> =
        ranked.into_iter().map(|entry| entry.result).collect();

    // Order a view newest-first to pick the most recent summary and collect open action items.
    let mut chronological_desc: Vec<&MeetingSearchResult> = related_meetings.iter().collect();
    chronological_desc.sort_by(|a, b| b.meeting.started_at.cmp(&a.meeting.started_at));

    let mut last_summary: Option<String> = None;
    let mut open_action_items: Vec<String> = Vec::new();
    let mut seen_tasks: HashSet<String> = HashSet::new();

    for hit in chronological_desc {
        let meeting = &hit.meeting;
        let parsed_insights = meeting
            .insights_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<MeetingInsights>(raw).ok());

        if last_summary.is_none() {
            if let Some(ref insights) = parsed_insights {
                let summary = insights.executive_summary.trim();
                if !summary.is_empty() {
                    last_summary = Some(summary.to_string());
                }
            }
            if last_summary.is_none() {
                let notes = meeting.manual_notes.trim();
                if !notes.is_empty() {
                    last_summary = Some(notes.to_string());
                }
            }
        }

        if let Some(insights) = parsed_insights {
            let key = format!("{ACTION_CHECKS_KEY_PREFIX}{}", meeting.id);
            let checks: Vec<bool> = match repo.get_setting(&key)? {
                Some(raw) => serde_json::from_str::<Vec<bool>>(&raw).unwrap_or_default(),
                None => Vec::new(),
            };

            for (idx, item) in insights.action_items.iter().enumerate() {
                let is_checked = checks.get(idx).copied().unwrap_or(false);
                if !is_checked {
                    let task = item.task.trim();
                    if !task.is_empty() && seen_tasks.insert(task.to_ascii_lowercase()) {
                        open_action_items.push(task.to_string());
                    }
                }
            }
        }
    }

    Ok(PreMeetingBrief {
        event: event.clone(),
        related_meetings,
        open_action_items,
        last_summary,
    })
}

fn extract_search_tokens(event: &CalendarEvent) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut seen = HashSet::new();

    push_tokens_from_text(&event.title, &mut tokens, &mut seen);
    for attendee in &event.attendees {
        if tokens.len() >= MAX_SEARCH_TOKENS {
            break;
        }
        if let Some(ref name) = attendee.name {
            push_tokens_from_text(name, &mut tokens, &mut seen);
        }
        if tokens.len() >= MAX_SEARCH_TOKENS {
            break;
        }
        if let Some(ref email) = attendee.email {
            push_tokens_from_text(email, &mut tokens, &mut seen);
        }
    }

    tokens
}

fn push_tokens_from_text(text: &str, tokens: &mut Vec<String>, seen: &mut HashSet<String>) {
    const STOP_WORDS: &[&str] = &[
        "com", "org", "net", "io", "co", "edu", "gov", "the", "and", "for", "with",
    ];

    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        if tokens.len() >= MAX_SEARCH_TOKENS {
            return;
        }
        let trimmed = raw.trim();
        if trimmed.len() < 2 {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if STOP_WORDS.contains(&lower.as_str()) {
            continue;
        }
        if seen.insert(lower) {
            tokens.push(trimmed.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::domain::{MeetingStatus, Speaker};
    use crate::llm::schema::{
        ActionItem, ActionOwner, ActionPriority, MeetingLanguage,
    };

    #[test]
    fn v02_p2_calendar_pre_meeting_brief_matches_past_meetings_via_fts5() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        // Populate past meeting with insights and mixed checked/unchecked action items
        repo.create_meeting("mtg-past-1", Some("Acme Q4 Architecture Review"), 1_700_000_000)
            .unwrap();
        repo.transition_meeting_status("mtg-past-1", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("mtg-past-1", MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status("mtg-past-1", MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status("mtg-past-1", MeetingStatus::ReadyForReview)
            .unwrap();
        repo.update_manual_notes("mtg-past-1", "Met with Alice from Acme Corp on migration timeline.")
            .unwrap();
        repo.append_transcript_segment(
            "mtg-past-1",
            Speaker::Others,
            0,
            4000,
            "Alice confirmed the Acme rollout targets Tuesday.",
        )
        .unwrap();

        let insights = MeetingInsights {
            title: "Acme Q4 Architecture Review".to_string(),
            language: MeetingLanguage::En,
            executive_summary: "Aligned with Acme on Q4 Kubernetes cutover and security checklist."
                .to_string(),
            key_decisions: vec!["Proceed with blue-green cutover".to_string()],
            action_items: vec![
                ActionItem {
                    task: "Send signed MSA draft".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Monday".to_string()),
                    priority: ActionPriority::High,
                },
                ActionItem {
                    task: "Share staging load-test report with Alice".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Wednesday".to_string()),
                    priority: ActionPriority::Medium,
                },
            ],
            follow_up_suggestions: vec![],
            open_questions: vec![],
        };
        repo.set_insights_json("mtg-past-1", &serde_json::to_string(&insights).unwrap())
            .unwrap();
        // First action item is checked off; second remains open
        repo.set_setting("meeting_action_checks:mtg-past-1", "[true, false]")
            .unwrap();

        // Unrelated meeting that should not match
        repo.create_meeting("mtg-unrelated", Some("Friday Espresso Chat"), 1_700_005_000)
            .unwrap();
        repo.update_manual_notes("mtg-unrelated", "Talked about pour-over recipes.")
            .unwrap();

        let upcoming_event = CalendarEvent {
            id: "evt-1".to_string(),
            title: "Acme Weekly Sync: Cutover Check-in!".to_string(),
            start_at: 1_700_100_000,
            end_at: 1_700_101_800,
            attendees: vec![CalendarAttendee {
                name: Some("Alice Carter".to_string()),
                email: Some("alice.carter@acme.com".to_string()),
            }],
            notes: Some("Follow up on staging metrics".to_string()),
            meeting_url: Some("https://zoom.us/j/123456".to_string()),
        };

        let mock_provider = MockCalendarProvider::with_events(vec![upcoming_event.clone()]);
        let mock_resp = mock_provider.upcoming_events(3600, 86400).unwrap();
        assert_eq!(mock_resp.status, "ok");
        assert_eq!(mock_resp.events.len(), 1);

        let brief = build_pre_meeting_brief(&repo, &upcoming_event).unwrap();
        assert_eq!(brief.event.id, "evt-1");
        assert_eq!(brief.related_meetings.len(), 1);
        assert_eq!(brief.related_meetings[0].meeting.id, "mtg-past-1");
        assert_eq!(
            brief.last_summary.as_deref(),
            Some("Aligned with Acme on Q4 Kubernetes cutover and security checklist.")
        );
        assert_eq!(
            brief.open_action_items,
            vec!["Share staging load-test report with Alice".to_string()]
        );

        // Verify MacOsEventKitProvider executes cleanly without crashing or hanging
        let native_resp = MacOsEventKitProvider::new()
            .upcoming_events(3600, 86400)
            .unwrap();
        assert!(matches!(
            native_resp.status.as_str(),
            "ok" | "not_determined" | "denied" | "unavailable"
        ));
    }
}
