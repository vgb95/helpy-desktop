use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::domain::TranscriptSegment;

/// Chat message passed to OpenAI-compatible `/v1/chat/completions` endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.into(),
        }
    }
}

/// Builds the prompt messages for structured meeting insight generation using current local time.
///
/// User-authored `manual_notes` are explicitly marked as HIGHEST PRIORITY over the raw
/// transcript when generating `title`, `executive_summary`, `key_decisions`,
/// `action_items`, `follow_up_suggestions`, `email_drafts`, and `calendar_events`.
pub fn build_insights_messages(
    manual_notes: &str,
    segments: &[TranscriptSegment],
    repair_feedback: Option<&str>,
) -> Vec<ChatMessage> {
    let now = Local::now();
    let now_local_iso = now.format("%Y-%m-%dT%H:%M:%S%:z").to_string();
    let weekday = now.format("%A").to_string();
    build_insights_messages_with_context(
        manual_notes,
        segments,
        &now_local_iso,
        &weekday,
        "auto",
        &[],
        repair_feedback,
    )
}

/// Builds the flagship agentic prompt messages with explicit temporal grounding (`now_local_iso`,
/// `weekday`), UI language tie-breaker, and known contacts hints.
pub fn build_insights_messages_with_context(
    manual_notes: &str,
    segments: &[TranscriptSegment],
    now_local_iso: &str,
    weekday: &str,
    ui_language: &str,
    known_contacts: &[String],
    repair_feedback: Option<&str>,
) -> Vec<ChatMessage> {
    let system_prompt = "\
You are Helpy, an executive AI assistant and structured meeting analyst. Produce ONLY a single valid JSON object conforming to the MeetingInsights schema with no markdown fences and no surrounding prose.

PRIORITY RULE (CRITICAL):
- The user's `manual_notes` have HIGHEST PRIORITY over the raw transcript when generating `title`, `executive_summary`, `key_decisions`, `action_items`, `follow_up_suggestions`, `email_drafts`, and `calendar_events`.
- Whenever `manual_notes` clarify, correct, prioritize, or override details from the raw transcript, `manual_notes` MUST win.
- Use the chronological transcript to enrich context, attribute speakers (`me` vs `other`), and capture decisions, tasks, emails, and scheduled events that do not contradict `manual_notes`.

SYNTHESIS & ANTI-NOISE RULES (CRITICAL):
- NEVER copy-paste raw transcript utterances verbatim into `executive_summary`, `action_items`, or `email_drafts`.
- IGNORE microphone checks, counting (\"123\", \"testing\"), filler chatter, false starts, and meta-comments about recording.
- `executive_summary`: 1-3 crisp, synthesized sentences of actual substance written for an executive reader.
- Detect the speaker's language from the notes and transcript and output all prose in that language (Spanish if Spanish, English if English; use the UI language hint only when ambiguous).
- NEVER include transcript segment counts, speaker tallies like \"5 Me / 0 Others\", raw timestamps, model names, or status codes in user-facing fields.

DATE & TIME GROUNDING:
- Use the provided `Current local date/time` and `Weekday` to resolve all relative Spanish or English date/time expressions (such as \"tomorrow at 12\", \"next Monday\", \"on 10/10 at 12:00\") into concrete local ISO timestamps (`YYYY-MM-DDTHH:MM:00`).
- Match known contact names cleanly when spelling `recipient_name` or `attendees`.

ACTION EXTRACTION RULES:
- `email_drafts`: Whenever the speaker asks to send or write an email to someone, emit a targeted `EmailDraftAction` for that recipient (`recipient_name`, `recipient_email` if explicitly stated or `null`, concise `subject`, optional `context_reason`, and a clean, ready-to-send `body` focused ONLY on that email's topic; NEVER dump unrelated meeting transcript). Leave `email_drafts` as `[]` if no email was requested.
- `calendar_events`: Whenever the speaker mentions scheduling an appointment, call, meeting, or reminder, emit a `CalendarEventAction` with a concise `title`, concrete local ISO `start_iso` and `end_iso` (default to 30 minutes after `start_iso` when no duration or end time is stated), integer `duration_minutes` (default 30), `attendees`, `attendee_emails` (empty `[]` if unknown), optional `location`, and concise `notes`. Leave `calendar_events` as `[]` if no scheduling was requested.

SCHEMA FIELDS:
- Top-level keys: `title` (non-empty string), `language` (\"es\" | \"en\" | \"auto\"), `executive_summary` (non-empty string), `key_decisions` (string[]), `action_items` ({task, owner: \"me\"|\"other\"|\"unassigned\", due_hint: string|null, priority: \"high\"|\"medium\"|\"low\"}[]), `follow_up_suggestions` ({type: \"email_draft\"|\"chat_message\"|\"question_unresolved\"|\"risk_alert\", title, suggested_content}[]), `open_questions` (string[]), `email_drafts` ({recipient_name, recipient_email: string|null, subject, body, context_reason: string|null}[]), `calendar_events` ({title, start_iso, end_iso, duration_minutes: int, attendees: string[], attendee_emails: string[], location: string|null, notes: string|null}[]).";

    let formatted_notes = if manual_notes.trim().is_empty() {
        "(none provided)".to_string()
    } else {
        manual_notes.trim().to_string()
    };

    let mut ordered_segments: Vec<&TranscriptSegment> = segments.iter().collect();
    ordered_segments.sort_by_key(|seg| (seg.start_ms, seg.id));

    let formatted_transcript = if ordered_segments.is_empty() {
        "(no transcript segments)".to_string()
    } else {
        ordered_segments
            .into_iter()
            .map(|seg| {
                format!(
                    "[{}-{}] {}: {}",
                    seg.start_ms,
                    seg.end_ms,
                    seg.speaker.as_str(),
                    seg.text.trim()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    let formatted_contacts = if known_contacts.is_empty() {
        "(none)".to_string()
    } else {
        known_contacts
            .iter()
            .map(|c| c.trim())
            .filter(|c| !c.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    };

    let lang_hint = if ui_language.trim().is_empty() {
        "auto"
    } else {
        ui_language.trim()
    };

    let user_prompt = format!(
        "Analyze the following meeting inputs and return the valid JSON insights object.\n\n\
         ## Grounding Context\n\
         Current local date/time: {now_local_iso} ({weekday})\n\
         UI language hint: {lang_hint}\n\
         Known contacts: {formatted_contacts}\n\n\
         ## User Manual Notes (HIGHEST PRIORITY - AUTHORITATIVE OVER TRANSCRIPT)\n\
         {formatted_notes}\n\n\
         ## Chronological Transcript\n\
         {formatted_transcript}"
    );

    let mut messages = vec![
        ChatMessage::system(system_prompt),
        ChatMessage::user(user_prompt),
    ];

    if let Some(err) = repair_feedback {
        let trimmed_err = err.trim();
        let repair_prompt = format!(
            "REPAIR REQUIRED: Your previous response failed JSON schema validation with error:\n\
             {trimmed_err}\n\n\
             Fix the validation violation immediately and return ONLY a valid JSON object matching the MeetingInsights schema (no empty required strings, valid ISO timestamps for any calendar_events, and no surrounding prose)."
        );
        messages.push(ChatMessage::user(repair_prompt));
    }

    messages
}
