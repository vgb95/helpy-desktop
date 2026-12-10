use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use chrono::{DateTime, Duration, Local, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::repository::MeetingRepository;
use crate::domain::MeetingSearchResult;
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::{CalendarEventAction, MeetingInsights};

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

    /// Returns EventKit authorization state: 0 = not_determined, 1 = granted, 2 = denied/restricted.
    pub fn auth_status(&self) -> i32 {
        #[cfg(target_os = "macos")]
        {
            unsafe { macos_ffi::helpy_eventkit_auth_status() }
        }
        #[cfg(not(target_os = "macos"))]
        {
            2
        }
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
    use std::os::raw::{c_char, c_int};

    extern "C" {
        pub fn helpy_eventkit_upcoming_json(
            lookback_secs: i64,
            lookahead_secs: i64,
        ) -> *mut c_char;
        pub fn helpy_eventkit_auth_status() -> c_int;
        pub fn helpy_eventkit_request_access() -> bool;
        pub fn helpy_eventkit_free_string(ptr: *mut c_char);
        pub fn helpy_eventkit_create_event(
            title: *const c_char,
            start_epoch: f64,
            end_epoch: f64,
            location: *const c_char,
            notes: *const c_char,
            out_buf: *mut c_char,
            out_buf_len: c_int,
        ) -> c_int;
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

/// Parses an event ISO-8601 timestamp (RFC 3339 or naive local `YYYY-MM-DDTHH:MM(:SS)`) to UTC.
pub fn parse_event_datetime_utc(raw: &str) -> HelpyResult<DateTime<Utc>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(HelpyError::Validation(
            "calendar event timestamp cannot be empty".to_string(),
        ));
    }

    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(dt.with_timezone(&Utc));
    }

    const NAIVE_FORMATS: &[&str] = &[
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ];
    for fmt in NAIVE_FORMATS {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            let local_dt = Local
                .from_local_datetime(&naive)
                .earliest()
                .or_else(|| Local.from_local_datetime(&naive).latest())
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|| Utc.from_utc_datetime(&naive));
            return Ok(local_dt);
        }
    }

    Err(HelpyError::Validation(format!(
        "unrecognized calendar ISO timestamp: '{trimmed}'"
    )))
}

fn resolve_event_bounds_utc(
    event: &CalendarEventAction,
) -> HelpyResult<(DateTime<Utc>, DateTime<Utc>)> {
    let start_utc = parse_event_datetime_utc(&event.start_iso)?;
    let fallback_mins = i64::from(event.duration_minutes.max(1));
    let end_utc = if event.end_iso.trim().is_empty() {
        start_utc + Duration::minutes(fallback_mins)
    } else {
        let parsed = parse_event_datetime_utc(&event.end_iso)?;
        if parsed <= start_utc {
            start_utc + Duration::minutes(fallback_mins)
        } else {
            parsed
        }
    };
    Ok((start_utc, end_utc))
}

/// Generates a valid RFC 5545 `.ics` calendar payload (`VCALENDAR`/`VEVENT` with 15m `VALARM`).
pub fn build_ics_content(event: &CalendarEventAction) -> HelpyResult<String> {
    let title = event.title.trim();
    if title.is_empty() {
        return Err(HelpyError::Validation(
            "calendar event title cannot be empty".to_string(),
        ));
    }

    let (start_utc, end_utc) = resolve_event_bounds_utc(event)?;
    let dtstamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let dtstart = start_utc.format("%Y%m%dT%H%M%SZ").to_string();
    let dtend = end_utc.format("%Y%m%dT%H%M%SZ").to_string();
    let uid = format!("{}@helpy.local", Uuid::new_v4());

    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//Helpy//Desktop//EN".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        "BEGIN:VEVENT".to_string(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{dtstamp}"),
        format!("DTSTART:{dtstart}"),
        format!("DTEND:{dtend}"),
        format!("SUMMARY:{}", escape_ics_text(title)),
    ];

    if let Some(ref location) = event.location {
        let loc_trimmed = location.trim();
        if !loc_trimmed.is_empty() {
            lines.push(format!("LOCATION:{}", escape_ics_text(loc_trimmed)));
        }
    }

    if let Some(ref notes) = event.notes {
        let notes_trimmed = notes.trim();
        if !notes_trimmed.is_empty() {
            lines.push(format!("DESCRIPTION:{}", escape_ics_text(notes_trimmed)));
        }
    }

    let mut seen_emails = HashSet::new();
    for (idx, email) in event.attendee_emails.iter().enumerate() {
        let email_trimmed = email.trim();
        if email_trimmed.is_empty() || !email_trimmed.contains('@') {
            continue;
        }
        if !seen_emails.insert(email_trimmed.to_ascii_lowercase()) {
            continue;
        }
        let cn = event
            .attendees
            .get(idx)
            .map(|n| n.trim())
            .filter(|n| !n.is_empty())
            .unwrap_or(email_trimmed);
        lines.push(format!(
            "ATTENDEE;CN={};RSVP=TRUE:mailto:{}",
            escape_ics_param(cn),
            email_trimmed
        ));
    }

    lines.extend([
        "BEGIN:VALARM".to_string(),
        "ACTION:DISPLAY".to_string(),
        "DESCRIPTION:Reminder".to_string(),
        "TRIGGER:-PT15M".to_string(),
        "END:VALARM".to_string(),
        "END:VEVENT".to_string(),
        "END:VCALENDAR".to_string(),
    ]);

    Ok(format!("{}\r\n", lines.join("\r\n")))
}

/// Writes an RFC 5545 `.ics` file for `event` inside `export_dir` and returns its path.
pub fn write_ics_file(export_dir: &Path, event: &CalendarEventAction) -> HelpyResult<PathBuf> {
    let content = build_ics_content(event)?;
    std::fs::create_dir_all(export_dir)?;

    let slug = sanitize_filename_slug(&event.title);
    let short_id = &Uuid::new_v4().simple().to_string()[..8];
    let filename = format!("helpy-{slug}-{short_id}.ics");
    let path = export_dir.join(filename);
    std::fs::write(&path, content.as_bytes())?;
    Ok(path)
}

/// Builds a Google Calendar web composer URL for `event`.
pub fn build_google_calendar_url(event: &CalendarEventAction) -> String {
    let mut params = vec![
        ("action", "TEMPLATE".to_string()),
        ("text", event.title.trim().to_string()),
    ];

    if let Ok((start_utc, end_utc)) = resolve_event_bounds_utc(event) {
        let dates = format!(
            "{}/{}",
            start_utc.format("%Y%m%dT%H%M%SZ"),
            end_utc.format("%Y%m%dT%H%M%SZ")
        );
        params.push(("dates", dates));
    }

    if let Some(ref notes) = event.notes {
        let trimmed = notes.trim();
        if !trimmed.is_empty() {
            params.push(("details", trimmed.to_string()));
        }
    }

    if let Some(ref location) = event.location {
        let trimmed = location.trim();
        if !trimmed.is_empty() {
            params.push(("location", trimmed.to_string()));
        }
    }

    let valid_emails: Vec<&str> = event
        .attendee_emails
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|e| !e.is_empty() && e.contains('@'))
        .collect();
    if !valid_emails.is_empty() {
        params.push(("add", valid_emails.join(",")));
    }

    let query = params
        .into_iter()
        .map(|(k, v)| format!("{k}={}", urlencoding::encode(&v)))
        .collect::<Vec<_>>()
        .join("&");

    format!("https://calendar.google.com/calendar/render?{query}")
}

/// Builds an Outlook Web calendar composer URL for `event`.
pub fn build_outlook_calendar_url(event: &CalendarEventAction) -> String {
    let mut params = vec![
        ("path", "/calendar/action/compose".to_string()),
        ("rru", "addevent".to_string()),
        ("subject", event.title.trim().to_string()),
    ];

    if let Ok((start_utc, end_utc)) = resolve_event_bounds_utc(event) {
        params.push(("startdt", start_utc.format("%Y-%m-%dT%H:%M:%SZ").to_string()));
        params.push(("enddt", end_utc.format("%Y-%m-%dT%H:%M:%SZ").to_string()));
    }

    if let Some(ref notes) = event.notes {
        let trimmed = notes.trim();
        if !trimmed.is_empty() {
            params.push(("body", trimmed.to_string()));
        }
    }

    if let Some(ref location) = event.location {
        let trimmed = location.trim();
        if !trimmed.is_empty() {
            params.push(("location", trimmed.to_string()));
        }
    }

    let valid_emails: Vec<&str> = event
        .attendee_emails
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|e| !e.is_empty() && e.contains('@'))
        .collect();
    if !valid_emails.is_empty() {
        params.push(("to", valid_emails.join(",")));
    }

    let query = params
        .into_iter()
        .map(|(k, v)| format!("{k}={}", urlencoding::encode(&v)))
        .collect::<Vec<_>>()
        .join("&");

    format!("https://outlook.live.com/calendar/0/deeplink/compose?{query}")
}

const EVENTKIT_CONTACT_CACHE_TTL_SECS: u64 = 300;

/// Searches upcoming macOS EventKit calendar attendees matching `query`, returning
/// `(display_name, email, event_title)` tuples. Never fails or blocks on missing permissions.
/// Results from EventKit are cached for 5 minutes so email-card mounts do not re-scan EventKit.
pub fn search_attendee_contacts(query: &str) -> Vec<(String, String, String)> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    static CACHE: OnceLock<Mutex<Option<(Instant, Vec<CalendarEvent>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));

    if let Ok(guard) = cache.lock() {
        if let Some((fetched_at, ref cached_events)) = *guard {
            if fetched_at.elapsed().as_secs() < EVENTKIT_CONTACT_CACHE_TTL_SECS {
                return search_attendee_contacts_from_events(trimmed, cached_events);
            }
        }
    }

    let resp = match MacOsEventKitProvider::new().upcoming_events(30 * 86_400, 30 * 86_400) {
        Ok(r) if r.status == "ok" => r,
        _ => return Vec::new(),
    };

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), resp.events.clone()));
    }

    search_attendee_contacts_from_events(trimmed, &resp.events)
}

/// Pure helper extracting matching `(display_name, email, event_title)` tuples from events.
pub fn search_attendee_contacts_from_events(
    query: &str,
    events: &[CalendarEvent],
) -> Vec<(String, String, String)> {
    let q_lower = query.trim().to_ascii_lowercase();
    if q_lower.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut seen_emails = HashSet::new();

    for event in events {
        for attendee in &event.attendees {
            let Some(ref raw_email) = attendee.email else {
                continue;
            };
            let email = raw_email.trim();
            if email.is_empty() || !email.contains('@') {
                continue;
            }
            let name = attendee
                .name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(email);
            let name_lower = name.to_ascii_lowercase();
            let email_lower = email.to_ascii_lowercase();

            if (name_lower.contains(&q_lower) || email_lower.contains(&q_lower))
                && seen_emails.insert(email_lower)
            {
                out.push((name.to_string(), email.to_string(), event.title.clone()));
            }
        }
    }

    out
}

/// Creates a native event in Apple Calendar via EventKit FFI and returns the created event identifier.
pub fn create_apple_calendar_event(event: &CalendarEventAction) -> HelpyResult<String> {
    let title = event.title.trim();
    if title.is_empty() {
        return Err(HelpyError::Validation(
            "calendar event title cannot be empty".to_string(),
        ));
    }

    let (start_utc, end_utc) = resolve_event_bounds_utc(event)?;

    #[cfg(target_os = "macos")]
    {
        use std::ffi::CStr;
        use std::os::raw::{c_char, c_int};

        let title_c = to_cstring_sanitized(title);
        let location_c = event
            .location
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(to_cstring_sanitized);
        let notes_c = event
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(to_cstring_sanitized);

        let mut out_buf = vec![0u8; 512];
        let rc = unsafe {
            macos_ffi::helpy_eventkit_create_event(
                title_c.as_ptr(),
                start_utc.timestamp() as f64,
                end_utc.timestamp() as f64,
                location_c
                    .as_ref()
                    .map_or(std::ptr::null(), |c| c.as_ptr()),
                notes_c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                out_buf.as_mut_ptr() as *mut c_char,
                out_buf.len() as c_int,
            )
        };

        let msg = unsafe { CStr::from_ptr(out_buf.as_ptr() as *const c_char) }
            .to_string_lossy()
            .trim()
            .to_string();

        if rc == 0 {
            Ok(if msg.is_empty() {
                "created".to_string()
            } else {
                msg
            })
        } else if rc == -1 {
            Err(HelpyError::Validation(if msg.is_empty() {
                "invalid Apple Calendar event parameters".to_string()
            } else {
                msg
            }))
        } else {
            Err(HelpyError::Inference(if msg.is_empty() {
                format!("Apple Calendar EventKit error code {rc}")
            } else {
                msg
            }))
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (start_utc, end_utc);
        Err(HelpyError::Inference(
            "Apple Calendar EventKit is only supported on macOS".to_string(),
        ))
    }
}

#[cfg(target_os = "macos")]
fn to_cstring_sanitized(raw: &str) -> std::ffi::CString {
    let clean: String = raw.chars().filter(|&c| c != '\0').collect();
    std::ffi::CString::new(clean).unwrap_or_else(|_| std::ffi::CString::new("").unwrap())
}

fn escape_ics_text(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
        .replace('\r', "\\n")
        .replace(';', "\\;")
        .replace(',', "\\,")
}

fn escape_ics_param(input: &str) -> String {
    input
        .replace('"', "'")
        .replace(';', " ")
        .replace(':', " ")
        .replace('\r', " ")
        .replace('\n', " ")
}

fn sanitize_filename_slug(title: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "event".to_string()
    } else {
        trimmed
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
    use crate::llm::schema::{ActionItem, ActionOwner, ActionPriority, MeetingLanguage};
    use tempfile::tempdir;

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
            ..Default::default()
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

    #[test]
    fn universal_calendar_engine_builds_valid_ics_files_and_provider_urls() {
        let event = CalendarEventAction {
            title: "Q4 Sync, Budget; Review".to_string(),
            start_iso: "2026-10-10T12:00:00Z".to_string(),
            end_iso: "2026-10-10T12:30:00Z".to_string(),
            duration_minutes: 30,
            attendees: vec!["Noelia Garcia".to_string()],
            attendee_emails: vec!["noelia@acme.com".to_string()],
            location: Some("Room 4, Madrid".to_string()),
            notes: Some("Agenda:\n1. Review milestones; confirm dates.".to_string()),
        };

        let ics = build_ics_content(&event).unwrap();
        assert!(ics.contains("BEGIN:VCALENDAR\r\n"));
        assert!(ics.contains("BEGIN:VEVENT\r\n"));
        assert!(ics.contains("DTSTART:20261010T120000Z\r\n"));
        assert!(ics.contains("DTEND:20261010T123000Z\r\n"));
        assert!(ics.contains("SUMMARY:Q4 Sync\\, Budget\\; Review\r\n"));
        assert!(ics.contains("LOCATION:Room 4\\, Madrid\r\n"));
        assert!(ics.contains("DESCRIPTION:Agenda:\\n1. Review milestones\\; confirm dates.\r\n"));
        assert!(ics.contains("ATTENDEE;CN=Noelia Garcia;RSVP=TRUE:mailto:noelia@acme.com\r\n"));
        assert!(ics.contains("BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Reminder\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\n"));
        assert!(ics.ends_with("END:VCALENDAR\r\n"));

        let dir = tempdir().unwrap();
        let ics_path = write_ics_file(dir.path(), &event).unwrap();
        assert!(ics_path.exists());
        assert_eq!(ics_path.extension().and_then(|e| e.to_str()), Some("ics"));
        let disk_content = std::fs::read_to_string(&ics_path).unwrap();
        assert!(disk_content.contains("SUMMARY:Q4 Sync\\, Budget\\; Review"));

        let gcal_url = build_google_calendar_url(&event);
        assert!(gcal_url.starts_with("https://calendar.google.com/calendar/render?action=TEMPLATE"));
        assert!(gcal_url.contains("dates=20261010T120000Z%2F20261010T123000Z"));
        assert!(gcal_url.contains("add=noelia%40acme.com"));

        let outlook_url = build_outlook_calendar_url(&event);
        assert!(outlook_url.starts_with("https://outlook.live.com/calendar/0/deeplink/compose?"));
        assert!(outlook_url.contains("startdt=2026-10-10T12%3A00%3A00Z"));
        assert!(outlook_url.contains("enddt=2026-10-10T12%3A30%3A00Z"));
        assert!(outlook_url.contains("to=noelia%40acme.com"));

        // Local naive ISO timestamp without timezone parses cleanly too
        let local_evt = CalendarEventAction {
            title: "Call with Noelia".to_string(),
            start_iso: "2026-10-10T12:00".to_string(),
            end_iso: "".to_string(),
            duration_minutes: 45,
            ..Default::default()
        };
        let local_ics = build_ics_content(&local_evt).unwrap();
        assert!(local_ics.contains("DTSTART:"));
        assert!(local_ics.contains("DTEND:"));

        // Attendee extraction helper
        let matches = search_attendee_contacts_from_events(
            "alice",
            &[CalendarEvent {
                id: "e1".to_string(),
                title: "Acme Sync".to_string(),
                start_at: 100,
                end_at: 200,
                attendees: vec![CalendarAttendee {
                    name: Some("Alice Carter".to_string()),
                    email: Some("alice@acme.com".to_string()),
                }],
                notes: None,
                meeting_url: None,
            }],
        );
        assert_eq!(
            matches,
            vec![(
                "Alice Carter".to_string(),
                "alice@acme.com".to_string(),
                "Acme Sync".to_string()
            )]
        );
    }
}
