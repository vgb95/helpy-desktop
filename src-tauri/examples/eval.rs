//! Evals for the insight extraction and transcription pipeline. Run with `bash evals/run.sh`.

use std::process::Command;
use std::time::Instant;

use helpy_lib::domain::{Speaker, TranscriptSegment};
use helpy_lib::llm::{
    build_insights_messages_with_context, insights_json_schema, parse_and_validate_insights,
    ActionOwner, LlmConfig, LlmProvider, MeetingInsights, OpenAiCompatibleLlmClient,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Suite {
    now: String,
    weekday: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    lang: String,
    notes: String,
    #[serde(default)]
    filler_turns: usize,
    segments: Vec<(String, String)>,
    decisions: Vec<Vec<String>>,
    actions: Vec<Expected>,
    event_starts: Option<String>,
}

/// An expected item matches a predicted one when every group has at least one keyword in it.
#[derive(Deserialize)]
struct Expected {
    keys: Vec<Vec<String>>,
    owner: String,
}

#[derive(Deserialize)]
struct Clip {
    lang: String,
    text: String,
}

/// Greedy one-to-one matching: returns (expected index, predicted index) pairs.
/// ponytail: keyword matching, not semantic; swap for an LLM judge if paraphrases get missed.
fn matches(expected: &[Vec<Vec<String>>], predicted: &[String]) -> Vec<(usize, usize)> {
    let mut used = vec![false; predicted.len()];
    let mut pairs = Vec::new();
    for (e, groups) in expected.iter().enumerate() {
        let hit = predicted.iter().enumerate().position(|(p, text)| {
            let text = text.to_lowercase();
            !used[p] && groups.iter().all(|g| g.iter().any(|k| text.contains(&k.to_lowercase())))
        });
        if let Some(p) = hit {
            used[p] = true;
            pairs.push((e, p));
        }
    }
    pairs
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Word-level Levenshtein distance.
fn word_errors(reference: &[String], hypothesis: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=hypothesis.len()).collect();
    for (i, r) in reference.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, h) in hypothesis.iter().enumerate() {
            let cost = (diagonal + usize::from(r != h)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = cost;
        }
    }
    row[hypothesis.len()]
}

fn segments(case: &Case) -> Vec<TranscriptSegment> {
    let filler = (0..case.filler_turns).map(|i| {
        let speaker = if i % 2 == 0 { "me" } else { "others" };
        let text = "We went over the status of the current work again, nothing changed there.";
        (speaker.to_string(), text.to_string())
    });
    filler
        .chain(case.segments.iter().cloned())
        .enumerate()
        .map(|(i, (speaker, text))| TranscriptSegment {
            id: i as i64,
            meeting_id: case.id.clone(),
            speaker: if speaker == "me" { Speaker::Me } else { Speaker::Others },
            start_ms: i as i64 * 6000,
            end_ms: i as i64 * 6000 + 5000,
            text,
        })
        .collect()
}

#[derive(Default)]
struct Totals {
    runs: usize,
    valid_first: usize,
    valid: usize,
    decisions: [usize; 3], // matched, predicted, expected
    actions: [usize; 3],
    owners_ok: usize,
    dates: [usize; 2], // correct, expected
    languages_ok: usize,
    latencies: Vec<f64>,
}

fn score(case: &Case, out: &MeetingInsights, t: &mut Totals) {
    let decisions: Vec<Vec<Vec<String>>> =
        case.decisions.iter().map(|k| vec![k.clone()]).collect();
    t.decisions[0] += matches(&decisions, &out.key_decisions).len();
    t.decisions[1] += out.key_decisions.len();

    let keys: Vec<Vec<Vec<String>>> = case.actions.iter().map(|a| a.keys.clone()).collect();
    let tasks: Vec<String> = out.action_items.iter().map(|a| a.task.clone()).collect();
    let pairs = matches(&keys, &tasks);
    t.actions[0] += pairs.len();
    t.actions[1] += tasks.len();
    for (e, p) in pairs {
        let owner = match out.action_items[p].owner {
            ActionOwner::Me => "me",
            ActionOwner::Other => "other",
            ActionOwner::Unassigned => "unassigned",
        };
        t.owners_ok += usize::from(owner == case.actions[e].owner);
    }
    if let Some(start) = &case.event_starts {
        t.dates[0] += usize::from(out.calendar_events.iter().any(|e| e.start_iso.starts_with(start)));
    }
    let language = serde_json::to_value(out.language).unwrap_or_default();
    t.languages_ok += usize::from(language.as_str() == Some(case.lang.as_str()));
}

fn percent(part: usize, whole: usize) -> String {
    if whole == 0 {
        return "n/a".to_string();
    }
    format!("{:.0}% ({part}/{whole})", 100.0 * part as f64 / whole as f64)
}

fn eval_llm(base_url: &str, model: &str, repeats: usize) {
    let suite: Suite =
        serde_json::from_str(include_str!("../../evals/meetings.json")).expect("meetings.json");
    let client =
        OpenAiCompatibleLlmClient::without_secrets(LlmConfig::llama_server(base_url, model));
    let schema = insights_json_schema();
    let mut t = Totals::default();

    for case in &suite.cases {
        let transcript = segments(case);
        for run in 1..=repeats {
            t.runs += 1;
            // Missed items count against recall even when the run produces no valid output.
            t.decisions[2] += case.decisions.len();
            t.actions[2] += case.actions.len();
            t.dates[1] += usize::from(case.event_starts.is_some());
            let started = Instant::now();
            let mut feedback: Option<String> = None;
            // Same retry-with-repair-feedback policy as `InsightsEngine` (max_retries = 2).
            for attempt in 0..3 {
                let messages = build_insights_messages_with_context(
                    &case.notes,
                    &transcript,
                    &suite.now,
                    &suite.weekday,
                    "auto",
                    &[],
                    feedback.as_deref(),
                );
                let result = client
                    .generate_raw(&messages, &schema)
                    .and_then(|raw| parse_and_validate_insights(&raw.content));
                match result {
                    Ok(out) => {
                        t.valid += 1;
                        t.valid_first += usize::from(attempt == 0);
                        t.latencies.push(started.elapsed().as_secs_f64());
                        score(case, &out, &mut t);
                        eprintln!(
                            "{} #{run}: ok in {:.1}s | decisions {:?} | actions {:?}",
                            case.id,
                            started.elapsed().as_secs_f64(),
                            out.key_decisions,
                            out.action_items.iter().map(|a| &a.task).collect::<Vec<_>>()
                        );
                        break;
                    }
                    Err(err) => {
                        eprintln!("{} #{run} attempt {}: {err}", case.id, attempt + 1);
                        feedback = Some(err.to_string());
                    }
                }
            }
        }
    }

    t.latencies.sort_by(f64::total_cmp);
    let median = t.latencies.get(t.latencies.len() / 2).copied().unwrap_or(f64::NAN);
    let max = t.latencies.last().copied().unwrap_or(f64::NAN);
    println!("### Insight extraction: {model} ({} runs)\n", t.runs);
    println!("| Metric | Result |\n|---|---|");
    println!("| Valid JSON, first attempt | {} |", percent(t.valid_first, t.runs));
    println!("| Valid JSON, after retries | {} |", percent(t.valid, t.runs));
    println!("| Action items recall | {} |", percent(t.actions[0], t.actions[2]));
    println!("| Action items precision | {} |", percent(t.actions[0], t.actions[1]));
    println!("| Owner correct (matched actions) | {} |", percent(t.owners_ok, t.actions[0]));
    println!("| Decisions recall | {} |", percent(t.decisions[0], t.decisions[2]));
    println!("| Decisions precision | {} |", percent(t.decisions[0], t.decisions[1]));
    println!("| Relative date resolved | {} |", percent(t.dates[0], t.dates[1]));
    println!("| Language detected | {} |", percent(t.languages_ok, t.valid));
    println!("| Latency, median / max | {median:.1}s / {max:.1}s |\n");
}

fn eval_stt(model: &str, audio_dir: &str) {
    let clips: Vec<Clip> =
        serde_json::from_str(include_str!("../../evals/stt.json")).expect("stt.json");
    println!("### Transcription: {model}\n\n| Language | WER | Seconds per clip |\n|---|---|---|");
    for lang in ["en", "es"] {
        let (mut errors, mut total, mut count, mut seconds) = (0, 0, 0, 0.0);
        for (i, clip) in clips.iter().enumerate().filter(|(_, c)| c.lang == lang) {
            let started = Instant::now();
            // Same decoding flags as `inference/stt.rs`.
            let output = Command::new("whisper-cli")
                .args(["-m", model, "-f", &format!("{audio_dir}/{i}.wav"), "-l", lang])
                .args(["-bs", "1", "-bo", "1", "-fa", "--suppress-nst", "-nt", "-np"])
                .output()
                .expect("whisper-cli not found");
            assert!(output.status.success(), "whisper-cli failed on clip {i}");
            seconds += started.elapsed().as_secs_f64();
            let hypothesis = String::from_utf8_lossy(&output.stdout);
            eprintln!("[{lang}] {}", hypothesis.trim());
            let reference = words(&clip.text);
            errors += word_errors(&reference, &words(&hypothesis));
            total += reference.len();
            count += 1;
        }
        println!(
            "| {lang} | {:.1}% ({errors}/{total} words) | {:.1} |",
            100.0 * errors as f64 / total as f64,
            seconds / count as f64
        );
    }
    println!();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["llm", base_url, model, repeats] => {
            eval_llm(base_url, model, repeats.parse().expect("repeats must be a number"))
        }
        ["stt", model, audio_dir] => eval_stt(model, audio_dir),
        _ => panic!("usage: eval llm <base_url> <model> <repeats> | eval stt <model> <audio_dir>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoring_counts_word_errors_and_matches_each_prediction_once() {
        assert_eq!(word_errors(&words("a b c d"), &words("a x c")), 2);
        assert_eq!(word_errors(&words("Hola, qué tal."), &words("hola qué tal")), 0);
        let key = vec![vec!["plan".to_string()]];
        assert_eq!(matches(&[key.clone(), key], &["Send the Plan".to_string()]), vec![(0, 0)]);
    }
}
