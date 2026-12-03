use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{HelpyError, HelpyResult};

/// Lifecycle state of a meeting session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MeetingStatus {
    Idle,
    Recording,
    FinalizingTranscript,
    GeneratingInsights,
    ReadyForReview,
    Dispatching,
    Completed,
    Failed,
}

impl MeetingStatus {
    /// Returns the exact uppercase database representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::Recording => "RECORDING",
            Self::FinalizingTranscript => "FINALIZING_TRANSCRIPT",
            Self::GeneratingInsights => "GENERATING_INSIGHTS",
            Self::ReadyForReview => "READY_FOR_REVIEW",
            Self::Dispatching => "DISPATCHING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
        }
    }

    /// Returns true if this state represents an active in-flight stage that can fail.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Recording
                | Self::FinalizingTranscript
                | Self::GeneratingInsights
                | Self::ReadyForReview
                | Self::Dispatching
        )
    }

    /// Returns true if this state should be marked FAILED on unexpected restart.
    pub fn is_interrupted_on_startup(self) -> bool {
        matches!(
            self,
            Self::Recording
                | Self::FinalizingTranscript
                | Self::GeneratingInsights
                | Self::Dispatching
        )
    }
}

impl fmt::Display for MeetingStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for MeetingStatus {
    type Err = HelpyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "IDLE" => Ok(Self::Idle),
            "RECORDING" => Ok(Self::Recording),
            "FINALIZING_TRANSCRIPT" => Ok(Self::FinalizingTranscript),
            "GENERATING_INSIGHTS" => Ok(Self::GeneratingInsights),
            "READY_FOR_REVIEW" => Ok(Self::ReadyForReview),
            "DISPATCHING" => Ok(Self::Dispatching),
            "COMPLETED" => Ok(Self::Completed),
            "FAILED" => Ok(Self::Failed),
            other => Err(HelpyError::Validation(format!(
                "unknown meeting status: {other}"
            ))),
        }
    }
}

/// Speaker attribution channel for dual-stream audio capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    Me,
    Others,
}

impl Speaker {
    /// Returns the database string representation (`"me"` or `"others"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Me => "me",
            Self::Others => "others",
        }
    }
}

impl fmt::Display for Speaker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Speaker {
    type Err = HelpyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "me" => Ok(Self::Me),
            "others" => Ok(Self::Others),
            other => Err(HelpyError::Validation(format!("unknown speaker: {other}"))),
        }
    }
}

/// Delivery attempt status for connector dispatch logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DispatchStatus {
    Pending,
    Sent,
    Failed,
}

impl DispatchStatus {
    /// Returns the exact uppercase database string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Sent => "SENT",
            Self::Failed => "FAILED",
        }
    }
}

impl fmt::Display for DispatchStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DispatchStatus {
    type Err = HelpyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "PENDING" => Ok(Self::Pending),
            "SENT" => Ok(Self::Sent),
            "FAILED" => Ok(Self::Failed),
            other => Err(HelpyError::Validation(format!(
                "unknown dispatch status: {other}"
            ))),
        }
    }
}

/// Enforces valid lifecycle transitions and failure recovery for a meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingStateMachine {
    status: MeetingStatus,
    last_valid_status: Option<MeetingStatus>,
    last_error: Option<String>,
}

impl Default for MeetingStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl MeetingStateMachine {
    /// Creates a new state machine starting in `IDLE`.
    pub fn new() -> Self {
        Self {
            status: MeetingStatus::Idle,
            last_valid_status: None,
            last_error: None,
        }
    }

    /// Reconstructs a state machine from persisted database columns.
    pub fn from_parts(
        status: MeetingStatus,
        last_valid_status: Option<MeetingStatus>,
        last_error: Option<String>,
    ) -> HelpyResult<Self> {
        if status == MeetingStatus::Failed {
            match last_valid_status {
                Some(prev) if prev.is_active() => {}
                Some(prev) => {
                    return Err(HelpyError::Validation(format!(
                        "invalid last_valid_status for FAILED meeting: {prev}"
                    )));
                }
                None => {
                    return Err(HelpyError::Validation(
                        "FAILED meeting must record last_valid_status".to_string(),
                    ));
                }
            }
        }
        Ok(Self {
            status,
            last_valid_status,
            last_error,
        })
    }

    pub fn status(&self) -> MeetingStatus {
        self.status
    }

    pub fn last_valid_status(&self) -> Option<MeetingStatus> {
        self.last_valid_status
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Returns whether a direct transition from `from` to `to` is valid.
    pub fn can_transition(from: MeetingStatus, to: MeetingStatus) -> bool {
        match (from, to) {
            (MeetingStatus::Idle, MeetingStatus::Recording) => true,
            (MeetingStatus::Recording, MeetingStatus::FinalizingTranscript) => true,
            (MeetingStatus::FinalizingTranscript, MeetingStatus::GeneratingInsights) => true,
            (MeetingStatus::GeneratingInsights, MeetingStatus::ReadyForReview) => true,
            (MeetingStatus::ReadyForReview, MeetingStatus::ReadyForReview) => true,
            (MeetingStatus::ReadyForReview, MeetingStatus::Dispatching) => true,
            (MeetingStatus::Dispatching, MeetingStatus::Completed) => true,
            (MeetingStatus::Completed, MeetingStatus::Dispatching) => true,
            (state, MeetingStatus::Failed) if state.is_active() => true,
            _ => false,
        }
    }

    /// Advances the state machine to `next` if the transition is permitted.
    pub fn transition_to(&mut self, next: MeetingStatus) -> HelpyResult<MeetingStatus> {
        if next == MeetingStatus::Failed {
            return self.fail("transitioned to FAILED");
        }
        if !Self::can_transition(self.status, next) {
            return Err(HelpyError::InvalidTransition {
                from: self.status.to_string(),
                to: next.to_string(),
            });
        }
        self.status = next;
        self.last_valid_status = None;
        self.last_error = None;
        Ok(self.status)
    }

    /// Moves an active state into `FAILED`, preserving `last_valid_status` and `last_error`.
    pub fn fail(&mut self, error: impl Into<String>) -> HelpyResult<MeetingStatus> {
        if !self.status.is_active() {
            return Err(HelpyError::InvalidTransition {
                from: self.status.to_string(),
                to: MeetingStatus::Failed.to_string(),
            });
        }
        let error_msg = error.into();
        if error_msg.trim().is_empty() {
            return Err(HelpyError::Validation(
                "failure error message cannot be empty".to_string(),
            ));
        }
        self.last_valid_status = Some(self.status);
        self.last_error = Some(error_msg);
        self.status = MeetingStatus::Failed;
        Ok(self.status)
    }

    /// Retries a `FAILED` meeting by restoring its recorded `last_valid_status`.
    pub fn retry(&mut self) -> HelpyResult<MeetingStatus> {
        if self.status != MeetingStatus::Failed {
            return Err(HelpyError::InvalidTransition {
                from: self.status.to_string(),
                to: "retry target".to_string(),
            });
        }
        let target = self.last_valid_status.ok_or_else(|| {
            HelpyError::Validation("cannot retry FAILED meeting without last_valid_status".into())
        })?;
        if !target.is_active() {
            return Err(HelpyError::InvalidTransition {
                from: self.status.to_string(),
                to: target.to_string(),
            });
        }
        self.status = target;
        self.last_valid_status = None;
        self.last_error = None;
        Ok(self.status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase1_valid_state_transitions_end_to_end() {
        let mut sm = MeetingStateMachine::new();
        assert_eq!(sm.status(), MeetingStatus::Idle);

        assert_eq!(
            sm.transition_to(MeetingStatus::Recording).unwrap(),
            MeetingStatus::Recording
        );
        assert_eq!(
            sm.transition_to(MeetingStatus::FinalizingTranscript)
                .unwrap(),
            MeetingStatus::FinalizingTranscript
        );
        assert_eq!(
            sm.transition_to(MeetingStatus::GeneratingInsights).unwrap(),
            MeetingStatus::GeneratingInsights
        );
        assert_eq!(
            sm.transition_to(MeetingStatus::ReadyForReview).unwrap(),
            MeetingStatus::ReadyForReview
        );
        // No-op review stay is permitted
        assert_eq!(
            sm.transition_to(MeetingStatus::ReadyForReview).unwrap(),
            MeetingStatus::ReadyForReview
        );
        assert_eq!(
            sm.transition_to(MeetingStatus::Dispatching).unwrap(),
            MeetingStatus::Dispatching
        );
        assert_eq!(
            sm.transition_to(MeetingStatus::Completed).unwrap(),
            MeetingStatus::Completed
        );
        // Manual re-dispatch from Completed is permitted
        assert_eq!(
            sm.transition_to(MeetingStatus::Dispatching).unwrap(),
            MeetingStatus::Dispatching
        );
        assert_eq!(
            sm.transition_to(MeetingStatus::Completed).unwrap(),
            MeetingStatus::Completed
        );
    }

    #[test]
    fn phase1_rejects_illegal_state_transitions() {
        let illegal_pairs = [
            (MeetingStatus::Idle, MeetingStatus::Completed),
            (MeetingStatus::Idle, MeetingStatus::GeneratingInsights),
            (MeetingStatus::Idle, MeetingStatus::Failed),
            (MeetingStatus::Recording, MeetingStatus::ReadyForReview),
            (MeetingStatus::Recording, MeetingStatus::Completed),
            (MeetingStatus::Completed, MeetingStatus::Recording),
            (MeetingStatus::Completed, MeetingStatus::Failed),
            (MeetingStatus::Dispatching, MeetingStatus::Recording),
        ];

        for (from, to) in illegal_pairs {
            let mut sm = MeetingStateMachine::from_parts(from, None, None).unwrap();
            let err = sm.transition_to(to).unwrap_err();
            assert!(
                matches!(err, HelpyError::InvalidTransition { .. }),
                "expected InvalidTransition for {from} -> {to}, got {err:?}"
            );
            assert_eq!(sm.status(), from);
        }

        // Cannot retry when not in FAILED state
        let mut idle = MeetingStateMachine::new();
        assert!(matches!(
            idle.retry().unwrap_err(),
            HelpyError::InvalidTransition { .. }
        ));
    }

    #[test]
    fn phase1_failed_preserves_last_valid_status_and_retries() {
        let active_states = [
            MeetingStatus::Recording,
            MeetingStatus::FinalizingTranscript,
            MeetingStatus::GeneratingInsights,
            MeetingStatus::ReadyForReview,
            MeetingStatus::Dispatching,
        ];

        for state in active_states {
            let mut sm = MeetingStateMachine::from_parts(state, None, None).unwrap();
            assert_eq!(sm.fail("boom").unwrap(), MeetingStatus::Failed);
            assert_eq!(sm.status(), MeetingStatus::Failed);
            assert_eq!(sm.last_valid_status(), Some(state));
            assert_eq!(sm.last_error(), Some("boom"));

            // Cannot fail again while already FAILED
            assert!(matches!(
                sm.fail("double boom").unwrap_err(),
                HelpyError::InvalidTransition { .. }
            ));

            // Cannot jump directly out of FAILED via transition_to
            assert!(matches!(
                sm.transition_to(MeetingStatus::Completed).unwrap_err(),
                HelpyError::InvalidTransition { .. }
            ));

            // retry() restores the exact last_valid_status and clears error metadata
            let restored = sm.retry().unwrap();
            assert_eq!(restored, state);
            assert_eq!(sm.status(), state);
            assert_eq!(sm.last_valid_status(), None);
            assert_eq!(sm.last_error(), None);
        }
    }

    #[test]
    fn phase1_enum_wire_strings_match_spec() {
        assert_eq!(
            serde_json::to_string(&MeetingStatus::FinalizingTranscript).unwrap(),
            "\"FINALIZING_TRANSCRIPT\""
        );
        assert_eq!(
            serde_json::to_string(&Speaker::Me).unwrap(),
            "\"me\""
        );
        assert_eq!(
            serde_json::to_string(&Speaker::Others).unwrap(),
            "\"others\""
        );
        assert_eq!(
            serde_json::to_string(&DispatchStatus::Pending).unwrap(),
            "\"PENDING\""
        );
        assert_eq!(
            serde_json::to_string(&DispatchStatus::Sent).unwrap(),
            "\"SENT\""
        );
        assert_eq!(
            serde_json::to_string(&DispatchStatus::Failed).unwrap(),
            "\"FAILED\""
        );
    }
}
