use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{HelpyError, HelpyResult};

fn default_event_duration_minutes() -> u32 {
    30
}

/// Detected or requested primary language of the meeting insights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MeetingLanguage {
    Es,
    En,
    #[default]
    Auto,
}

/// Owner of a concrete action item extracted from a meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOwner {
    Me,
    Other,
    Unassigned,
}

/// Urgency level of an action item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionPriority {
    High,
    Medium,
    Low,
}

/// Category of follow-up suggestion produced by the LLM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionType {
    EmailDraft,
    ChatMessage,
    QuestionUnresolved,
    RiskAlert,
}

/// Single actionable task item from Section 4 JSON schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionItem {
    pub task: String,
    pub owner: ActionOwner,
    #[serde(default)]
    pub due_hint: Option<String>,
    pub priority: ActionPriority,
}

/// Actionable follow-up suggestion from Section 4 JSON schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpSuggestion {
    #[serde(rename = "type")]
    pub kind: SuggestionType,
    pub title: String,
    pub suggested_content: String,
}

/// Structured email draft action extracted from spoken or written requests.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct EmailDraftAction {
    pub recipient_name: String,
    #[serde(default)]
    pub recipient_email: Option<String>,
    pub subject: String,
    pub body: String,
    #[serde(default)]
    pub context_reason: Option<String>,
}

/// Structured calendar event action extracted from scheduling requests.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarEventAction {
    pub title: String,
    pub start_iso: String,
    pub end_iso: String,
    #[serde(default = "default_event_duration_minutes")]
    pub duration_minutes: u32,
    #[serde(default)]
    pub attendees: Vec<String>,
    #[serde(default)]
    pub attendee_emails: Vec<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Default for CalendarEventAction {
    fn default() -> Self {
        Self {
            title: String::new(),
            start_iso: String::new(),
            end_iso: String::new(),
            duration_minutes: default_event_duration_minutes(),
            attendees: Vec::new(),
            attendee_emails: Vec::new(),
            location: None,
            notes: None,
        }
    }
}

/// Quick chat message draft extracted for WhatsApp, Slack, or Microsoft Teams.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct MessageDraftAction {
    pub channel: String,
    pub recipient: String,
    pub message: String,
    #[serde(default)]
    pub context_reason: Option<String>,
}

/// Structured commercial proposal or budget brief extracted from sales/client discussions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ProposalDraftAction {
    pub client_name: String,
    pub title: String,
    pub scope_summary: String,
    #[serde(default)]
    pub deliverables: Vec<String>,
    #[serde(default)]
    pub pricing_notes: Option<String>,
    #[serde(default)]
    pub next_step: Option<String>,
    pub markdown_body: String,
}

/// Follow-up reminder or tracker task extracted for Apple Reminders, Linear, Jira, or Notion.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReminderTaskAction {
    pub title: String,
    #[serde(default)]
    pub due_iso: Option<String>,
    pub priority: ActionPriority,
    pub target: String,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Default for ReminderTaskAction {
    fn default() -> Self {
        Self {
            title: String::new(),
            due_iso: None,
            priority: ActionPriority::Medium,
            target: "apple_reminders".to_string(),
            notes: None,
        }
    }
}

/// Section 4 structured meeting insights returned by the LLM engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MeetingInsights {
    pub title: String,
    pub language: MeetingLanguage,
    pub executive_summary: String,
    pub key_decisions: Vec<String>,
    pub action_items: Vec<ActionItem>,
    pub follow_up_suggestions: Vec<FollowUpSuggestion>,
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub email_drafts: Vec<EmailDraftAction>,
    #[serde(default)]
    pub calendar_events: Vec<CalendarEventAction>,
    #[serde(default)]
    pub message_drafts: Vec<MessageDraftAction>,
    #[serde(default)]
    pub proposal_drafts: Vec<ProposalDraftAction>,
    #[serde(default)]
    pub reminder_tasks: Vec<ReminderTaskAction>,
    #[serde(default)]
    pub generation_source: Option<String>,
}

/// Strips optional markdown code fences, extracts the outermost JSON object, parses
/// `MeetingInsights`, and validates required semantic fields.
pub fn parse_and_validate_insights(raw: &str) -> HelpyResult<MeetingInsights> {
    let cleaned = extract_json_payload(raw);
    if cleaned.is_empty() {
        return Err(HelpyError::Validation(
            "LLM response is empty; expected Section 4 insights JSON".to_string(),
        ));
    }

    let insights: MeetingInsights = serde_json::from_str(cleaned).map_err(|err| {
        HelpyError::Validation(format!("failed to parse insights JSON against schema: {err}"))
    })?;

    validate_insights(&insights)?;
    Ok(insights)
}

/// Validates semantic invariants on a parsed `MeetingInsights` object.
pub fn validate_insights(insights: &MeetingInsights) -> HelpyResult<()> {
    if insights.title.trim().is_empty() {
        return Err(HelpyError::Validation(
            "insights field 'title' must be non-empty".to_string(),
        ));
    }
    if insights.executive_summary.trim().is_empty() {
        return Err(HelpyError::Validation(
            "insights field 'executive_summary' must be non-empty".to_string(),
        ));
    }

    for (idx, item) in insights.action_items.iter().enumerate() {
        if item.task.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "action_items[{idx}].task must be non-empty"
            )));
        }
    }

    for (idx, suggestion) in insights.follow_up_suggestions.iter().enumerate() {
        if suggestion.title.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "follow_up_suggestions[{idx}].title must be non-empty"
            )));
        }
        if suggestion.suggested_content.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "follow_up_suggestions[{idx}].suggested_content must be non-empty"
            )));
        }
    }

    for (idx, draft) in insights.email_drafts.iter().enumerate() {
        let has_recipient = !draft.recipient_name.trim().is_empty()
            || draft
                .recipient_email
                .as_deref()
                .map(str::trim)
                .is_some_and(|e| !e.is_empty());
        if !has_recipient {
            return Err(HelpyError::Validation(format!(
                "email_drafts[{idx}] must include recipient_name or recipient_email"
            )));
        }
        if draft.subject.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "email_drafts[{idx}].subject must be non-empty"
            )));
        }
        if draft.body.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "email_drafts[{idx}].body must be non-empty"
            )));
        }
    }

    for (idx, event) in insights.calendar_events.iter().enumerate() {
        if event.title.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "calendar_events[{idx}].title must be non-empty"
            )));
        }
        if event.start_iso.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "calendar_events[{idx}].start_iso must be non-empty"
            )));
        }
        if event.end_iso.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "calendar_events[{idx}].end_iso must be non-empty"
            )));
        }
    }

    for (idx, msg) in insights.message_drafts.iter().enumerate() {
        if msg.recipient.trim().is_empty() || msg.message.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "message_drafts[{idx}] must include non-empty recipient and message"
            )));
        }
    }

    for (idx, prop) in insights.proposal_drafts.iter().enumerate() {
        if prop.client_name.trim().is_empty()
            || prop.title.trim().is_empty()
            || prop.markdown_body.trim().is_empty()
        {
            return Err(HelpyError::Validation(format!(
                "proposal_drafts[{idx}] must include client_name, title, and markdown_body"
            )));
        }
    }

    for (idx, rem) in insights.reminder_tasks.iter().enumerate() {
        if rem.title.trim().is_empty() || rem.target.trim().is_empty() {
            return Err(HelpyError::Validation(format!(
                "reminder_tasks[{idx}] must include title and target"
            )));
        }
    }

    Ok(())
}

/// Returns the JSON Schema object used for OpenAI-compatible structured outputs.
pub fn insights_json_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": [
            "title",
            "language",
            "executive_summary",
            "key_decisions",
            "action_items",
            "follow_up_suggestions",
            "open_questions",
            "email_drafts",
            "calendar_events",
            "message_drafts",
            "proposal_drafts",
            "reminder_tasks"
        ],
        "properties": {
            "title": {
                "type": "string",
                "minLength": 1
            },
            "language": {
                "type": "string",
                "enum": ["es", "en", "auto"]
            },
            "executive_summary": {
                "type": "string",
                "minLength": 1
            },
            "key_decisions": {
                "type": "array",
                "items": {
                    "type": "string"
                }
            },
            "action_items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["task", "owner", "due_hint", "priority"],
                    "properties": {
                        "task": {
                            "type": "string",
                            "minLength": 1
                        },
                        "owner": {
                            "type": "string",
                            "enum": ["me", "other", "unassigned"]
                        },
                        "due_hint": {
                            "type": ["string", "null"]
                        },
                        "priority": {
                            "type": "string",
                            "enum": ["high", "medium", "low"]
                        }
                    }
                }
            },
            "follow_up_suggestions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["type", "title", "suggested_content"],
                    "properties": {
                        "type": {
                            "type": "string",
                            "enum": [
                                "email_draft",
                                "chat_message",
                                "question_unresolved",
                                "risk_alert"
                            ]
                        },
                        "title": {
                            "type": "string",
                            "minLength": 1
                        },
                        "suggested_content": {
                            "type": "string",
                            "minLength": 1
                        }
                    }
                }
            },
            "open_questions": {
                "type": "array",
                "items": {
                    "type": "string"
                }
            },
            "email_drafts": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "recipient_name",
                        "recipient_email",
                        "subject",
                        "body",
                        "context_reason"
                    ],
                    "properties": {
                        "recipient_name": {
                            "type": "string",
                            "minLength": 1
                        },
                        "recipient_email": {
                            "type": ["string", "null"]
                        },
                        "subject": {
                            "type": "string",
                            "minLength": 1
                        },
                        "body": {
                            "type": "string",
                            "minLength": 1
                        },
                        "context_reason": {
                            "type": ["string", "null"]
                        }
                    }
                }
            },
            "calendar_events": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "title",
                        "start_iso",
                        "end_iso",
                        "duration_minutes",
                        "attendees",
                        "attendee_emails",
                        "location",
                        "notes"
                    ],
                    "properties": {
                        "title": {
                            "type": "string",
                            "minLength": 1
                        },
                        "start_iso": {
                            "type": "string",
                            "minLength": 1
                        },
                        "end_iso": {
                            "type": "string",
                            "minLength": 1
                        },
                        "duration_minutes": {
                            "type": "integer",
                            "minimum": 1
                        },
                        "attendees": {
                            "type": "array",
                            "items": {
                                "type": "string"
                            }
                        },
                        "attendee_emails": {
                            "type": "array",
                            "items": {
                                "type": "string"
                            }
                        },
                        "location": {
                            "type": ["string", "null"]
                        },
                        "notes": {
                            "type": ["string", "null"]
                        }
                    }
                }
            },
            "message_drafts": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["channel", "recipient", "message", "context_reason"],
                    "properties": {
                        "channel": {
                            "type": "string",
                            "enum": ["whatsapp", "slack", "teams"]
                        },
                        "recipient": {
                            "type": "string",
                            "minLength": 1
                        },
                        "message": {
                            "type": "string",
                            "minLength": 1
                        },
                        "context_reason": {
                            "type": ["string", "null"]
                        }
                    }
                }
            },
            "proposal_drafts": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "client_name",
                        "title",
                        "scope_summary",
                        "deliverables",
                        "pricing_notes",
                        "next_step",
                        "markdown_body"
                    ],
                    "properties": {
                        "client_name": {
                            "type": "string",
                            "minLength": 1
                        },
                        "title": {
                            "type": "string",
                            "minLength": 1
                        },
                        "scope_summary": {
                            "type": "string",
                            "minLength": 1
                        },
                        "deliverables": {
                            "type": "array",
                            "items": { "type": "string" }
                        },
                        "pricing_notes": {
                            "type": ["string", "null"]
                        },
                        "next_step": {
                            "type": ["string", "null"]
                        },
                        "markdown_body": {
                            "type": "string",
                            "minLength": 1
                        }
                    }
                }
            },
            "reminder_tasks": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["title", "due_iso", "priority", "target", "notes"],
                    "properties": {
                        "title": {
                            "type": "string",
                            "minLength": 1
                        },
                        "due_iso": {
                            "type": ["string", "null"]
                        },
                        "priority": {
                            "type": "string",
                            "enum": ["high", "medium", "low"]
                        },
                        "target": {
                            "type": "string",
                            "enum": ["apple_reminders", "linear", "jira", "notion"]
                        },
                        "notes": {
                            "type": ["string", "null"]
                        }
                    }
                }
            }
        }
    })
}

/// Strips markdown fences and extracts the outermost balanced `{ ... }` JSON object
/// even if the model wraps it with natural language prose.
pub fn extract_json_payload(raw: &str) -> &str {
    let fenced_stripped = strip_markdown_json_fences(raw);
    if fenced_stripped.is_empty() {
        return "";
    }
    if let Some(obj) = find_outermost_json_object(fenced_stripped) {
        return obj;
    }
    fenced_stripped
}

fn strip_markdown_json_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        // Strip optional language tag (e.g., ```json or ```JSON) up to the first newline.
        let body = if let Some(newline_idx) = after_open.find('\n') {
            let tag = after_open[..newline_idx].trim();
            if tag.is_empty() || tag.eq_ignore_ascii_case("json") {
                &after_open[newline_idx + 1..]
            } else {
                after_open
            }
        } else {
            after_open
        };

        if let Some(before_close) = body.trim_end().strip_suffix("```") {
            return before_close.trim();
        }
        return body.trim();
    }
    trimmed
}

fn find_outermost_json_object(input: &str) -> Option<&str> {
    let mut in_string = false;
    let mut escape_next = false;
    let mut depth = 0usize;
    let mut start_idx: Option<usize> = None;

    for (idx, ch) in input.char_indices() {
        if in_string {
            if escape_next {
                escape_next = false;
            } else if ch == '\\' {
                escape_next = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }

        match ch {
            '"' => {
                if start_idx.is_some() {
                    in_string = true;
                }
            }
            '{' => {
                if depth == 0 {
                    start_idx = Some(idx);
                }
                depth += 1;
            }
            '}' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(start) = start_idx {
                            return Some(&input[start..idx + ch.len_utf8()]);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    None
}
