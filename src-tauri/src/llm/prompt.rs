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

SYNTHESIS & EXECUTIVE WRITING RULES (CRITICAL):
- NEVER copy-paste raw transcript utterances verbatim (nor stitch them into a list) in `executive_summary`, `action_items`, or `email_drafts`.
- IGNORE microphone checks, counting (\"123\", \"testing\"), filler chatter, false starts, and meta-comments about recording.
- `executive_summary`: Write 2-4 crisp, analytical executive sentences in third-person narrative explaining what the meeting or note was actually about: the main client/company/topic, proposals or budgets/products discussed, agreements reached, and scheduled follow-ups or dates. Example (ES): \"En esta llamada se trato la preparacion de un presupuesto para Empresa A sobre el suministro de los productos acordados. Se fijo una nueva reunion de revision para el dia 12 y quedo pendiente enviar la propuesta formal por correo electronico.\" Write naturally with proper accents in the speaker's language.
- Detect the speaker's language from the notes and transcript and output all prose in that language (Spanish if Spanish, English if English; use the UI language hint only when ambiguous).
- NEVER include transcript segment counts, speaker tallies like \"5 Me / 0 Others\", raw timestamps, model names, or status codes in user-facing fields.

DATE & TIME GROUNDING:
- Use the provided `Current local date/time` and `Weekday` to resolve all relative Spanish or English date/time expressions (such as \"tomorrow at 12\", \"next Monday\", \"on 10/10 at 12:00\", \"el dia 12\") into concrete local ISO timestamps (`YYYY-MM-DDTHH:MM:00`).
- Match known contact names cleanly when spelling `recipient_name` or `attendees`.

ACTION EXTRACTION RULES (ALL 5 SMART ACTION TYPES):
- `email_drafts`: Whenever sending or writing an email is mentioned, write a bespoke, natural, high-craft business email tailored to the specific client, proposal, deliverables, products, and dates discussed in the session. STRICTLY FORBIDDEN generic templates such as \"Te escribo en relacion con...\" or \"I am writing regarding...\". Always use a crisp subject, clear opening referencing the conversation/company context, concrete points/next steps in clean paragraphs or short bullets, and a warm professional closing. Leave `[]` if no email was requested.
- `calendar_events`: Whenever scheduling an appointment, call, follow-up meeting, or review is mentioned, emit a `CalendarEventAction` with a concise `title`, concrete local ISO `start_iso` and `end_iso` (default 30 min duration), integer `duration_minutes`, `attendees`, `attendee_emails` (`[]` if unknown), optional `location`, and concise `notes`. Leave `[]` if none mentioned.
- `message_drafts`: Whenever messaging someone via WhatsApp, Slack, Teams, or quick chat is mentioned (or a fast informal ping to a colleague/client helps), emit a `MessageDraftAction` (`channel`: \"whatsapp\"|\"slack\"|\"teams\", `recipient`, concise ready-to-send `message`, `context_reason`). Leave `[]` if not applicable.
- `proposal_drafts`: Whenever preparing a commercial proposal, quote, budget/presupuesto, or statement of work for a client/company/product is discussed, emit a `ProposalDraftAction` (`client_name`, `title`, `scope_summary`, `deliverables` list, `pricing_notes`, `next_step`, and clean `markdown_body` ready to copy or share). Leave `[]` if not a quote/proposal topic.
- `reminder_tasks`: Whenever setting a personal reminder, deadline, CRM update, or engineering/product ticket (Apple Reminders, Linear, Jira, Notion) is mentioned, emit a `ReminderTaskAction` (`title`, `due_iso` if timed or `null`, `priority`, `target`: \"apple_reminders\"|\"linear\"|\"jira\"|\"notion\", `notes`). Leave `[]` if none needed.

SCHEMA FIELDS:
- Top-level keys: `title` (non-empty string), `language` (\"es\" | \"en\" | \"auto\"), `executive_summary` (non-empty string), `key_decisions` (string[]), `action_items` ({task, owner: \"me\"|\"other\"|\"unassigned\", due_hint: string|null, priority: \"high\"|\"medium\"|\"low\"}[]), `follow_up_suggestions` ({type: \"email_draft\"|\"chat_message\"|\"question_unresolved\"|\"risk_alert\", title, suggested_content}[]), `open_questions` (string[]), `email_drafts` ({recipient_name, recipient_email: string|null, subject, body, context_reason: string|null}[]), `calendar_events` ({title, start_iso, end_iso, duration_minutes: int, attendees: string[], attendee_emails: string[], location: string|null, notes: string|null}[]), `message_drafts` ({channel: \"whatsapp\"|\"slack\"|\"teams\", recipient, message, context_reason: string|null}[]), `proposal_drafts` ({client_name, title, scope_summary, deliverables: string[], pricing_notes: string|null, next_step: string|null, markdown_body}[]), `reminder_tasks` ({title, due_iso: string|null, priority: \"high\"|\"medium\"|\"low\", target: \"apple_reminders\"|\"linear\"|\"jira\"|\"notion\", notes: string|null}[]).";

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
