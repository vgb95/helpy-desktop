use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::connectors::{
    effective_title, format_owner, format_priority, format_suggestion_type, format_utc_date,
    format_utc_timestamp, resolve_preview_body, sanitize_filename_slug, DeliveryConnector,
    DispatchReceipt, MeetingExportPayload,
};
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::MeetingLanguage;

/// Configuration for exporting structured meeting notes into a local Markdown / Obsidian vault folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownConfig {
    pub output_dir: String,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// Local Markdown / Obsidian exporter writing YAML frontmatter and GitHub-flavored task checkboxes.
pub struct MarkdownObsidianConnector {
    id: String,
    config: MarkdownConfig,
}

impl MarkdownObsidianConnector {
    /// Creates a new `MarkdownObsidianConnector`.
    pub fn new(id: String, config: MarkdownConfig) -> Self {
        Self { id, config }
    }

    fn format_document(&self, payload: &MeetingExportPayload) -> String {
        let title = effective_title(payload);
        let date_str = format_utc_date(payload.started_at);
        let timestamp_str = format_utc_timestamp(payload.started_at);
        let lang = match payload.insights.language {
            MeetingLanguage::Es => "es",
            MeetingLanguage::En => "en",
            MeetingLanguage::Auto => "auto",
        };

        let mut tags = vec!["meeting".to_string(), "helpy".to_string()];
        if let Some(ref extra_tags) = self.config.tags {
            for tag in extra_tags {
                let cleaned = tag.trim();
                if !cleaned.is_empty() && !tags.iter().any(|existing| existing == cleaned) {
                    tags.push(cleaned.to_string());
                }
            }
        }
        let tags_yaml = tags
            .iter()
            .map(|t| escape_yaml_inline(t))
            .collect::<Vec<_>>()
            .join(", ");

        let mut lines = vec![
            "---".to_string(),
            format!("id: \"{}\"", escape_yaml_quoted(&payload.meeting_id)),
            format!("title: \"{}\"", escape_yaml_quoted(title)),
            format!("date: \"{date_str}\""),
            format!("started_at: \"{timestamp_str}\""),
            format!("language: \"{lang}\""),
            format!("tags: [{tags_yaml}]"),
            "---".to_string(),
            String::new(),
            format!("# {title}"),
            String::new(),
            "## Executive Summary".to_string(),
            payload.insights.executive_summary.trim().to_string(),
        ];

        if !payload.insights.key_decisions.is_empty() {
            lines.push(String::new());
            lines.push("## Key Decisions".to_string());
            for decision in &payload.insights.key_decisions {
                lines.push(format!("- {}", decision.trim()));
            }
        }

        if !payload.insights.action_items.is_empty() {
            lines.push(String::new());
            lines.push("## Action Items".to_string());
            for item in &payload.insights.action_items {
                let owner = format_owner(item.owner);
                let priority = format_priority(item.priority);
                let due = item
                    .due_hint
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|d| format!(", due: {d}"))
                    .unwrap_or_default();
                lines.push(format!(
                    "- [ ] **[{}]** {} _(owner: {}{})_",
                    priority,
                    item.task.trim(),
                    owner,
                    due
                ));
            }
        }

        if !payload.insights.follow_up_suggestions.is_empty() {
            lines.push(String::new());
            lines.push("## Follow-up Drafts".to_string());
            for suggestion in &payload.insights.follow_up_suggestions {
                lines.push(format!(
                    "- **{}** (`{}`): {}",
                    suggestion.title.trim(),
                    format_suggestion_type(suggestion.kind),
                    suggestion.suggested_content.trim()
                ));
            }
        }

        if !payload.insights.open_questions.is_empty() {
            lines.push(String::new());
            lines.push("## Open Questions".to_string());
            for question in &payload.insights.open_questions {
                lines.push(format!("- {}", question.trim()));
            }
        }

        if !payload.manual_notes.trim().is_empty() {
            lines.push(String::new());
            lines.push("## Manual Notes".to_string());
            lines.push(payload.manual_notes.trim().to_string());
        }

        lines.push(String::new());
        lines.join("\n")
    }
}

impl DeliveryConnector for MarkdownObsidianConnector {
    fn id(&self) -> &str {
        &self.id
    }

    fn validate_config(&self) -> HelpyResult<()> {
        if self.config.output_dir.trim().is_empty() {
            return Err(HelpyError::Validation(
                "markdown output_dir cannot be empty".to_string(),
            ));
        }
        Ok(())
    }

    fn render_preview(&self, payload: &MeetingExportPayload) -> HelpyResult<String> {
        Ok(resolve_preview_body(payload, |p| self.format_document(p)))
    }

    fn send(&self, payload: &MeetingExportPayload) -> HelpyResult<DispatchReceipt> {
        self.validate_config()?;
        let preview_body = self.render_preview(payload)?;

        if payload.dry_run {
            return Ok(DispatchReceipt {
                connector_id: self.id.clone(),
                external_id: None,
                summary: format!(
                    "Dry run: prepared Markdown note for {}",
                    self.config.output_dir
                ),
                dry_run: true,
                preview_body,
                artifacts: Vec::new(),
            });
        }

        let dir = PathBuf::from(self.config.output_dir.trim());
        fs::create_dir_all(&dir)?;

        let date_str = format_utc_date(payload.started_at);
        let slug = sanitize_filename_slug(effective_title(payload));
        let id_slug = sanitize_filename_slug(&payload.meeting_id);
        let file_name = format!("{date_str}-{slug}-{id_slug}.md");
        let file_path = dir.join(file_name);

        fs::write(&file_path, preview_body.as_bytes())?;
        let path_str = file_path.to_string_lossy().to_string();

        Ok(DispatchReceipt {
            connector_id: self.id.clone(),
            external_id: Some(path_str.clone()),
            summary: format!("Exported Markdown note to {path_str}"),
            dry_run: false,
            preview_body,
            artifacts: vec![path_str],
        })
    }
}

fn escape_yaml_quoted(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

fn escape_yaml_inline(input: &str) -> String {
    if input
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        input.to_string()
    } else {
        format!("\"{}\"", escape_yaml_quoted(input))
    }
}
