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

/// Builds the prompt messages for structured meeting insight generation.
///
/// User-authored `manual_notes` are explicitly marked as HIGHEST PRIORITY over the raw
/// transcript when generating `title`, `executive_summary`, `key_decisions`,
/// `action_items`, and `follow_up_suggestions`.
pub fn build_insights_messages(
    manual_notes: &str,
    segments: &[TranscriptSegment],
    repair_feedback: Option<&str>,
) -> Vec<ChatMessage> {
    let system_prompt = "\
You are Helpy's structured meeting analyst. Produce ONLY a single valid JSON object conforming strictly to the Section 4 MeetingInsights schema with no extra fields, no markdown commentary, and no surrounding prose.

PRIORITY RULE (CRITICAL):
- The user's `manual_notes` have HIGHEST PRIORITY over the raw transcript when generating `title`, `executive_summary`, `key_decisions`, `action_items`, and `follow_up_suggestions`.
- Whenever `manual_notes` clarify, correct, prioritize, or override details from the raw transcript, `manual_notes` MUST win.
- Use the chronological transcript to enrich context, attribute speakers (`me` vs `other`), capture exact decisions, action items, and open questions that do not contradict `manual_notes`.

STRICT SCHEMA REQUIREMENTS:
- Top-level fields ONLY: `title` (non-empty string), `language` (\"es\" | \"en\" | \"auto\"), `executive_summary` (non-empty string), `key_decisions` (array of strings), `action_items` (array of objects), `follow_up_suggestions` (array of objects), `open_questions` (array of strings).
- Each item in `action_items`: `task` (non-empty string), `owner` (\"me\" | \"other\" | \"unassigned\"), `due_hint` (string or null), `priority` (\"high\" | \"medium\" | \"low\").
- Each item in `follow_up_suggestions`: `type` (\"email_draft\" | \"chat_message\" | \"question_unresolved\" | \"risk_alert\"), `title` (non-empty string), `suggested_content` (non-empty string).
- Unknown or extra fields are strictly forbidden.

USER-FACING CLARITY & PURITY RULES (CRITICAL):
- Match the language spoken in the conversation/notes (Spanish if Spanish, English if English).
- Write for non-technical business users: NEVER include transcript segment counts, speaker tallies like \"5 Me / 0 Others\", timestamps, model names, or status codes in `title`, `executive_summary`, `key_decisions`, or `follow_up_suggestions`.
- Keep `executive_summary` clear, direct, and executive-ready prose.
- When the conversation mentions sending an email, produce a `follow_up_suggestions` item (`email_draft`) whose `suggested_content` is a pure, ready-to-send email (`Subject: ...` / `Asunto: ...` + greeting + clean body + sign-off) with zero raw debug prefixes or metadata.
- When the conversation mentions messaging (WhatsApp/Telegram/Teams/Slack) or tickets (Linear/Jira), generate matching clean, ready-to-send drafts.";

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

    let user_prompt = format!(
        "Analyze the following meeting inputs and return the strict JSON insights object.\n\n\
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
            "REPAIR REQUIRED: Your previous response failed strict JSON schema validation with error:\n\
             {trimmed_err}\n\n\
             Fix the schema violation immediately and return ONLY a valid JSON object matching the exact Section 4 MeetingInsights schema (no unknown fields, no empty required strings, no extra prose)."
        );
        messages.push(ChatMessage::user(repair_prompt));
    }

    messages
}
