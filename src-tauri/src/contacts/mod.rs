use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::db::repository::MeetingRepository;
use crate::llm::schema::MeetingInsights;

/// Unified contact candidate resolved from SQLite, Apple Contacts, or Calendar attendees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedContact {
    pub display_name: String,
    pub email: String,
    pub organization: Option<String>,
    pub source: String,
}

/// Searches contacts strictly locally (SQLite `contacts` directory + upcoming Calendar
/// attendees) with ZERO AppleScript / Automation / Contacts TCC prompts.
pub fn search_contacts_local_only(query: &str, repo: &MeetingRepository) -> Vec<ResolvedContact> {
    let trimmed = query.trim();
    let mut candidates = Vec::new();

    if let Ok(saved) = repo.search_saved_contacts(trimmed) {
        for row in saved {
            candidates.push(ResolvedContact {
                display_name: row.display_name,
                email: row.email,
                organization: row.organization,
                source: row.source,
            });
        }
    }

    if !trimmed.is_empty() {
        for (display_name, email, _event_title) in crate::calendar::search_attendee_contacts(trimmed)
        {
            candidates.push(ResolvedContact {
                display_name,
                email,
                organization: None,
                source: "calendar_attendee".to_string(),
            });
        }
    }

    dedup_and_rank_contacts(trimmed, candidates)
}

/// Default non-prompting contact lookup (local SQLite + cached Calendar attendees).
pub fn search_contacts(query: &str, repo: &MeetingRepository) -> Vec<ResolvedContact> {
    search_contacts_local_only(query, repo)
}

/// Explicitly imports Apple Contacts into Helpy's local SQLite directory when requested by user.
pub fn sync_macos_contacts(repo: &MeetingRepository) -> crate::error::HelpyResult<Vec<ResolvedContact>> {
    #[cfg(target_os = "macos")]
    {
        let fetched = fetch_all_macos_contacts()?;
        for contact in &fetched {
            let _ = repo.upsert_contact(
                &contact.display_name,
                &contact.email,
                contact.organization.as_deref(),
                "macos_contacts",
            );
        }
        return Ok(search_contacts_local_only("", repo));
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(search_contacts_local_only("", repo))
    }
}

/// Fills missing `recipient_email` on `email_drafts` and appends resolved `attendee_emails` on
/// `calendar_events` strictly from local cached contacts without triggering OS prompts.
pub fn enrich_insights_with_contacts(insights: &mut MeetingInsights, repo: &MeetingRepository) {
    for draft in &mut insights.email_drafts {
        let has_email = draft
            .recipient_email
            .as_deref()
            .map(str::trim)
            .is_some_and(|e| !e.is_empty());
        if has_email {
            continue;
        }
        let recipient = draft.recipient_name.trim();
        if recipient.is_empty() {
            continue;
        }
        let matches = search_contacts_local_only(recipient, repo);
        if let Some(best) = pick_strong_match(recipient, &matches) {
            draft.recipient_email = Some(best.email.clone());
        }
    }

    for event in &mut insights.calendar_events {
        let mut seen_emails: std::collections::HashSet<String> = event
            .attendee_emails
            .iter()
            .map(|e| e.trim().to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect();

        for attendee in &event.attendees {
            let name = attendee.trim();
            if name.is_empty() {
                continue;
            }
            let matches = search_contacts_local_only(name, repo);
            if let Some(best) = pick_strong_match(name, &matches) {
                let lower = best.email.trim().to_ascii_lowercase();
                if !lower.is_empty() && seen_emails.insert(lower) {
                    event.attendee_emails.push(best.email.clone());
                }
            }
        }
    }
}

/// Deduplicates `candidates` case-insensitively by email and ranks exact/prefix first-name matches first.
pub fn dedup_and_rank_contacts(
    query: &str,
    candidates: Vec<ResolvedContact>,
) -> Vec<ResolvedContact> {
    let mut by_email: HashMap<String, ResolvedContact> = HashMap::new();

    for mut c in candidates {
        let email_trimmed = c.email.trim();
        if email_trimmed.is_empty() || !email_trimmed.contains('@') {
            continue;
        }
        c.email = email_trimmed.to_string();
        c.display_name = c.display_name.trim().to_string();
        if c.display_name.is_empty() {
            c.display_name = c.email.clone();
        }
        c.organization = c
            .organization
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let key = c.email.to_ascii_lowercase();
        match by_email.get_mut(&key) {
            Some(existing) => {
                if source_priority(&c.source) < source_priority(&existing.source) {
                    if c.organization.is_none() {
                        c.organization = existing.organization.clone();
                    }
                    *existing = c;
                } else if existing.organization.is_none() && c.organization.is_some() {
                    existing.organization = c.organization;
                }
            }
            None => {
                by_email.insert(key, c);
            }
        }
    }

    let mut deduped: Vec<ResolvedContact> = by_email.into_values().collect();
    let q_lower = query.trim().to_ascii_lowercase();

    deduped.sort_by(|a, b| {
        contact_rank_key(&q_lower, a).cmp(&contact_rank_key(&q_lower, b))
    });

    deduped
}

fn pick_strong_match<'a>(
    query: &str,
    matches: &'a [ResolvedContact],
) -> Option<&'a ResolvedContact> {
    let first = matches.first()?;
    let q_lower = query.trim().to_ascii_lowercase();
    let (tier, _, _, _) = contact_rank_key(&q_lower, first);

    if tier == 0 {
        return Some(first);
    }
    if tier <= 2 {
        let same_tier_count = matches
            .iter()
            .filter(|c| contact_rank_key(&q_lower, c).0 == tier)
            .count();
        if same_tier_count == 1 {
            return Some(first);
        }
    }
    None
}

fn contact_rank_key(q_lower: &str, contact: &ResolvedContact) -> (u8, u8, usize, String) {
    let name_lower = contact.display_name.to_ascii_lowercase();
    let email_lower = contact.email.to_ascii_lowercase();
    let first_token = name_lower.split_whitespace().next().unwrap_or("");
    let email_local = email_lower.split('@').next().unwrap_or("");

    let match_tier = if q_lower.is_empty() {
        4
    } else if name_lower == q_lower || email_lower == q_lower {
        0
    } else if first_token == q_lower {
        1
    } else if name_lower.starts_with(q_lower) {
        2
    } else if name_lower
        .split_whitespace()
        .any(|tok| tok.starts_with(q_lower))
        || email_local.starts_with(q_lower)
    {
        3
    } else {
        4
    };

    (
        match_tier,
        source_priority(&contact.source),
        contact.display_name.len(),
        name_lower,
    )
}

fn source_priority(source: &str) -> u8 {
    match source {
        "manual" | "sqlite" => 0,
        "macos_contacts" => 1,
        "calendar_attendee" => 2,
        _ => 3,
    }
}

#[cfg(target_os = "macos")]
fn fetch_all_macos_contacts() -> crate::error::HelpyResult<Vec<ResolvedContact>> {
    const APPLESCRIPT: &str = r#"on run
    set outLines to {}
    tell application "Contacts"
        set allPeople to every person
        repeat with p in allPeople
            if (count of outLines) >= 250 then exit repeat
            set pName to ""
            try
                set pName to (name of p) as text
            end try
            set pOrg to ""
            try
                set orgVal to organization of p
                if orgVal is not missing value then set pOrg to orgVal as text
            end try
            try
                repeat with em in emails of p
                    set eVal to (value of em) as text
                    if eVal is not "" then
                        set end of outLines to pName & tab & eVal & tab & pOrg
                    end if
                end repeat
            end try
        end repeat
    end tell
    set AppleScript's text item delimiters to linefeed
    return outLines as text
end run"#;

    let mut child = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(APPLESCRIPT)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| crate::error::HelpyError::Connector(format!("failed to launch osascript: {e}")))?;

    let deadline = Instant::now() + Duration::from_millis(4500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|e| crate::error::HelpyError::Connector(format!("contacts sync wait error: {e}")))?;
                if !status.success() {
                    let err_txt = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    return Err(crate::error::HelpyError::Connector(if err_txt.is_empty() {
                        "Apple Contacts access denied or Contacts app unavailable".to_string()
                    } else {
                        err_txt
                    }));
                }
                let stdout = String::from_utf8_lossy(&output.stdout);
                return Ok(parse_osascript_contact_lines(&stdout));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(crate::error::HelpyError::Connector(
                        "Timed out waiting for Apple Contacts access".to_string(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(crate::error::HelpyError::Connector(format!(
                    "failed polling Contacts sync: {e}"
                )));
            }
        }
    }
}

fn parse_osascript_contact_lines(stdout: &str) -> Vec<ResolvedContact> {
    let mut contacts = Vec::new();
    for line in stdout.lines() {
        let trimmed_line = line.trim();
        if trimmed_line.is_empty() {
            continue;
        }
        let mut parts = trimmed_line.splitn(3, '\t');
        let name = parts.next().unwrap_or("").trim();
        let email = parts.next().unwrap_or("").trim();
        let org = parts.next().unwrap_or("").trim();
        if email.is_empty() || !email.contains('@') {
            continue;
        }
        contacts.push(ResolvedContact {
            display_name: if name.is_empty() {
                email.to_string()
            } else {
                name.to_string()
            },
            email: email.to_string(),
            organization: if org.is_empty() {
                None
            } else {
                Some(org.to_string())
            },
            source: "macos_contacts".to_string(),
        });
    }
    contacts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::llm::schema::{CalendarEventAction, EmailDraftAction, MeetingLanguage};

    #[test]
    fn contacts_dedup_ranks_first_name_matches_and_enriches_insights() {
        let deduped = dedup_and_rank_contacts(
            "Noelia",
            vec![
                ResolvedContact {
                    display_name: "Ana Noelia".to_string(),
                    email: "ana.noelia@example.com".to_string(),
                    organization: None,
                    source: "macos_contacts".to_string(),
                },
                ResolvedContact {
                    display_name: "Noelia Garcia".to_string(),
                    email: "noelia.garcia@acme.com".to_string(),
                    organization: Some("Acme".to_string()),
                    source: "macos_contacts".to_string(),
                },
                ResolvedContact {
                    display_name: "Noelia Garcia".to_string(),
                    email: "NOELIA.GARCIA@acme.com".to_string(),
                    organization: None,
                    source: "calendar_attendee".to_string(),
                },
            ],
        );

        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].display_name, "Noelia Garcia");
        assert_eq!(deduped[0].email, "noelia.garcia@acme.com");
        assert_eq!(deduped[0].organization.as_deref(), Some("Acme"));
        assert_eq!(deduped[0].source, "macos_contacts");

        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        repo.upsert_contact("Noelia Garcia", "noelia.garcia@acme.com", Some("Acme"), "manual")
            .unwrap();
        repo.upsert_contact("Carlos Ruiz", "carlos@acme.com", Some("Acme"), "manual")
            .unwrap();

        let mut insights = MeetingInsights {
            title: "Follow up".to_string(),
            language: MeetingLanguage::Es,
            executive_summary: "Aligned next steps.".to_string(),
            email_drafts: vec![EmailDraftAction {
                recipient_name: "Noelia".to_string(),
                recipient_email: None,
                subject: "Proposal".to_string(),
                body: "Hi Noelia, attached is the update.".to_string(),
                context_reason: None,
            }],
            calendar_events: vec![CalendarEventAction {
                title: "Sync".to_string(),
                start_iso: "2026-10-10T12:00:00".to_string(),
                end_iso: "2026-10-10T12:30:00".to_string(),
                duration_minutes: 30,
                attendees: vec!["Carlos Ruiz".to_string()],
                attendee_emails: vec![],
                location: None,
                notes: None,
            }],
            ..Default::default()
        };

        enrich_insights_with_contacts(&mut insights, &repo);
        assert_eq!(
            insights.email_drafts[0].recipient_email.as_deref(),
            Some("noelia.garcia@acme.com")
        );
        assert_eq!(
            insights.calendar_events[0].attendee_emails,
            vec!["carlos@acme.com".to_string()]
        );

        let parsed_lines =
            parse_osascript_contact_lines("Noelia Garcia\tnoelia@acme.com\tAcme Corp\n");
        assert_eq!(parsed_lines.len(), 1);
        assert_eq!(parsed_lines[0].organization.as_deref(), Some("Acme Corp"));
    }
}
