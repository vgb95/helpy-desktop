use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{HelpyError, HelpyResult};

/// Detected or requested primary language of the meeting insights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeetingLanguage {
    Es,
    En,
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
#[serde(deny_unknown_fields)]
pub struct ActionItem {
    pub task: String,
    pub owner: ActionOwner,
    #[serde(default)]
    pub due_hint: Option<String>,
    pub priority: ActionPriority,
}

/// Actionable follow-up suggestion from Section 4 JSON schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowUpSuggestion {
    #[serde(rename = "type")]
    pub kind: SuggestionType,
    pub title: String,
    pub suggested_content: String,
}

/// Strict Section 4 structured meeting insights returned by the LLM engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeetingInsights {
    pub title: String,
    pub language: MeetingLanguage,
    pub executive_summary: String,
    pub key_decisions: Vec<String>,
    pub action_items: Vec<ActionItem>,
    pub follow_up_suggestions: Vec<FollowUpSuggestion>,
    pub open_questions: Vec<String>,
}

/// Strips optional markdown code fences, strictly parses `MeetingInsights`, and validates required fields.
pub fn parse_and_validate_insights(raw: &str) -> HelpyResult<MeetingInsights> {
    let cleaned = strip_markdown_json_fences(raw);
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

    Ok(())
}

/// Returns the strict JSON Schema object used for OpenAI-compatible structured outputs.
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
            "open_questions"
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
            }
        }
    })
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
