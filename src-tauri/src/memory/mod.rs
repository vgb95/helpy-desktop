use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::analytics::infer_meeting_project;
use crate::db::repository::MeetingRepository;
use crate::error::HelpyResult;
use crate::llm::schema::MeetingInsights;

const ACTION_CHECKS_KEY_PREFIX: &str = "meeting_action_checks:";

/// Recalled agreement and unresolved tasks from a semantically related prior meeting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryMatch {
    pub meeting_id: String,
    pub title: String,
    pub project_name: String,
    pub started_at: i64,
    pub relevance_score: f64,
    #[serde(default)]
    pub similarity_score: f64,
    pub matched_concepts: Vec<String>,
    #[serde(default)]
    pub matched_terms: Vec<String>,
    pub past_decisions: Vec<String>,
    #[serde(default)]
    pub key_decisions: Vec<String>,
    pub open_action_items: Vec<String>,
    pub excerpt: String,
}

/// Cross-meeting semantic memory lookup response grounded strictly in local SQLite records.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryRecallResponse {
    pub query_used: String,
    pub total_scanned: usize,
    pub matches: Vec<MemoryMatch>,
    #[serde(default)]
    pub open_commitments: Vec<String>,
}

/// Recalls related prior meetings, past decisions, and open action items using hybrid
/// token-overlap + ASCII character 3-gram cosine similarity over local SQLite meetings.
pub fn recall_related_memories(
    repo: &MeetingRepository,
    active_meeting_id: Option<&str>,
    explicit_query: Option<&str>,
    limit: usize,
) -> HelpyResult<MemoryRecallResponse> {
    let meetings = repo.list_meetings()?;
    let max_results = limit.clamp(1, 12);

    let mut seed_parts: Vec<String> = Vec::new();
    if let Some(q) = explicit_query.map(str::trim).filter(|s| !s.is_empty()) {
        seed_parts.push(q.to_string());
    } else if let Some(active_id) = active_meeting_id {
        if let Ok(active_m) = repo.get_meeting(active_id) {
            if let Some(ref t) = active_m.title {
                seed_parts.push(t.clone());
            }
            if !active_m.manual_notes.trim().is_empty() {
                seed_parts.push(active_m.manual_notes.clone());
            }
            if let Some(ref raw_ins) = active_m.insights_json {
                if let Ok(ins) = serde_json::from_str::<MeetingInsights>(raw_ins) {
                    seed_parts.push(ins.executive_summary);
                    seed_parts.extend(ins.key_decisions);
                }
            }
            if let Ok(segs) = repo.list_transcript_segments(active_id) {
                for seg in segs.iter().take(6) {
                    seed_parts.push(seg.text.clone());
                }
            }
        }
    }

    let query_text = seed_parts.join(" ");
    let query_normalized = fold_ascii_lower(&query_text);
    let query_tokens = extract_tokens(&query_normalized);
    let query_trigrams = build_trigram_tf(&query_normalized);

    let candidate_meetings: Vec<_> = meetings
        .into_iter()
        .filter(|m| active_meeting_id.map(|id| id != m.id).unwrap_or(true))
        .collect();
    let total_scanned = candidate_meetings.len();

    let mut scored_matches: Vec<MemoryMatch> = Vec::new();
    let newest_ts = candidate_meetings
        .iter()
        .map(|m| m.started_at)
        .max()
        .unwrap_or(0);

    for m in candidate_meetings {
        let parsed_ins = m
            .insights_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<MeetingInsights>(raw).ok());

        let title = m
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| parsed_ins.as_ref().map(|i| i.title.clone()))
            .unwrap_or_else(|| "Untitled Session".to_string());

        let project_name = infer_meeting_project(repo, &m.id, &title, &m.manual_notes);
        let segs = repo.list_transcript_segments(&m.id).unwrap_or_default();

        let mut corpus_parts = vec![title.clone(), project_name.clone(), m.manual_notes.clone()];
        let mut past_decisions = Vec::new();
        let mut open_action_items = Vec::new();
        let mut excerpt = String::new();

        if let Some(ref ins) = parsed_ins {
            corpus_parts.push(ins.executive_summary.clone());
            excerpt = ins.executive_summary.trim().to_string();
            for dec in &ins.key_decisions {
                if !dec.trim().is_empty() {
                    past_decisions.push(dec.trim().to_string());
                    corpus_parts.push(dec.clone());
                }
            }
            let checks_key = format!("{ACTION_CHECKS_KEY_PREFIX}{}", m.id);
            let checks: Vec<bool> = repo
                .get_setting(&checks_key)
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();

            for (idx, item) in ins.action_items.iter().enumerate() {
                corpus_parts.push(item.task.clone());
                if !checks.get(idx).copied().unwrap_or(false) && !item.task.trim().is_empty() {
                    open_action_items.push(item.task.trim().to_string());
                }
            }
        }

        if excerpt.is_empty() && !m.manual_notes.trim().is_empty() {
            excerpt = m.manual_notes.trim().chars().take(180).collect();
        }
        for seg in segs.iter().take(6) {
            corpus_parts.push(seg.text.clone());
            if excerpt.is_empty() && !seg.text.trim().is_empty() {
                excerpt = seg.text.trim().chars().take(180).collect();
            }
        }

        let doc_norm = fold_ascii_lower(&corpus_parts.join(" "));
        let doc_tokens = extract_tokens(&doc_norm);

        let (relevance_score, matched_concepts) = if query_tokens.is_empty() {
            // Cold start with no query yet: surface recent meetings holding agreements or open actions.
            if past_decisions.is_empty() && open_action_items.is_empty() {
                continue;
            }
            let age_days = ((newest_ts - m.started_at).max(0) as f64) / 86_400.0;
            let recency = 1.0 / (1.0 + age_days * 0.15);
            (0.25 + 0.5 * recency, vec![project_name.clone()])
        } else {
            let matched: Vec<String> = query_tokens
                .intersection(&doc_tokens)
                .take(6)
                .cloned()
                .collect();
            let token_jaccard = matched.len() as f64
                / (query_tokens.len().max(1) as f64).sqrt()
                / (doc_tokens.len().max(1) as f64).sqrt();
            let doc_trigrams = build_trigram_tf(&doc_norm);
            let trigram_cos = cosine_similarity(&query_trigrams, &doc_trigrams);
            let combined = (0.55 * trigram_cos) + (0.45 * token_jaccard);
            if combined < 0.08 && matched.is_empty() {
                continue;
            }
            let age_days = ((newest_ts - m.started_at).max(0) as f64) / 86_400.0;
            let recency_bonus = 0.05 / (1.0 + age_days * 0.2);
            ((combined + recency_bonus).min(1.0), matched)
        };

        let rounded_score = (relevance_score * 1000.0).round() / 1000.0;
        let decisions: Vec<String> = past_decisions.into_iter().take(4).collect();
        let open_items: Vec<String> = open_action_items.into_iter().take(4).collect();

        scored_matches.push(MemoryMatch {
            meeting_id: m.id,
            title,
            project_name,
            started_at: m.started_at,
            relevance_score: rounded_score,
            similarity_score: rounded_score,
            matched_concepts: matched_concepts.clone(),
            matched_terms: matched_concepts,
            past_decisions: decisions.clone(),
            key_decisions: decisions,
            open_action_items: open_items,
            excerpt,
        });
    }

    scored_matches.sort_by(|a, b| {
        b.relevance_score
            .partial_cmp(&a.relevance_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.started_at.cmp(&a.started_at))
    });
    scored_matches.truncate(max_results);

    let mut open_commitments = Vec::new();
    for m in &scored_matches {
        for item in &m.open_action_items {
            let formatted = format!("[{}] {}", m.title, item);
            if !open_commitments.contains(&formatted) {
                open_commitments.push(formatted);
            }
            if open_commitments.len() >= 6 {
                break;
            }
        }
        if open_commitments.len() >= 6 {
            break;
        }
    }

    Ok(MemoryRecallResponse {
        query_used: query_text.trim().chars().take(120).collect(),
        total_scanned,
        matches: scored_matches,
        open_commitments,
    })
}

fn fold_ascii_lower(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            '\u{00E0}'..='\u{00E5}' | '\u{00C0}'..='\u{00C5}' => 'a',
            '\u{00E8}'..='\u{00EB}' | '\u{00C8}'..='\u{00CB}' => 'e',
            '\u{00EC}'..='\u{00EF}' | '\u{00CC}'..='\u{00CF}' => 'i',
            '\u{00F2}'..='\u{00F6}' | '\u{00D2}'..='\u{00D6}' => 'o',
            '\u{00F9}'..='\u{00FC}' | '\u{00D9}'..='\u{00DC}' => 'u',
            '\u{00F1}' | '\u{00D1}' => 'n',
            '\u{00E7}' | '\u{00C7}' => 'c',
            other => other,
        };
        out.push(mapped.to_ascii_lowercase());
    }
    out
}

fn extract_tokens(normalized: &str) -> BTreeSet<String> {
    normalized
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| tok.len() >= 3)
        .filter(|tok| {
            !matches!(
                *tok,
                "the" | "and" | "for" | "with" | "que" | "los" | "las" | "por" | "para" | "con"
            )
        })
        .map(ToString::to_string)
        .collect()
}

fn build_trigram_tf(normalized: &str) -> HashMap<[u8; 3], f64> {
    let clean: Vec<u8> = normalized
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() { b } else { b' ' })
        .collect();
    let mut counts: HashMap<[u8; 3], f64> = HashMap::new();
    for win in clean.windows(3) {
        let tri = [win[0], win[1], win[2]];
        *counts.entry(tri).or_insert(0.0) += 1.0;
    }
    counts
}

fn cosine_similarity(a: &HashMap<[u8; 3], f64>, b: &HashMap<[u8; 3], f64>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut norm_a = 0.0;
    let mut norm_b = 0.0;
    for (&k, &va) in a {
        norm_a += va * va;
        if let Some(&vb) = b.get(&k) {
            dot += va * vb;
        }
    }
    for &vb in b.values() {
        norm_b += vb * vb;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom <= 0.0 {
        0.0
    } else {
        dot / denom
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::domain::MeetingStatus;
    use crate::llm::schema::{ActionItem, ActionOwner, ActionPriority, MeetingLanguage};

    #[test]
    fn v10_hybrid_memory_recalls_past_agreements_and_excludes_completed_tasks() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        repo.create_meeting("mtg-past-1", Some("Acme Corp - Security Agreement"), 1_700_000_000)
            .unwrap();
        repo.transition_meeting_status("mtg-past-1", MeetingStatus::Recording)
            .unwrap();
        let past_ins = MeetingInsights {
            title: "Acme Corp - Security Agreement".to_string(),
            language: MeetingLanguage::En,
            executive_summary: "Aligned on Okta SSO metadata and EU Zero Data Retention DPA."
                .to_string(),
            key_decisions: vec!["Deploy local-only EU ZDR across 40 seats".to_string()],
            action_items: vec![
                ActionItem {
                    task: "Already completed initial NDA signature".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: None,
                    priority: ActionPriority::Low,
                },
                ActionItem {
                    task: "Deliver Okta SAML metadata checklist".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Friday".to_string()),
                    priority: ActionPriority::High,
                },
            ],
            follow_up_suggestions: vec![],
            open_questions: vec![],
            ..Default::default()
        };
        repo.set_insights_json("mtg-past-1", &serde_json::to_string(&past_ins).unwrap())
            .unwrap();
        repo.set_setting("meeting_action_checks:mtg-past-1", "[true,false]")
            .unwrap();

        repo.create_meeting("mtg-past-2", Some("Internal Lunch Ops"), 1_700_000_500)
            .unwrap();
        repo.update_manual_notes("mtg-past-2", "Order vegetarian catering on Tuesday")
            .unwrap();

        repo.create_meeting("mtg-current", Some("Acme Corp - Follow Up"), 1_700_010_000)
            .unwrap();
        repo.update_manual_notes("mtg-current", "Review Okta SAML checklist and ZDR deployment")
            .unwrap();

        let recall = recall_related_memories(&repo, Some("mtg-current"), None, 3).unwrap();
        assert!(!recall.matches.is_empty());
        assert_eq!(recall.matches[0].meeting_id, "mtg-past-1");
        assert_eq!(recall.matches[0].project_name, "Acme Corp");
        assert!(recall.matches[0]
            .past_decisions
            .iter()
            .any(|d| d.contains("EU ZDR")));
        assert_eq!(
            recall.matches[0].open_action_items,
            vec!["Deliver Okta SAML metadata checklist".to_string()]
        );
    }

    #[test]
    fn v12_memory_match_serializes_canonical_ts_fields() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        repo.create_meeting("mtg-prior", Some("Q4 Security Architecture"), 1_700_000_000)
            .unwrap();
        let prior_ins = MeetingInsights {
            title: "Q4 Security Architecture".to_string(),
            language: MeetingLanguage::En,
            executive_summary: "Aligned on OS keychain isolation and local capture.".to_string(),
            key_decisions: vec!["Store all API tokens strictly in OS keychain".to_string()],
            action_items: vec![ActionItem {
                task: "Audit SQLite tables for zero plaintext tokens".to_string(),
                owner: ActionOwner::Me,
                due_hint: Some("Friday".to_string()),
                priority: ActionPriority::High,
            }],
            follow_up_suggestions: vec![],
            open_questions: vec![],
            ..Default::default()
        };
        repo.set_insights_json("mtg-prior", &serde_json::to_string(&prior_ins).unwrap())
            .unwrap();

        repo.create_meeting("mtg-now", Some("Keychain Follow-Up"), 1_700_010_000)
            .unwrap();
        repo.update_manual_notes("mtg-now", "Review keychain isolation and SQLite audit")
            .unwrap();

        let recall = recall_related_memories(&repo, Some("mtg-now"), None, 3).unwrap();
        assert!(!recall.matches.is_empty());

        let json = serde_json::to_value(&recall).unwrap();
        let open_commitments = json
            .get("open_commitments")
            .and_then(|v| v.as_array())
            .expect("open_commitments array must be present");
        assert!(!open_commitments.is_empty());
        assert!(open_commitments[0]
            .as_str()
            .unwrap_or_default()
            .contains("Audit SQLite tables"));

        let first_match = &json["matches"][0];
        let sim = first_match["similarity_score"]
            .as_f64()
            .expect("similarity_score must be present");
        let rel = first_match["relevance_score"]
            .as_f64()
            .expect("relevance_score must be present");
        assert!((sim - rel).abs() < 1e-9);

        let matched_terms = first_match["matched_terms"]
            .as_array()
            .expect("matched_terms array must be present");
        let matched_concepts = first_match["matched_concepts"]
            .as_array()
            .expect("matched_concepts array must be present");
        assert_eq!(matched_terms, matched_concepts);

        let key_decisions = first_match["key_decisions"]
            .as_array()
            .expect("key_decisions array must be present");
        let past_decisions = first_match["past_decisions"]
            .as_array()
            .expect("past_decisions array must be present");
        assert_eq!(key_decisions, past_decisions);
        assert_eq!(
            key_decisions[0].as_str(),
            Some("Store all API tokens strictly in OS keychain")
        );
    }
}
