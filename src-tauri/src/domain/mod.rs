pub mod state_machine;

use serde::{Deserialize, Serialize};

pub use state_machine::{DispatchStatus, MeetingStateMachine, MeetingStatus, Speaker};

/// Persistent meeting record stored in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meeting {
    pub id: String,
    pub title: Option<String>,
    pub status: MeetingStatus,
    pub last_valid_status: Option<MeetingStatus>,
    pub last_error: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub manual_notes: String,
    pub insights_json: Option<String>,
    pub created_at: i64,
}

/// Diarized transcript segment belonging to a meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub id: i64,
    pub meeting_id: String,
    pub speaker: Speaker,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// Configured external or local delivery connector (non-secret metadata only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connector {
    pub id: String,
    pub connector_type: String,
    pub name: String,
    pub config_json: String,
    pub enabled: bool,
    pub auto_dispatch: bool,
}

/// Idempotent delivery audit log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchLog {
    pub id: String,
    pub meeting_id: String,
    pub connector_id: String,
    pub idempotency_key: String,
    pub status: DispatchStatus,
    pub error_message: Option<String>,
    pub sent_at: Option<i64>,
}

/// Ranked FTS5 search hit for a meeting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeetingSearchResult {
    pub meeting: Meeting,
    pub snippet: String,
    pub rank: f64,
}
