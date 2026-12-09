use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use crate::analytics::{compute_workspace_analytics, TrackerKeywordCount};
use crate::audio::AudioLevels;
use crate::auth::{AccountPlan, AuthSession};
use crate::commands::{
    load_meeting_detail, ActiveRecordingHandle, MeetingDetail, EVENT_AUDIO_LEVELS,
    EVENT_MEETING_STATE_CHANGED, EVENT_TRANSCRIPT_SEGMENT,
};
use crate::db::repository::MeetingRepository;
use crate::domain::{MeetingStatus, Speaker};
use crate::error::{HelpyError, HelpyResult};
use crate::llm::schema::{
    validate_insights, ActionItem, ActionOwner, ActionPriority, FollowUpSuggestion,
    MeetingInsights, MeetingLanguage, SuggestionType,
};

/// Privacy tier label displayed in the Team Admin Edge Telemetry dashboard.
pub const EDGE_TELEMETRY_PRIVACY_TIER: &str =
    "Tier 1 · Edge Metrics Only (No Raw Audio/Transcripts Synced)";

const LIVE_REPLAY_TOTAL_MS: u64 = 5_500;

/// Built-in realistic 2-minute meeting simulation scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SimulationScenario {
    #[default]
    EnterpriseSales,
    ProductSprint,
}

impl SimulationScenario {
    /// Returns the canonical snake_case identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EnterpriseSales => "enterprise_sales",
            Self::ProductSprint => "product_sprint",
        }
    }

    /// Returns the human-readable title for the simulated meeting.
    pub fn title(self) -> &'static str {
        match self {
            Self::EnterpriseSales => "Acme Corp Enterprise Pilot & Security Review",
            Self::ProductSprint => "Helpy v0.3 Commercial Release Sprint Sync",
        }
    }

    /// Returns the total simulated call duration in seconds (>= 120 seconds).
    pub fn duration_seconds(self) -> i64 {
        match self {
            Self::EnterpriseSales => 124,
            Self::ProductSprint => 120,
        }
    }
}

impl FromStr for SimulationScenario {
    type Err = HelpyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "enterprise_sales" => Ok(Self::EnterpriseSales),
            "product_sprint" => Ok(Self::ProductSprint),
            other => Err(HelpyError::Validation(format!(
                "unknown simulation scenario: '{other}'"
            ))),
        }
    }
}

/// Parses an optional scenario string, defaulting to `EnterpriseSales`.
pub fn parse_scenario(raw: Option<&str>) -> HelpyResult<SimulationScenario> {
    match raw {
        Some(value) => SimulationScenario::from_str(value),
        None => Ok(SimulationScenario::EnterpriseSales),
    }
}

/// Scripted transcript turn for dual-channel meeting simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptedTurn {
    pub speaker: Speaker,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: &'static str,
}

/// PII-free Level 1 Edge Telemetry metrics for a single workspace seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeamMemberTelemetry {
    pub seat_id: String,
    pub role_label: String,
    pub is_current_user: bool,
    pub total_meetings: usize,
    pub total_call_minutes: f64,
    pub avg_talk_to_listen_ratio: f64,
    pub action_completion_rate: f64,
    pub avg_speed_to_follow_up_seconds: Option<f64>,
    pub total_dispatches_sent: usize,
    pub tracker_keyword_counts: Vec<TrackerKeywordCount>,
}

/// Team Admin Edge Telemetry rollup combining Seat 1 live metrics with anonymized peer benchmarks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeamAdminOverview {
    pub organization: String,
    pub plan: AccountPlan,
    pub privacy_tier: String,
    pub team_total_meetings: usize,
    pub team_total_call_minutes: f64,
    pub team_avg_talk_to_listen_ratio: f64,
    pub team_action_completion_rate: f64,
    pub team_avg_speed_to_follow_up_seconds: Option<f64>,
    pub team_tracker_hits: Vec<TrackerKeywordCount>,
    pub members: Vec<TeamMemberTelemetry>,
}

struct SimulationFlagGuard(Arc<AtomicBool>);

impl Drop for SimulationFlagGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Returns the scripted 2-minute dual-channel transcript turns for `scenario`.
pub fn scripted_turns(scenario: SimulationScenario) -> Vec<ScriptedTurn> {
    match scenario {
        SimulationScenario::EnterpriseSales => vec![
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 0,
                end_ms: 9_500,
                text: "Thanks for joining today. Let us walk through Acme Corp's rollout timeline and enterprise pricing tier.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 10_200,
                end_ms: 21_000,
                text: "Appreciate it. Our security team is comparing your local-first architecture against a legacy cloud competitor.",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 22_000,
                end_ms: 33_500,
                text: "Unlike that competitor, Helpy keeps raw audio and transcripts on-device and stores API tokens only in the OS keychain.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 34_200,
                end_ms: 45_000,
                text: "Keeping credentials in the OS keychain helps our security review. What about LLM routing when we want zero local GPU load?",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 46_000,
                end_ms: 57_500,
                text: "You can switch from local Ollama to OpenRouter free or enterprise endpoints in one click with strict JSON schema validation.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 58_300,
                end_ms: 69_500,
                text: "Good. On pricing, how many seats are included in the Team and Enterprise plans for our 40-person revenue team?",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 70_200,
                end_ms: 81_500,
                text: "Team covers up to 25 seats with shared trackers, while Enterprise includes unlimited seats, SSO, and Level 1 edge telemetry.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 82_300,
                end_ms: 93_000,
                text: "Edge telemetry without syncing raw audio is a clear differentiator over our current competitor.",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 93_800,
                end_ms: 104_000,
                text: "We also export structured recaps directly to Markdown vaults, Teams, or webhooks with idempotent delivery.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 104_800,
                end_ms: 113_000,
                text: "Our target timeline is a pilot launch next Tuesday if security sign-off lands by Friday.",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 113_600,
                end_ms: 119_500,
                text: "I will send the updated pricing sheet, security architecture packet, and keychain audit note today.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 120_000,
                end_ms: 124_000,
                text: "Sounds great. Let us reconvene Monday morning to lock the pilot seats.",
            },
        ],
        SimulationScenario::ProductSprint => vec![
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 0,
                end_ms: 10_000,
                text: "Welcome to our v0.3 sprint sync. Let us review the release timeline, security checks, and OpenRouter preset reliability.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 11_000,
                end_ms: 22_500,
                text: "Audio capture and Whisper.cpp diarization are green. We also verified that keychain secret storage never writes tokens to SQLite.",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 23_500,
                end_ms: 35_000,
                text: "Awesome. How is the Team Admin Edge Telemetry dashboard looking compared to our nearest competitor?",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 36_000,
                end_ms: 48_000,
                text: "Our local-first design computes talk-to-listen ratio and pricing tracker hits locally, so zero raw transcripts leave the laptop.",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 49_000,
                end_ms: 61_000,
                text: "Let us make sure dry-run connector previews work out of the box with a seeded local Markdown vault.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 62_000,
                end_ms: 74_500,
                text: "Done. Users can test OpenRouter or Ollama insights and dispatch a full Markdown recap immediately.",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 75_500,
                end_ms: 88_000,
                text: "What is our biggest timeline risk before Friday's beta milestone?",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 89_000,
                end_ms: 101_000,
                text: "Only packaging notarization and confirming pricing tier badges in the account modal.",
            },
            ScriptedTurn {
                speaker: Speaker::Me,
                start_ms: 102_000,
                end_ms: 111_500,
                text: "I will take the pricing badge polish and security checklist verification today.",
            },
            ScriptedTurn {
                speaker: Speaker::Others,
                start_ms: 112_200,
                end_ms: 120_000,
                text: "Great, I will finish the release notes and schedule Monday's sprint retro.",
            },
        ],
    }
}

/// Builds and strictly validates `MeetingInsights` for `scenario`, prioritizing `manual_notes` at
/// the top of `executive_summary` when non-empty.
pub fn build_simulated_insights(
    scenario: SimulationScenario,
    manual_notes: &str,
    language_hint: Option<MeetingLanguage>,
) -> HelpyResult<MeetingInsights> {
    let language = language_hint.unwrap_or(MeetingLanguage::En);
    let trimmed_notes = manual_notes.trim();

    let mut insights = match scenario {
        SimulationScenario::EnterpriseSales => MeetingInsights {
            title: scenario.title().to_string(),
            language,
            executive_summary: "Aligned with Acme Corp on a 40-seat Enterprise pilot starting Tuesday. Confirmed local-first privacy, OS keychain credential isolation, OpenRouter model switching, and Tier 1 Edge Telemetry ahead of Friday security sign-off.".to_string(),
            key_decisions: vec![
                "Evaluate 40-seat Enterprise tier with SSO and Level 1 Edge Telemetry".to_string(),
                "Keep all raw audio and transcripts local while storing API tokens exclusively in the OS keychain".to_string(),
                "Target Tuesday pilot kickoff pending Friday security sign-off".to_string(),
            ],
            action_items: vec![
                ActionItem {
                    task: "Send Enterprise pricing breakdown and security architecture packet".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Today".to_string()),
                    priority: ActionPriority::High,
                },
                ActionItem {
                    task: "Share OS keychain audit summary for compliance review".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Thursday".to_string()),
                    priority: ActionPriority::High,
                },
                ActionItem {
                    task: "Confirm pilot seat list and complete security sign-off".to_string(),
                    owner: ActionOwner::Other,
                    due_hint: Some("Friday".to_string()),
                    priority: ActionPriority::Medium,
                },
            ],
            follow_up_suggestions: vec![
                FollowUpSuggestion {
                    kind: SuggestionType::EmailDraft,
                    title: "Pilot pricing & security follow-up".to_string(),
                    suggested_content: "Hi team, attached is our Enterprise pricing breakdown, security architecture overview, and OS keychain credential audit note ahead of Friday's review.".to_string(),
                },
                FollowUpSuggestion {
                    kind: SuggestionType::RiskAlert,
                    title: "Friday security sign-off gate".to_string(),
                    suggested_content: "Tuesday pilot launch depends on completing security sign-off by Friday afternoon.".to_string(),
                },
            ],
            open_questions: vec![
                "Does Acme Corp prefer local Ollama inference or OpenRouter enterprise endpoints for the pilot?".to_string(),
            ],
            ..Default::default()
        },
        SimulationScenario::ProductSprint => MeetingInsights {
            title: scenario.title().to_string(),
            language,
            executive_summary: "Reviewed Helpy v0.3 release readiness across dual-channel diarization, OS keychain token isolation, OpenRouter preset fallback, and PII-free Team Admin Edge Telemetry ahead of Friday's beta milestone.".to_string(),
            key_decisions: vec![
                "Auto-seed a local Demo Markdown Vault connector when no connectors exist".to_string(),
                "Enforce Tier 1 Edge Telemetry aggregation with zero raw transcripts synced".to_string(),
            ],
            action_items: vec![
                ActionItem {
                    task: "Finalize pricing tier badges and security checklist verification".to_string(),
                    owner: ActionOwner::Me,
                    due_hint: Some("Today".to_string()),
                    priority: ActionPriority::High,
                },
                ActionItem {
                    task: "Complete v0.3 release notes and packaging notarization check".to_string(),
                    owner: ActionOwner::Other,
                    due_hint: Some("Friday".to_string()),
                    priority: ActionPriority::Medium,
                },
            ],
            follow_up_suggestions: vec![
                FollowUpSuggestion {
                    kind: SuggestionType::ChatMessage,
                    title: "Sprint beta readiness update".to_string(),
                    suggested_content: "v0.3 demo pipeline, OpenRouter preset, and Team Admin Edge Telemetry verified green; remaining gate is Friday notarization.".to_string(),
                },
                FollowUpSuggestion {
                    kind: SuggestionType::RiskAlert,
                    title: "Notarization timeline dependency".to_string(),
                    suggested_content: "Friday beta release requires completing macOS packaging notarization.".to_string(),
                },
            ],
            open_questions: vec![
                "Which default tracker keywords should be pre-pinned in the Team Admin view?".to_string(),
            ],
            ..Default::default()
        },
    };

    if !trimmed_notes.is_empty() {
        insights.executive_summary = format!(
            "Host priority notes: {trimmed_notes} — {}",
            insights.executive_summary
        );
    }

    validate_insights(&insights)?;
    Ok(insights)
}

/// Executes a full instant simulated meeting (`IDLE -> RECORDING -> FINALIZING_TRANSCRIPT -> GENERATING_INSIGHTS -> READY_FOR_REVIEW`).
pub fn run_instant_simulation(
    repo: &MeetingRepository,
    scenario: SimulationScenario,
    manual_notes: Option<&str>,
) -> HelpyResult<MeetingDetail> {
    let duration_secs = scenario.duration_seconds();
    let end_ts = Utc::now().timestamp();
    let start_ts = end_ts - duration_secs;
    let meeting_id = format!("mtg-sim-{}", Uuid::new_v4());

    repo.create_meeting(&meeting_id, Some(scenario.title()), start_ts)?;
    if let Some(notes) = manual_notes.map(str::trim).filter(|s| !s.is_empty()) {
        repo.update_manual_notes(&meeting_id, notes)?;
    }

    repo.transition_meeting_status(&meeting_id, MeetingStatus::Recording)?;
    for turn in scripted_turns(scenario) {
        repo.append_transcript_segment(
            &meeting_id,
            turn.speaker,
            turn.start_ms,
            turn.end_ms,
            turn.text,
        )?;
    }

    repo.transition_meeting_status(&meeting_id, MeetingStatus::FinalizingTranscript)?;
    repo.update_meeting_timestamps(&meeting_id, start_ts, Some(end_ts))?;
    repo.transition_meeting_status(&meeting_id, MeetingStatus::GeneratingInsights)?;

    let latest = repo.get_meeting(&meeting_id)?;
    let insights =
        build_simulated_insights(scenario, &latest.manual_notes, Some(MeetingLanguage::En))?;
    let insights_json = serde_json::to_string(&insights).map_err(|err| {
        HelpyError::Validation(format!("failed to serialize simulated insights: {err}"))
    })?;

    repo.set_insights_json(&meeting_id, &insights_json)?;
    repo.sync_meeting_fts(&meeting_id)?;
    repo.transition_meeting_status(&meeting_id, MeetingStatus::ReadyForReview)?;

    load_meeting_detail(repo, &meeting_id)
}

/// Starts an accelerated live replay (~5.5 seconds) in a background thread and returns the
/// immediately created `RECORDING` meeting.
pub fn start_live_simulation(
    repo: &MeetingRepository,
    active_recording: &Arc<Mutex<Option<ActiveRecordingHandle>>>,
    active_simulation: &Arc<AtomicBool>,
    app_handle: Option<AppHandle>,
    scenario: SimulationScenario,
    manual_notes: Option<&str>,
) -> HelpyResult<MeetingDetail> {
    {
        let guard = active_recording
            .lock()
            .map_err(|_| HelpyError::Inference("active recording lock poisoned".to_string()))?;
        if let Some(existing) = guard.as_ref() {
            return Err(HelpyError::Validation(format!(
                "meeting '{}' is already recording",
                existing.meeting_id
            )));
        }
    }

    if active_simulation
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(HelpyError::Validation(
            "a simulated meeting replay is already running".to_string(),
        ));
    }

    let flag_guard = SimulationFlagGuard(Arc::clone(active_simulation));
    let meeting_id = format!("mtg-sim-{}", Uuid::new_v4());
    let now = Utc::now().timestamp();

    repo.create_meeting(&meeting_id, Some(scenario.title()), now)?;
    if let Some(notes) = manual_notes.map(str::trim).filter(|s| !s.is_empty()) {
        repo.update_manual_notes(&meeting_id, notes)?;
    }
    let recording_meeting =
        repo.transition_meeting_status(&meeting_id, MeetingStatus::Recording)?;
    emit_sim_event(
        app_handle.as_ref(),
        EVENT_MEETING_STATE_CHANGED,
        &recording_meeting,
    );

    let detail = load_meeting_detail(repo, &meeting_id)?;
    let thread_repo = repo.clone();
    let thread_meeting_id = meeting_id.clone();

    thread::Builder::new()
        .name("helpy-sim-replay".to_string())
        .spawn(move || {
            let _flag_guard = flag_guard;
            if let Err(err) = execute_live_replay(
                &thread_repo,
                app_handle.as_ref(),
                &thread_meeting_id,
                scenario,
            ) {
                tracing::warn!(
                    meeting_id = %thread_meeting_id,
                    "live simulated replay failed: {err}"
                );
                let _ = thread_repo.fail_meeting(&thread_meeting_id, &err.to_string());
                if let Ok(failed) = thread_repo.get_meeting(&thread_meeting_id) {
                    emit_sim_event(
                        app_handle.as_ref(),
                        EVENT_MEETING_STATE_CHANGED,
                        &failed,
                    );
                }
            }
        })
        .map_err(|err| {
            HelpyError::Inference(format!("failed to spawn live simulation thread: {err}"))
        })?;

    Ok(detail)
}

fn execute_live_replay(
    repo: &MeetingRepository,
    app_handle: Option<&AppHandle>,
    meeting_id: &str,
    scenario: SimulationScenario,
) -> HelpyResult<()> {
    let turns = scripted_turns(scenario);
    let step_ms = (LIVE_REPLAY_TOTAL_MS / (turns.len() as u64).max(1)).max(100);
    let first_half_ms = step_ms / 2;
    let second_half_ms = step_ms.saturating_sub(first_half_ms);

    for turn in turns {
        let levels = match turn.speaker {
            Speaker::Me => AudioLevels {
                mic_rms: 0.34,
                system_rms: 0.03,
            },
            Speaker::Others => AudioLevels {
                mic_rms: 0.03,
                system_rms: 0.31,
            },
        };
        emit_sim_event(app_handle, EVENT_AUDIO_LEVELS, &levels);
        thread::sleep(Duration::from_millis(first_half_ms));

        let persisted = repo.append_transcript_segment(
            meeting_id,
            turn.speaker,
            turn.start_ms,
            turn.end_ms,
            turn.text,
        )?;
        emit_sim_event(app_handle, EVENT_TRANSCRIPT_SEGMENT, &persisted);
        thread::sleep(Duration::from_millis(second_half_ms));
    }

    emit_sim_event(app_handle, EVENT_AUDIO_LEVELS, &AudioLevels::default());

    let _finalizing =
        repo.transition_meeting_status(meeting_id, MeetingStatus::FinalizingTranscript)?;
    let end_ts = Utc::now().timestamp();
    let start_ts = end_ts - scenario.duration_seconds();
    let updated_finalizing = repo.update_meeting_timestamps(meeting_id, start_ts, Some(end_ts))?;
    emit_sim_event(
        app_handle,
        EVENT_MEETING_STATE_CHANGED,
        &updated_finalizing,
    );

    let generating =
        repo.transition_meeting_status(meeting_id, MeetingStatus::GeneratingInsights)?;
    emit_sim_event(app_handle, EVENT_MEETING_STATE_CHANGED, &generating);
    thread::sleep(Duration::from_millis(200));

    // Re-read the latest manual notes from SQLite in case the user typed notes during live replay.
    let latest = repo.get_meeting(meeting_id)?;
    let insights =
        build_simulated_insights(scenario, &latest.manual_notes, Some(MeetingLanguage::En))?;
    let insights_json = serde_json::to_string(&insights).map_err(|err| {
        HelpyError::Validation(format!("failed to serialize simulated insights: {err}"))
    })?;

    repo.set_insights_json(meeting_id, &insights_json)?;
    repo.sync_meeting_fts(meeting_id)?;
    let ready = repo.transition_meeting_status(meeting_id, MeetingStatus::ReadyForReview)?;
    emit_sim_event(app_handle, EVENT_MEETING_STATE_CHANGED, &ready);

    Ok(())
}

/// Builds a PII-free Team Admin Edge Telemetry overview combining Seat 1's live workspace
/// metrics with 3 anonymized peer benchmarks.
pub fn build_team_admin_overview(
    repo: &MeetingRepository,
    session: Option<&AuthSession>,
    tracker_keywords: &[String],
) -> HelpyResult<TeamAdminOverview> {
    let user_analytics = compute_workspace_analytics(repo, tracker_keywords)?;
    let user_tracker_counts: Vec<TrackerKeywordCount> = user_analytics
        .tracker_hits
        .iter()
        .map(|hit| TrackerKeywordCount {
            keyword: hit.keyword.clone(),
            match_count: hit.match_count,
        })
        .collect();

    let (organization, plan, seat_1_label) = match session {
        Some(active) => (
            active.organization.clone(),
            active.plan,
            format!("{} (You)", active.display_name),
        ),
        None => (
            "Local Workspace".to_string(),
            AccountPlan::Starter,
            "Workspace Owner (You)".to_string(),
        ),
    };

    let seat_1 = TeamMemberTelemetry {
        seat_id: "seat-1".to_string(),
        role_label: seat_1_label,
        is_current_user: true,
        total_meetings: user_analytics.total_meetings,
        total_call_minutes: user_analytics.total_call_minutes,
        avg_talk_to_listen_ratio: user_analytics.avg_talk_to_listen_ratio,
        action_completion_rate: user_analytics.action_completion_rate,
        avg_speed_to_follow_up_seconds: user_analytics.avg_speed_to_follow_up_seconds,
        total_dispatches_sent: user_analytics.total_dispatches_sent,
        tracker_keyword_counts: user_tracker_counts,
    };

    let peer_benchmarks = vec![
        build_peer_benchmark(
            "seat-2",
            "Enterprise Account Exec",
            14,
            342.5,
            0.46,
            0.89,
            Some(95.0),
            12,
            tracker_keywords,
            4,
        ),
        build_peer_benchmark(
            "seat-3",
            "Solutions Architect",
            11,
            278.0,
            0.52,
            0.93,
            Some(140.0),
            10,
            tracker_keywords,
            3,
        ),
        build_peer_benchmark(
            "seat-4",
            "Customer Success Lead",
            18,
            415.0,
            0.39,
            0.95,
            Some(72.0),
            16,
            tracker_keywords,
            5,
        ),
    ];

    let mut members = Vec::with_capacity(4);
    members.push(seat_1);
    members.extend(peer_benchmarks);

    let team_total_meetings: usize = members.iter().map(|m| m.total_meetings).sum();
    let team_total_call_minutes: f64 = members.iter().map(|m| m.total_call_minutes).sum();

    let active_members: Vec<&TeamMemberTelemetry> =
        members.iter().filter(|m| m.total_meetings > 0).collect();
    let team_avg_talk_to_listen_ratio = if active_members.is_empty() {
        0.0
    } else {
        active_members
            .iter()
            .map(|m| m.avg_talk_to_listen_ratio)
            .sum::<f64>()
            / active_members.len() as f64
    };
    let team_action_completion_rate = if active_members.is_empty() {
        0.0
    } else {
        active_members
            .iter()
            .map(|m| m.action_completion_rate)
            .sum::<f64>()
            / active_members.len() as f64
    };

    let follow_up_values: Vec<f64> = members
        .iter()
        .filter_map(|m| m.avg_speed_to_follow_up_seconds)
        .collect();
    let team_avg_speed_to_follow_up_seconds = if follow_up_values.is_empty() {
        None
    } else {
        Some(follow_up_values.iter().sum::<f64>() / follow_up_values.len() as f64)
    };

    let mut team_tracker_hits: Vec<TrackerKeywordCount> = tracker_keywords
        .iter()
        .map(|kw| kw.trim())
        .filter(|kw| !kw.is_empty())
        .map(|kw| {
            let total_matches: usize = members
                .iter()
                .flat_map(|m| m.tracker_keyword_counts.iter())
                .filter(|hit| hit.keyword.eq_ignore_ascii_case(kw))
                .map(|hit| hit.match_count)
                .sum();
            TrackerKeywordCount {
                keyword: kw.to_string(),
                match_count: total_matches,
            }
        })
        .collect();

    // Ensure consistent ordering when duplicate-case keywords exist by deduplicating cleanly.
    team_tracker_hits.dedup_by(|a, b| a.keyword.eq_ignore_ascii_case(&b.keyword));

    Ok(TeamAdminOverview {
        organization,
        plan,
        privacy_tier: EDGE_TELEMETRY_PRIVACY_TIER.to_string(),
        team_total_meetings,
        team_total_call_minutes,
        team_avg_talk_to_listen_ratio,
        team_action_completion_rate,
        team_avg_speed_to_follow_up_seconds,
        team_tracker_hits,
        members,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_peer_benchmark(
    seat_id: &str,
    role_label: &str,
    total_meetings: usize,
    total_call_minutes: f64,
    avg_talk_to_listen_ratio: f64,
    action_completion_rate: f64,
    avg_speed_to_follow_up_seconds: Option<f64>,
    total_dispatches_sent: usize,
    tracker_keywords: &[String],
    base_tracker_weight: usize,
) -> TeamMemberTelemetry {
    let tracker_keyword_counts = tracker_keywords
        .iter()
        .map(|kw| kw.trim())
        .filter(|kw| !kw.is_empty())
        .enumerate()
        .map(|(idx, kw)| {
            let multiplier = match kw.to_ascii_lowercase().as_str() {
                "pricing" | "security" => 2,
                "timeline" | "competitor" => 1,
                _ => 1,
            };
            TrackerKeywordCount {
                keyword: kw.to_string(),
                match_count: (base_tracker_weight + (idx % 3)) * multiplier,
            }
        })
        .collect();

    TeamMemberTelemetry {
        seat_id: seat_id.to_string(),
        role_label: role_label.to_string(),
        is_current_user: false,
        total_meetings,
        total_call_minutes,
        avg_talk_to_listen_ratio,
        action_completion_rate,
        avg_speed_to_follow_up_seconds,
        total_dispatches_sent,
        tracker_keyword_counts,
    }
}

fn emit_sim_event<T: Serialize>(app_handle: Option<&AppHandle>, event: &str, payload: &T) {
    if let Some(app) = app_handle {
        let _ = app.emit(event, payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{AccountRole, LocalAuthProvider, AuthProvider, SignInRequest};
    use crate::db::Database;
    use crate::secrets::InMemorySecretStore;

    #[test]
    fn v03_p1_simulator_produces_two_minute_dual_speaker_meeting_and_validated_insights() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        let notes = "Check 40-seat discount cap and SOC2 packet deadline";
        let detail =
            run_instant_simulation(&repo, SimulationScenario::EnterpriseSales, Some(notes))
                .unwrap();

        assert_eq!(detail.meeting.status, MeetingStatus::ReadyForReview);
        let ended_at = detail.meeting.ended_at.expect("ended_at must be set");
        let duration_secs = ended_at - detail.meeting.started_at;
        assert!(
            duration_secs >= 120,
            "expected simulated call >= 120s, got {duration_secs}s"
        );

        let has_me = detail.segments.iter().any(|s| s.speaker == Speaker::Me);
        let has_others = detail.segments.iter().any(|s| s.speaker == Speaker::Others);
        assert!(has_me && has_others, "expected dual-speaker segments");

        let max_end_ms = detail.segments.iter().map(|s| s.end_ms).max().unwrap_or(0);
        assert!(
            max_end_ms >= 120_000,
            "expected transcript timeline >= 120_000ms, got {max_end_ms}"
        );

        let raw_insights = detail
            .meeting
            .insights_json
            .as_deref()
            .expect("insights_json must be persisted");
        let parsed: MeetingInsights = serde_json::from_str(raw_insights).unwrap();
        validate_insights(&parsed).unwrap();
        assert!(
            parsed.executive_summary.starts_with("Host priority notes: Check 40-seat discount cap"),
            "manual notes must be prioritized at top of executive_summary"
        );

        // Also validate product_sprint scenario duration & insights
        let sprint_detail =
            run_instant_simulation(&repo, SimulationScenario::ProductSprint, None).unwrap();
        assert_eq!(sprint_detail.meeting.status, MeetingStatus::ReadyForReview);
        assert!(
            sprint_detail.meeting.ended_at.unwrap() - sprint_detail.meeting.started_at >= 120
        );
        let sprint_insights: MeetingInsights =
            serde_json::from_str(sprint_detail.meeting.insights_json.as_deref().unwrap()).unwrap();
        validate_insights(&sprint_insights).unwrap();
    }

    #[test]
    fn v03_p1_team_admin_overview_aggregates_live_user_and_excludes_pii() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();
        let secrets = InMemorySecretStore::new();
        let auth = LocalAuthProvider::new();

        let session = auth
            .sign_in(
                &SignInRequest {
                    mode: "demo_admin".to_string(),
                    email: None,
                    password: None,
                    license_key: None,
                    sso_domain: None,
                    display_name: None,
                },
                &repo,
                &secrets,
            )
            .unwrap();
        assert_eq!(session.role, AccountRole::Admin);

        let secret_note = "Confidential contact: Alice Private <alice@secret-client.invalid>";
        let detail = run_instant_simulation(
            &repo,
            SimulationScenario::EnterpriseSales,
            Some(secret_note),
        )
        .unwrap();

        let trackers = vec![
            "pricing".to_string(),
            "competitor".to_string(),
            "timeline".to_string(),
            "security".to_string(),
            "keychain".to_string(),
            "OpenRouter".to_string(),
        ];

        let overview = build_team_admin_overview(&repo, Some(&session), &trackers).unwrap();
        assert_eq!(overview.organization, "Acme Corp");
        assert_eq!(overview.plan, AccountPlan::Enterprise);
        assert_eq!(overview.privacy_tier, EDGE_TELEMETRY_PRIVACY_TIER);
        assert_eq!(overview.members.len(), 4);

        let current_seat = overview
            .members
            .iter()
            .find(|m| m.is_current_user)
            .expect("Seat 1 current user missing");
        assert_eq!(current_seat.total_meetings, 1);
        assert!(current_seat.total_call_minutes >= 2.0);

        for expected_role in [
            "Enterprise Account Exec",
            "Solutions Architect",
            "Customer Success Lead",
        ] {
            assert!(
                overview
                    .members
                    .iter()
                    .any(|m| !m.is_current_user && m.role_label == expected_role),
                "missing peer role {expected_role}"
            );
        }

        assert_eq!(overview.team_total_meetings, 1 + 14 + 11 + 18);
        assert!(overview
            .team_tracker_hits
            .iter()
            .all(|h| h.match_count > 0));

        let serialized = serde_json::to_string(&overview).unwrap();
        assert!(!serialized.contains("Alice Private"));
        assert!(!serialized.contains("alice@secret-client.invalid"));
        assert!(!serialized.contains(&detail.meeting.id));
        assert!(!serialized.contains("Thanks for joining today"));
        assert!(!serialized.contains("Acme Corp Enterprise Pilot"));
    }
}
