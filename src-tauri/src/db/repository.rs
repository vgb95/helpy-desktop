use std::str::FromStr;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::db::Database;
use crate::domain::{
    Connector, DispatchLog, DispatchStatus, Meeting, MeetingSearchResult, MeetingStateMachine,
    MeetingStatus, Speaker, TranscriptSegment,
};
use crate::error::{HelpyError, HelpyResult};

const INTERRUPTED_SHUTDOWN_ERROR: &str = "Interrupted by unexpected application shutdown";

/// `app_settings` key holding the JSON array of `SecretStore` key names saved by this workspace.
const SECRET_KEY_REGISTRY_SETTING: &str = "secret_keys_registry";

/// Persisted contact directory entry stored in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedContactRow {
    pub id: String,
    pub display_name: String,
    pub email: String,
    pub organization: Option<String>,
    pub source: String,
    pub updated_at: i64,
}

/// Repository encapsulating all SQLite persistence and FTS5 indexing operations.
#[derive(Clone, Debug)]
pub struct MeetingRepository {
    db: Database,
}

impl MeetingRepository {
    pub fn new(db: &Database) -> Self {
        Self { db: db.clone() }
    }

    /// Creates a new meeting in `IDLE` status and indexes it in `meetings_fts`.
    pub fn create_meeting(
        &self,
        id: &str,
        title: Option<&str>,
        started_at: i64,
    ) -> HelpyResult<Meeting> {
        if id.trim().is_empty() {
            return Err(HelpyError::Validation(
                "meeting id cannot be empty".to_string(),
            ));
        }

        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let created_at = Utc::now().timestamp();

        tx.execute(
            "INSERT INTO meetings (
                id, title, status, last_valid_status, last_error,
                started_at, ended_at, manual_notes, insights_json, created_at
            ) VALUES (?1, ?2, ?3, NULL, NULL, ?4, NULL, '', NULL, ?5)",
            params![
                id,
                title,
                MeetingStatus::Idle.as_str(),
                started_at,
                created_at
            ],
        )?;

        sync_meeting_fts_conn(&tx, id)?;
        let meeting = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(meeting)
    }

    /// Fetches a single meeting by ID.
    pub fn get_meeting(&self, id: &str) -> HelpyResult<Meeting> {
        let conn = self.db.lock_conn()?;
        fetch_meeting_conn(&conn, id)
    }

    /// Lists all meetings ordered newest-first by start time.
    pub fn list_meetings(&self) -> HelpyResult<Vec<Meeting>> {
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, title, status, last_valid_status, last_error,
                    started_at, ended_at, COALESCE(manual_notes, ''), insights_json, created_at
             FROM meetings
             ORDER BY started_at DESC, created_at DESC",
        )?;
        let rows = stmt.query_map([], map_meeting_row)?;
        let mut meetings = Vec::new();
        for row in rows {
            meetings.push(row?);
        }
        Ok(meetings)
    }

    /// Updates a meeting's title and refreshes its FTS5 index entry.
    pub fn update_meeting_title(&self, id: &str, title: Option<&str>) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE meetings SET title = ?1 WHERE id = ?2",
            params![title, id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("meeting {id}")));
        }
        update_meeting_fts_column_conn(&tx, id, "title", title.unwrap_or_default())?;
        let meeting = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(meeting)
    }

    /// Updates a meeting's manual Markdown notes and refreshes its FTS5 index entry.
    pub fn update_manual_notes(&self, id: &str, manual_notes: &str) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE meetings SET manual_notes = ?1 WHERE id = ?2",
            params![manual_notes, id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("meeting {id}")));
        }
        update_meeting_fts_column_conn(&tx, id, "manual_notes", manual_notes)?;
        let meeting = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(meeting)
    }

    /// Validates and persists a lifecycle transition for the given meeting.
    pub fn transition_meeting_status(
        &self,
        id: &str,
        target: MeetingStatus,
    ) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let current = fetch_meeting_conn(&tx, id)?;
        let mut sm = MeetingStateMachine::from_parts(
            current.status,
            current.last_valid_status,
            current.last_error.clone(),
        )?;
        let next_status = sm.transition_to(target)?;

        let ended_at = if matches!(
            (current.status, next_status),
            (
                MeetingStatus::Recording,
                MeetingStatus::FinalizingTranscript
            ) | (_, MeetingStatus::Completed)
        ) {
            Some(current.ended_at.unwrap_or_else(|| Utc::now().timestamp()))
        } else {
            current.ended_at
        };

        tx.execute(
            "UPDATE meetings
             SET status = ?1,
                 last_valid_status = ?2,
                 last_error = ?3,
                 ended_at = ?4
             WHERE id = ?5",
            params![
                sm.status().as_str(),
                sm.last_valid_status().map(|s| s.as_str()),
                sm.last_error(),
                ended_at,
                id
            ],
        )?;
        let updated = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Prepares an existing solo note (`IDLE`, `READY_FOR_REVIEW`, or `COMPLETED`) to start voice dictation (`IDLE`).
    pub fn begin_note_dictation(&self, id: &str) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let current = fetch_meeting_conn(&tx, id)?;
        if current.status == MeetingStatus::Recording {
            return Err(HelpyError::Validation(format!(
                "note '{id}' is already recording dictation"
            )));
        }
        tx.execute(
            "UPDATE meetings
             SET status = ?1,
                 last_valid_status = NULL,
                 last_error = NULL
             WHERE id = ?2",
            params![MeetingStatus::Idle.as_str(), id],
        )?;
        let updated = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Ends voice dictation on a solo note cleanly, restoring `IDLE` or `READY_FOR_REVIEW` without forcing AI pipeline transitions.
    pub fn finish_note_dictation(
        &self,
        id: &str,
        restore_status: MeetingStatus,
    ) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let current = fetch_meeting_conn(&tx, id)?;
        if !matches!(
            current.status,
            MeetingStatus::Recording | MeetingStatus::FinalizingTranscript
        ) {
            return Err(HelpyError::InvalidTransition {
                from: current.status.to_string(),
                to: restore_status.to_string(),
            });
        }
        tx.execute(
            "UPDATE meetings
             SET status = ?1,
                 last_valid_status = NULL,
                 last_error = NULL
             WHERE id = ?2",
            params![restore_status.as_str(), id],
        )?;
        let updated = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Transitions an active meeting to `FAILED`, recording `last_valid_status` and `last_error`.
    pub fn fail_meeting(&self, id: &str, error_message: &str) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let current = fetch_meeting_conn(&tx, id)?;
        let mut sm = MeetingStateMachine::from_parts(
            current.status,
            current.last_valid_status,
            current.last_error.clone(),
        )?;
        sm.fail(error_message)?;

        tx.execute(
            "UPDATE meetings
             SET status = ?1,
                 last_valid_status = ?2,
                 last_error = ?3
             WHERE id = ?4",
            params![
                sm.status().as_str(),
                sm.last_valid_status().map(|s| s.as_str()),
                sm.last_error(),
                id
            ],
        )?;
        let updated = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Retries a `FAILED` meeting by restoring its recorded `last_valid_status`.
    pub fn retry_meeting(&self, id: &str) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let current = fetch_meeting_conn(&tx, id)?;
        let mut sm = MeetingStateMachine::from_parts(
            current.status,
            current.last_valid_status,
            current.last_error.clone(),
        )?;
        sm.retry()?;

        tx.execute(
            "UPDATE meetings
             SET status = ?1,
                 last_valid_status = NULL,
                 last_error = NULL
             WHERE id = ?2",
            params![sm.status().as_str(), id],
        )?;
        let updated = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Stores validated structured insights JSON and refreshes the FTS5 index.
    pub fn set_insights_json(&self, id: &str, insights_json: &str) -> HelpyResult<Meeting> {
        serde_json::from_str::<Value>(insights_json)
            .map_err(|e| HelpyError::Validation(format!("invalid insights JSON: {e}")))?;

        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE meetings SET insights_json = ?1 WHERE id = ?2",
            params![insights_json, id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("meeting {id}")));
        }
        update_meeting_fts_column_conn(
            &tx,
            id,
            "insights_text",
            &extract_insights_searchable_text(insights_json),
        )?;
        let updated = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Deletes a meeting, its FTS5 entry, project mapping, and cascading segments/dispatch logs.
    pub fn delete_meeting(&self, id: &str) -> HelpyResult<()> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM meetings_fts WHERE meeting_id = ?1", params![id])?;
        let project_key = format!("meeting_project:{id}");
        tx.execute("DELETE FROM app_settings WHERE key = ?1", params![project_key])?;
        let changed = tx.execute("DELETE FROM meetings WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("meeting {id}")));
        }
        tx.commit()?;
        Ok(())
    }

    /// Deletes a single transcript segment from a meeting and refreshes its FTS5 index.
    pub fn delete_transcript_segment(
        &self,
        meeting_id: &str,
        segment_id: i64,
    ) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "DELETE FROM transcript_segments WHERE id = ?1 AND meeting_id = ?2",
            params![segment_id, meeting_id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!(
                "transcript_segment {segment_id} for meeting {meeting_id}"
            )));
        }
        sync_meeting_fts_conn(&tx, meeting_id)?;
        let updated = fetch_meeting_conn(&tx, meeting_id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Deletes all transcript segments belonging to a meeting and refreshes FTS5.
    pub fn clear_transcript(&self, meeting_id: &str) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let _ = fetch_meeting_conn(&tx, meeting_id)?;
        tx.execute(
            "DELETE FROM transcript_segments WHERE meeting_id = ?1",
            params![meeting_id],
        )?;
        sync_meeting_fts_conn(&tx, meeting_id)?;
        let updated = fetch_meeting_conn(&tx, meeting_id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Clears generated insights/summary for a meeting, resets status to IDLE, and refreshes FTS5.
    pub fn clear_meeting_insights(&self, meeting_id: &str) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE meetings
             SET insights_json = NULL,
                 status = 'IDLE',
                 last_valid_status = NULL,
                 last_error = NULL
             WHERE id = ?1",
            params![meeting_id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("meeting {meeting_id}")));
        }
        let action_checks_key = format!("meeting_action_checks:{meeting_id}");
        tx.execute(
            "DELETE FROM app_settings WHERE key = ?1",
            params![action_checks_key],
        )?;
        sync_meeting_fts_conn(&tx, meeting_id)?;
        let updated = fetch_meeting_conn(&tx, meeting_id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Marks in-flight meetings interrupted by an unexpected shutdown as `FAILED`.
    pub fn recover_interrupted_meetings(&self) -> HelpyResult<Vec<Meeting>> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;

        let interrupted_ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM meetings
                 WHERE status IN (
                     'RECORDING',
                     'FINALIZING_TRANSCRIPT',
                     'GENERATING_INSIGHTS',
                     'DISPATCHING'
                 )
                 ORDER BY started_at ASC, created_at ASC",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row?);
            }
            ids
        };

        let mut recovered = Vec::with_capacity(interrupted_ids.len());
        for id in interrupted_ids {
            let current = fetch_meeting_conn(&tx, &id)?;
            if current.status.is_interrupted_on_startup() {
                let mut sm = MeetingStateMachine::from_parts(
                    current.status,
                    current.last_valid_status,
                    current.last_error.clone(),
                )?;
                sm.fail(INTERRUPTED_SHUTDOWN_ERROR)?;
                tx.execute(
                    "UPDATE meetings
                     SET status = ?1,
                         last_valid_status = ?2,
                         last_error = ?3
                     WHERE id = ?4",
                    params![
                        sm.status().as_str(),
                        sm.last_valid_status().map(|s| s.as_str()),
                        sm.last_error(),
                        id
                    ],
                )?;
                recovered.push(fetch_meeting_conn(&tx, &id)?);
            }
        }

        tx.commit()?;
        Ok(recovered)
    }

    /// Appends a diarized transcript segment to a meeting and updates the FTS5 index.
    pub fn append_transcript_segment(
        &self,
        meeting_id: &str,
        speaker: Speaker,
        start_ms: i64,
        end_ms: i64,
        text: &str,
    ) -> HelpyResult<TranscriptSegment> {
        if start_ms < 0 || end_ms < start_ms {
            return Err(HelpyError::Validation(format!(
                "invalid segment time range: {start_ms}..{end_ms}"
            )));
        }

        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO transcript_segments (meeting_id, speaker, start_ms, end_ms, text)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![meeting_id, speaker.as_str(), start_ms, end_ms, text],
        )?;
        let segment_id = tx.last_insert_rowid();
        // Incremental FTS maintenance: update this meeting's FTS row with only the new
        // segment instead of re-reading, re-joining and re-inserting the whole transcript
        // on every append (the previous O(n^2) SQL path).
        let changed = tx.execute(
            "UPDATE meetings_fts
             SET transcript_text = CASE
                 WHEN COALESCE(transcript_text, '') = '' THEN ?1
                 ELSE transcript_text || char(10) || ?1
             END
             WHERE meeting_id = ?2",
            params![text, meeting_id],
        )?;
        if changed == 0 {
            // Legacy database without an FTS row for this meeting: rebuild once.
            sync_meeting_fts_conn(&tx, meeting_id)?;
        }
        tx.commit()?;

        Ok(TranscriptSegment {
            id: segment_id,
            meeting_id: meeting_id.to_string(),
            speaker,
            start_ms,
            end_ms,
            text: text.to_string(),
        })
    }

    /// Lists transcript segments for a meeting in chronological order.
    pub fn list_transcript_segments(&self, meeting_id: &str) -> HelpyResult<Vec<TranscriptSegment>> {
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, speaker, start_ms, end_ms, text
             FROM transcript_segments
             WHERE meeting_id = ?1
             ORDER BY start_ms ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![meeting_id], map_segment_row)?;
        let mut segments = Vec::new();
        for row in rows {
            segments.push(row?);
        }
        Ok(segments)
    }

    /// Lists only new transcript segments whose `id > after_id` to avoid full re-scans during polling.
    pub fn list_transcript_segments_after(
        &self,
        meeting_id: &str,
        after_id: i64,
    ) -> HelpyResult<Vec<TranscriptSegment>> {
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, speaker, start_ms, end_ms, text
             FROM transcript_segments
             WHERE meeting_id = ?1 AND id > ?2
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![meeting_id, after_id], map_segment_row)?;
        let mut segments = Vec::new();
        for row in rows {
            segments.push(row?);
        }
        Ok(segments)
    }

    /// Lists all transcript segments grouped chronologically across all meetings (bulk analytics query).
    pub fn list_all_transcript_segments(&self) -> HelpyResult<Vec<TranscriptSegment>> {
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, speaker, start_ms, end_ms, text
             FROM transcript_segments
             ORDER BY meeting_id ASC, start_ms ASC, id ASC",
        )?;
        let rows = stmt.query_map([], map_segment_row)?;
        let mut segments = Vec::new();
        for row in rows {
            segments.push(row?);
        }
        Ok(segments)
    }

    /// Rebuilds the FTS5 search index row for a specific meeting.
    pub fn sync_meeting_fts(&self, meeting_id: &str) -> HelpyResult<()> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        sync_meeting_fts_conn(&tx, meeting_id)?;
        tx.commit()?;
        Ok(())
    }

    /// Searches meetings across title, manual notes, insights, and transcript using SQLite FTS5.
    pub fn search_meetings_fts(&self, query: &str) -> HelpyResult<Vec<MeetingSearchResult>> {
        let Some(fts_query) = build_fts5_query(query) else {
            return Ok(Vec::new());
        };

        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT m.id, m.title, m.status, m.last_valid_status, m.last_error,
                    m.started_at, m.ended_at, COALESCE(m.manual_notes, ''), m.insights_json, m.created_at,
                    snippet(meetings_fts, -1, '[', ']', '...', 16) AS match_snippet,
                    bm25(meetings_fts, 2.0, 1.5, 1.2, 1.0) AS rank
             FROM meetings_fts
             JOIN meetings m ON m.id = meetings_fts.meeting_id
             WHERE meetings_fts MATCH ?1
             ORDER BY rank ASC, m.started_at DESC",
        )?;
        let rows = stmt.query_map(params![fts_query], |row| {
            let meeting = map_meeting_row(row)?;
            let snippet: String = row.get(10)?;
            let rank: f64 = row.get(11)?;
            Ok(MeetingSearchResult {
                meeting,
                snippet,
                rank,
            })
        })?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Inserts or updates a connector configuration (non-secret fields only).
    pub fn upsert_connector(&self, connector: &Connector) -> HelpyResult<Connector> {
        if connector.id.trim().is_empty() {
            return Err(HelpyError::Validation(
                "connector id cannot be empty".to_string(),
            ));
        }
        serde_json::from_str::<Value>(&connector.config_json)
            .map_err(|e| HelpyError::Validation(format!("invalid connector config JSON: {e}")))?;

        let conn = self.db.lock_conn()?;
        conn.execute(
            "INSERT INTO connectors (id, type, name, config_json, enabled, auto_dispatch)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                 type = excluded.type,
                 name = excluded.name,
                 config_json = excluded.config_json,
                 enabled = excluded.enabled,
                 auto_dispatch = excluded.auto_dispatch",
            params![
                connector.id,
                connector.connector_type,
                connector.name,
                connector.config_json,
                i64::from(connector.enabled),
                i64::from(connector.auto_dispatch)
            ],
        )?;
        fetch_connector_conn(&conn, &connector.id)
    }

    /// Fetches a connector by ID.
    pub fn get_connector(&self, id: &str) -> HelpyResult<Connector> {
        let conn = self.db.lock_conn()?;
        fetch_connector_conn(&conn, id)
    }

    /// Lists all configured connectors ordered by name.
    pub fn list_connectors(&self) -> HelpyResult<Vec<Connector>> {
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, type, name, config_json, COALESCE(enabled, 1), COALESCE(auto_dispatch, 0)
             FROM connectors
             ORDER BY name ASC, id ASC",
        )?;
        let rows = stmt.query_map([], map_connector_row)?;
        let mut connectors = Vec::new();
        for row in rows {
            connectors.push(row?);
        }
        Ok(connectors)
    }

    /// Deletes a connector by ID.
    pub fn delete_connector(&self, id: &str) -> HelpyResult<()> {
        let conn = self.db.lock_conn()?;
        let changed = conn.execute("DELETE FROM connectors WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("connector {id}")));
        }
        Ok(())
    }

    /// Inserts a `PENDING` dispatch log guarded by a unique `idempotency_key`.
    pub fn insert_pending_dispatch(
        &self,
        id: &str,
        meeting_id: &str,
        connector_id: &str,
        idempotency_key: &str,
    ) -> HelpyResult<DispatchLog> {
        if id.trim().is_empty() || idempotency_key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "dispatch id and idempotency_key cannot be empty".to_string(),
            ));
        }
        let conn = self.db.lock_conn()?;
        conn.execute(
            "INSERT INTO dispatch_logs (
                id, meeting_id, connector_id, idempotency_key, status, error_message, sent_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL)",
            params![
                id,
                meeting_id,
                connector_id,
                idempotency_key,
                DispatchStatus::Pending.as_str()
            ],
        )?;
        fetch_dispatch_log_conn(&conn, id)
    }

    /// Marks a dispatch log entry as `SENT`.
    pub fn mark_dispatch_sent(&self, id: &str, sent_at: i64) -> HelpyResult<DispatchLog> {
        let conn = self.db.lock_conn()?;
        let changed = conn.execute(
            "UPDATE dispatch_logs
             SET status = ?1, error_message = NULL, sent_at = ?2
             WHERE id = ?3",
            params![DispatchStatus::Sent.as_str(), sent_at, id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("dispatch_log {id}")));
        }
        fetch_dispatch_log_conn(&conn, id)
    }

    /// Marks a dispatch log entry as `FAILED` with an error message.
    pub fn mark_dispatch_failed(&self, id: &str, error_message: &str) -> HelpyResult<DispatchLog> {
        let conn = self.db.lock_conn()?;
        let changed = conn.execute(
            "UPDATE dispatch_logs
             SET status = ?1, error_message = ?2
             WHERE id = ?3",
            params![DispatchStatus::Failed.as_str(), error_message, id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("dispatch_log {id}")));
        }
        fetch_dispatch_log_conn(&conn, id)
    }

    /// Resets an existing dispatch log entry back to `PENDING` for forced re-dispatch or retry.
    pub fn reset_dispatch_to_pending(&self, id: &str) -> HelpyResult<DispatchLog> {
        let conn = self.db.lock_conn()?;
        let changed = conn.execute(
            "UPDATE dispatch_logs
             SET status = ?1, error_message = NULL, sent_at = NULL
             WHERE id = ?2",
            params![DispatchStatus::Pending.as_str(), id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("dispatch_log {id}")));
        }
        fetch_dispatch_log_conn(&conn, id)
    }

    /// Looks up a dispatch log by its unique idempotency key.
    pub fn find_dispatch_by_idempotency_key(
        &self,
        idempotency_key: &str,
    ) -> HelpyResult<Option<DispatchLog>> {
        let conn = self.db.lock_conn()?;
        conn.query_row(
            "SELECT id, meeting_id, connector_id, idempotency_key, status, error_message, sent_at
             FROM dispatch_logs
             WHERE idempotency_key = ?1",
            params![idempotency_key],
            map_dispatch_log_row,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Lists dispatch logs for a specific meeting.
    pub fn list_dispatch_logs(&self, meeting_id: &str) -> HelpyResult<Vec<DispatchLog>> {
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, connector_id, idempotency_key, status, error_message, sent_at
             FROM dispatch_logs
             WHERE meeting_id = ?1
             ORDER BY rowid ASC",
        )?;
        let rows = stmt.query_map(params![meeting_id], map_dispatch_log_row)?;
        let mut logs = Vec::new();
        for row in rows {
            logs.push(row?);
        }
        Ok(logs)
    }

    /// Lists all dispatch logs across the workspace (bulk analytics query).
    pub fn list_all_dispatch_logs(&self) -> HelpyResult<Vec<DispatchLog>> {
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, connector_id, idempotency_key, status, error_message, sent_at
             FROM dispatch_logs
             ORDER BY rowid ASC",
        )?;
        let rows = stmt.query_map([], map_dispatch_log_row)?;
        let mut logs = Vec::new();
        for row in rows {
            logs.push(row?);
        }
        Ok(logs)
    }

    /// Reads all `app_settings` entries matching a prefix (bulk analytics query).
    pub fn list_settings_with_prefix(&self, prefix: &str) -> HelpyResult<Vec<(String, String)>> {
        let pattern = format!("{}%", escape_sql_like(prefix));
        let conn = self.db.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT key, value_json
             FROM app_settings
             WHERE key LIKE ?1 ESCAPE '\\'",
        )?;
        let rows = stmt.query_map(params![pattern], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
    }

    /// Reads a non-sensitive JSON setting from `app_settings`.
    pub fn get_setting(&self, key: &str) -> HelpyResult<Option<String>> {
        let conn = self.db.lock_conn()?;
        conn.query_row(
            "SELECT value_json FROM app_settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Stores a non-sensitive JSON setting in `app_settings`.
    pub fn set_setting(&self, key: &str, value_json: &str) -> HelpyResult<()> {
        if key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "setting key cannot be empty".to_string(),
            ));
        }
        serde_json::from_str::<Value>(value_json)
            .map_err(|e| HelpyError::Validation(format!("invalid setting JSON: {e}")))?;

        let conn = self.db.lock_conn()?;
        conn.execute(
            "INSERT INTO app_settings (key, value_json)
             VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![key, value_json],
        )?;
        Ok(())
    }

    /// Deletes a non-sensitive JSON setting from `app_settings` (idempotent when absent).
    pub fn delete_setting(&self, key: &str) -> HelpyResult<()> {
        if key.trim().is_empty() {
            return Err(HelpyError::Validation(
                "setting key cannot be empty".to_string(),
            ));
        }
        let conn = self.db.lock_conn()?;
        conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    /// Preserves a corrupt raw setting value under `app_settings_backup:<key>` before defaults replace it.
    pub fn backup_setting(&self, key: &str, raw: &str) -> HelpyResult<()> {
        let backup_json = serde_json::to_string(raw).map_err(|e| {
            HelpyError::Validation(format!("failed to encode corrupted setting backup: {e}"))
        })?;
        self.set_setting(&format!("app_settings_backup:{key}"), &backup_json)
    }

    /// Registers a `SecretStore` key name so Factory Reset can delete every saved secret,
    /// including user-chosen connector keys that are not in any static list.
    pub fn register_secret_key(&self, key: &str) -> HelpyResult<()> {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Err(HelpyError::Validation(
                "secret key cannot be empty".to_string(),
            ));
        }
        let mut keys = self.registered_secret_keys()?;
        if keys.iter().any(|existing| existing == trimmed) {
            return Ok(());
        }
        keys.push(trimmed.to_string());
        let json = serde_json::to_string(&keys).map_err(|e| {
            HelpyError::Validation(format!("failed to serialize secret key registry: {e}"))
        })?;
        self.set_setting(SECRET_KEY_REGISTRY_SETTING, &json)
    }

    /// Returns every `SecretStore` key name registered through [`Self::register_secret_key`].
    pub fn registered_secret_keys(&self) -> HelpyResult<Vec<String>> {
        match self.get_setting(SECRET_KEY_REGISTRY_SETTING)? {
            Some(raw) => match serde_json::from_str::<Vec<String>>(&raw) {
                Ok(keys) => Ok(keys),
                Err(e) => {
                    tracing::warn!("corrupt secret key registry, ignoring it: {e}");
                    Ok(Vec::new())
                }
            },
            None => Ok(Vec::new()),
        }
    }

    /// Updates `started_at` and `ended_at` timestamps for an existing meeting.
    pub fn update_meeting_timestamps(
        &self,
        id: &str,
        started_at: i64,
        ended_at: Option<i64>,
    ) -> HelpyResult<Meeting> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE meetings SET started_at = ?1, ended_at = ?2 WHERE id = ?3",
            params![started_at, ended_at, id],
        )?;
        if changed == 0 {
            return Err(HelpyError::NotFound(format!("meeting {id}")));
        }
        let updated = fetch_meeting_conn(&tx, id)?;
        tx.commit()?;
        Ok(updated)
    }

    /// Wipes all user meetings, transcript segments, dispatch logs, connectors, settings,
    /// and FTS5 index entries inside a single transaction for Factory Reset / Clean Reinstall.
    pub fn reset_all_data(&self) -> HelpyResult<()> {
        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM dispatch_logs", [])?;
        tx.execute("DELETE FROM transcript_segments", [])?;
        tx.execute("DELETE FROM meetings", [])?;
        tx.execute("DELETE FROM connectors", [])?;
        tx.execute("DELETE FROM app_settings", [])?;
        tx.execute("DELETE FROM meetings_fts", [])?;
        ensure_contacts_table_conn(&tx)?;
        tx.execute("DELETE FROM contacts", [])?;
        tx.commit()?;
        // Purge the deleted rows from free pages and the WAL so wiped transcripts and
        // settings are not recoverable from the database file after a Factory Reset.
        conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    /// Inserts or updates a contact row keyed deduplicated by lowercase email.
    pub fn upsert_contact(
        &self,
        display_name: &str,
        email: &str,
        organization: Option<&str>,
        source: &str,
    ) -> HelpyResult<()> {
        let email_clean = email.trim().to_ascii_lowercase();
        if email_clean.is_empty() || !email_clean.contains('@') {
            return Err(HelpyError::Validation(
                "contact email must be a valid non-empty address".to_string(),
            ));
        }

        let name_clean = {
            let trimmed = display_name.trim();
            if trimmed.is_empty() {
                email_clean.clone()
            } else {
                trimmed.to_string()
            }
        };
        let org_clean = organization
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let source_clean = {
            let trimmed = source.trim();
            if trimmed.is_empty() {
                "manual".to_string()
            } else {
                trimmed.to_string()
            }
        };
        let now_ts = Utc::now().timestamp();

        let mut conn = self.db.lock_conn()?;
        let tx = conn.transaction()?;
        ensure_contacts_table_conn(&tx)?;

        let existing_id: Option<String> = tx
            .query_row(
                "SELECT id FROM contacts WHERE LOWER(email) = LOWER(?1) LIMIT 1",
                params![&email_clean],
                |row| row.get(0),
            )
            .optional()?;

        let contact_id = existing_id.unwrap_or_else(|| Uuid::new_v4().to_string());
        tx.execute(
            "INSERT INTO contacts (id, display_name, email, organization, source, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                 display_name = excluded.display_name,
                 email = excluded.email,
                 organization = COALESCE(excluded.organization, contacts.organization),
                 source = excluded.source,
                 updated_at = excluded.updated_at",
            params![
                contact_id,
                name_clean,
                email_clean,
                org_clean,
                source_clean,
                now_ts
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Searches persisted SQLite contacts by display name, email, or organization.
    pub fn search_saved_contacts(&self, query: &str) -> HelpyResult<Vec<SavedContactRow>> {
        let conn = self.db.lock_conn()?;
        ensure_contacts_table_conn(&conn)?;

        let trimmed = query.trim();
        if trimmed.is_empty() {
            let mut stmt = conn.prepare(
                "SELECT id, display_name, email, organization, source, updated_at
                 FROM contacts
                 ORDER BY updated_at DESC, display_name ASC
                 LIMIT 25",
            )?;
            let rows = stmt.query_map([], map_contact_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            return Ok(out);
        }

        let tokens: Vec<String> = trimmed
            .split_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let primary_like = format!("%{}%", escape_sql_like(&tokens[0]));

        let mut stmt = conn.prepare(
            "SELECT id, display_name, email, organization, source, updated_at
             FROM contacts
             WHERE LOWER(display_name) LIKE ?1 ESCAPE '\\'
                OR LOWER(email) LIKE ?1 ESCAPE '\\'
                OR LOWER(COALESCE(organization, '')) LIKE ?1 ESCAPE '\\'
             ORDER BY updated_at DESC, display_name ASC
             LIMIT 100",
        )?;
        let rows = stmt.query_map(params![primary_like], map_contact_row)?;
        let mut out = Vec::new();
        for row in rows {
            let contact = row?;
            if tokens.len() <= 1 {
                out.push(contact);
            } else {
                let haystack = format!(
                    "{} {} {}",
                    contact.display_name.to_ascii_lowercase(),
                    contact.email.to_ascii_lowercase(),
                    contact
                        .organization
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                );
                if tokens.iter().all(|tok| haystack.contains(tok.as_str())) {
                    out.push(contact);
                }
            }
        }
        Ok(out)
    }

    /// Lists up to `limit` distinct known contact display names ordered by most recently updated.
    pub fn list_known_contact_names(&self, limit: usize) -> HelpyResult<Vec<String>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.db.lock_conn()?;
        ensure_contacts_table_conn(&conn)?;
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            "SELECT display_name, email
             FROM contacts
             ORDER BY updated_at DESC, display_name ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit_i64], |row| {
            let name: String = row.get(0)?;
            let email: String = row.get(1)?;
            Ok((name, email))
        })?;
        let mut names = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for row in rows {
            let (name, email) = row?;
            let candidate = {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    email.trim().to_string()
                } else {
                    trimmed.to_string()
                }
            };
            if !candidate.is_empty() && seen.insert(candidate.to_ascii_lowercase()) {
                names.push(candidate);
            }
        }
        Ok(names)
    }
}

#[allow(dead_code)]
fn ensure_contacts_table_conn(conn: &Connection) -> HelpyResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS contacts (
            id TEXT PRIMARY KEY,
            display_name TEXT NOT NULL,
            email TEXT NOT NULL,
            organization TEXT,
            source TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_contacts_email ON contacts(email);",
    )?;
    Ok(())
}

fn escape_sql_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn map_contact_row(row: &Row<'_>) -> rusqlite::Result<SavedContactRow> {
    Ok(SavedContactRow {
        id: row.get(0)?,
        display_name: row.get(1)?,
        email: row.get(2)?,
        organization: row.get(3)?,
        source: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn fetch_meeting_conn(conn: &Connection, id: &str) -> HelpyResult<Meeting> {
    conn.query_row(
        "SELECT id, title, status, last_valid_status, last_error,
                started_at, ended_at, COALESCE(manual_notes, ''), insights_json, created_at
         FROM meetings
         WHERE id = ?1",
        params![id],
        map_meeting_row,
    )
    .optional()?
    .ok_or_else(|| HelpyError::NotFound(format!("meeting {id}")))
}

fn fetch_connector_conn(conn: &Connection, id: &str) -> HelpyResult<Connector> {
    conn.query_row(
        "SELECT id, type, name, config_json, COALESCE(enabled, 1), COALESCE(auto_dispatch, 0)
         FROM connectors
         WHERE id = ?1",
        params![id],
        map_connector_row,
    )
    .optional()?
    .ok_or_else(|| HelpyError::NotFound(format!("connector {id}")))
}

fn fetch_dispatch_log_conn(conn: &Connection, id: &str) -> HelpyResult<DispatchLog> {
    conn.query_row(
        "SELECT id, meeting_id, connector_id, idempotency_key, status, error_message, sent_at
         FROM dispatch_logs
         WHERE id = ?1",
        params![id],
        map_dispatch_log_row,
    )
    .optional()?
    .ok_or_else(|| HelpyError::NotFound(format!("dispatch_log {id}")))
}

/// Updates one FTS5 column of a meeting's index row without rebuilding the whole row.
///
/// Every metadata edit used to re-read all transcript segments and rebuild the entire
/// meeting row (O(n) per write, O(n^2) over a long recording). Updating only the changed
/// column leaves row maintenance to FTS5 instead of re-reading the transcript and
/// re-allocating the row in application code. A full rebuild runs only when the FTS row is
/// missing (legacy database) or on structural changes (clear/delete/explicit sync).
fn update_meeting_fts_column_conn(
    conn: &Connection,
    meeting_id: &str,
    column: &str,
    value: &str,
) -> HelpyResult<()> {
    debug_assert!(matches!(
        column,
        "title" | "manual_notes" | "insights_text"
    ));
    let changed = conn.execute(
        &format!("UPDATE meetings_fts SET {column} = ?1 WHERE meeting_id = ?2"),
        params![value, meeting_id],
    )?;
    if changed == 0 {
        sync_meeting_fts_conn(conn, meeting_id)?;
    }
    Ok(())
}

fn sync_meeting_fts_conn(conn: &Connection, meeting_id: &str) -> HelpyResult<()> {
    let row: Option<(Option<String>, String, Option<String>)> = conn
        .query_row(
            "SELECT title, COALESCE(manual_notes, ''), insights_json
             FROM meetings
             WHERE id = ?1",
            params![meeting_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let Some((title, manual_notes, insights_json)) = row else {
        return Err(HelpyError::NotFound(format!("meeting {meeting_id}")));
    };

    let mut seg_stmt = conn.prepare(
        "SELECT text FROM transcript_segments
         WHERE meeting_id = ?1
         ORDER BY start_ms ASC, id ASC",
    )?;
    let seg_rows = seg_stmt.query_map(params![meeting_id], |r| r.get::<_, String>(0))?;
    let mut transcript_parts = Vec::new();
    for seg in seg_rows {
        transcript_parts.push(seg?);
    }
    let transcript_text = transcript_parts.join("\n");
    let insights_text = insights_json
        .as_deref()
        .map(extract_insights_searchable_text)
        .unwrap_or_default();

    conn.execute(
        "DELETE FROM meetings_fts WHERE meeting_id = ?1",
        params![meeting_id],
    )?;
    conn.execute(
        "INSERT INTO meetings_fts (meeting_id, title, manual_notes, insights_text, transcript_text)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            meeting_id,
            title.unwrap_or_default(),
            manual_notes,
            insights_text,
            transcript_text
        ],
    )?;

    Ok(())
}

fn extract_insights_searchable_text(insights_json: &str) -> String {
    fn collect(val: &Value, out: &mut Vec<String>) {
        match val {
            Value::String(s) => {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    out.push(trimmed.to_string());
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect(item, out);
                }
            }
            Value::Object(map) => {
                for v in map.values() {
                    collect(v, out);
                }
            }
            _ => {}
        }
    }

    match serde_json::from_str::<Value>(insights_json) {
        Ok(val) => {
            let mut out = Vec::new();
            collect(&val, &mut out);
            out.join(" ")
        }
        Err(_) => insights_json.to_string(),
    }
}

fn build_fts5_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter(|tok| tok.chars().any(char::is_alphanumeric))
        .map(|tok| {
            let escaped = tok.replace('"', "\"\"");
            format!("\"{escaped}\"*")
        })
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

fn map_meeting_row(row: &Row<'_>) -> rusqlite::Result<Meeting> {
    let status_str: String = row.get(2)?;
    let last_valid_str: Option<String> = row.get(3)?;
    let status = MeetingStatus::from_str(&status_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let last_valid_status = last_valid_str
        .map(|s| {
            MeetingStatus::from_str(&s).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    3,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
        })
        .transpose()?;

    Ok(Meeting {
        id: row.get(0)?,
        title: row.get(1)?,
        status,
        last_valid_status,
        last_error: row.get(4)?,
        started_at: row.get(5)?,
        ended_at: row.get(6)?,
        manual_notes: row.get(7)?,
        insights_json: row.get(8)?,
        created_at: row.get(9)?,
    })
}

fn map_segment_row(row: &Row<'_>) -> rusqlite::Result<TranscriptSegment> {
    let speaker_str: String = row.get(2)?;
    let speaker = Speaker::from_str(&speaker_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })?;

    Ok(TranscriptSegment {
        id: row.get(0)?,
        meeting_id: row.get(1)?,
        speaker,
        start_ms: row.get(3)?,
        end_ms: row.get(4)?,
        text: row.get(5)?,
    })
}

fn map_connector_row(row: &Row<'_>) -> rusqlite::Result<Connector> {
    let enabled_int: i64 = row.get(4)?;
    let auto_dispatch_int: i64 = row.get(5)?;
    Ok(Connector {
        id: row.get(0)?,
        connector_type: row.get(1)?,
        name: row.get(2)?,
        config_json: row.get(3)?,
        enabled: enabled_int != 0,
        auto_dispatch: auto_dispatch_int != 0,
    })
}

fn map_dispatch_log_row(row: &Row<'_>) -> rusqlite::Result<DispatchLog> {
    let status_str: String = row.get(4)?;
    let status = DispatchStatus::from_str(&status_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(e))
    })?;

    Ok(DispatchLog {
        id: row.get(0)?,
        meeting_id: row.get(1)?,
        connector_id: row.get(2)?,
        idempotency_key: row.get(3)?,
        status,
        error_message: row.get(5)?,
        sent_at: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::{current_schema_version, run_migrations, LATEST_SCHEMA_VERSION};
    use tempfile::tempdir;

    #[test]
    fn phase1_sqlite_migrations_are_idempotent_and_enforce_constraints() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("helpy_test.db");
        let db = Database::open(&db_path).unwrap();

        {
            let mut conn = db.lock_conn().unwrap();
            assert_eq!(
                current_schema_version(&conn).unwrap(),
                LATEST_SCHEMA_VERSION
            );
            // Running migrations repeatedly must be idempotent
            run_migrations(&mut conn).unwrap();
            run_migrations(&mut conn).unwrap();
            assert_eq!(
                current_schema_version(&conn).unwrap(),
                LATEST_SCHEMA_VERSION
            );

            // Verify WAL mode on file-backed DB and foreign_keys ON
            let journal_mode: String = conn
                .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
                .unwrap();
            assert_eq!(journal_mode.to_lowercase(), "wal");

            let fk_enabled: i64 = conn
                .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
                .unwrap();
            assert_eq!(fk_enabled, 1);
        }

        let repo = db.repository();
        let meeting = repo
            .create_meeting("mtg-1", Some("Architecture Sync"), 1_700_000_000)
            .unwrap();
        assert_eq!(meeting.status, MeetingStatus::Idle);

        // Invalid speaker rejected by SQLite CHECK constraint
        {
            let conn = db.lock_conn().unwrap();
            let err = conn
                .execute(
                    "INSERT INTO transcript_segments (meeting_id, speaker, start_ms, end_ms, text)
                     VALUES ('mtg-1', 'bot', 0, 1000, 'hello')",
                    [],
                )
                .unwrap_err();
            assert!(err.to_string().contains("CHECK constraint failed"));
        }

        // Valid segments and connector setup
        repo.append_transcript_segment("mtg-1", Speaker::Me, 0, 1500, "Let us review the schema")
            .unwrap();
        repo.upsert_connector(&Connector {
            id: "conn-webhook".to_string(),
            connector_type: "webhook".to_string(),
            name: "Local Webhook".to_string(),
            config_json: r#"{"url":"https://example.invalid/hook"}"#.to_string(),
            enabled: true,
            auto_dispatch: false,
        })
        .unwrap();

        // Invalid dispatch status rejected by CHECK constraint
        {
            let conn = db.lock_conn().unwrap();
            let err = conn
                .execute(
                    "INSERT INTO dispatch_logs (id, meeting_id, connector_id, idempotency_key, status)
                     VALUES ('d-bad', 'mtg-1', 'conn-webhook', 'key-bad', 'UNKNOWN')",
                    [],
                )
                .unwrap_err();
            assert!(err.to_string().contains("CHECK constraint failed"));
        }

        // Unique idempotency_key enforcement
        repo.insert_pending_dispatch("d-1", "mtg-1", "conn-webhook", "idem-1")
            .unwrap();
        let dup_err = repo
            .insert_pending_dispatch("d-2", "mtg-1", "conn-webhook", "idem-1")
            .unwrap_err();
        assert!(matches!(dup_err, HelpyError::Database(_)));

        let sent = repo.mark_dispatch_sent("d-1", 1_700_000_123).unwrap();
        assert_eq!(sent.status, DispatchStatus::Sent);
        assert_eq!(sent.sent_at, Some(1_700_000_123));

        // Cascade delete removes transcript_segments and dispatch_logs
        repo.delete_meeting("mtg-1").unwrap();
        assert!(repo.list_transcript_segments("mtg-1").unwrap().is_empty());
        assert!(repo.list_dispatch_logs("mtg-1").unwrap().is_empty());
        assert!(repo
            .find_dispatch_by_idempotency_key("idem-1")
            .unwrap()
            .is_none());
    }

    #[test]
    fn phase1_fts5_search_indexes_title_notes_transcript_and_insights() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        repo.create_meeting("mtg-alpha", Some("Quarterly Budget Sync"), 1_700_000_100)
            .unwrap();
        repo.update_manual_notes(
            "mtg-alpha",
            "Prioritize kubernetes migration before Q4 freeze",
        )
        .unwrap();
        repo.append_transcript_segment(
            "mtg-alpha",
            Speaker::Others,
            1000,
            4500,
            "Telemetry latency dropped after switching buffers",
        )
        .unwrap();
        repo.set_insights_json(
            "mtg-alpha",
            r#"{
                "title": "Quarterly Budget Sync",
                "executive_summary": "Approved infrastructure allocation and security audit",
                "key_decisions": ["Adopt deterministic gate runner"],
                "action_items": [{"task": "Publish incident runbook", "owner": "me"}]
            }"#,
        )
        .unwrap();

        repo.create_meeting("mtg-beta", Some("Coffee Chat"), 1_700_000_200)
            .unwrap();
        repo.update_manual_notes("mtg-beta", "Discussed espresso beans")
            .unwrap();

        // Match via title
        let title_hits = repo.search_meetings_fts("Budget").unwrap();
        assert_eq!(title_hits.len(), 1);
        assert_eq!(title_hits[0].meeting.id, "mtg-alpha");
        assert!(!title_hits[0].snippet.is_empty());

        // Match via manual_notes
        let notes_hits = repo.search_meetings_fts("kubernetes").unwrap();
        assert_eq!(notes_hits.len(), 1);
        assert_eq!(notes_hits[0].meeting.id, "mtg-alpha");

        // Match via transcript_segments
        let transcript_hits = repo.search_meetings_fts("Telemetry").unwrap();
        assert_eq!(transcript_hits.len(), 1);
        assert_eq!(transcript_hits[0].meeting.id, "mtg-alpha");

        // Match via insights_json
        let insights_hits = repo.search_meetings_fts("runbook").unwrap();
        assert_eq!(insights_hits.len(), 1);
        assert_eq!(insights_hits[0].meeting.id, "mtg-alpha");

        // Empty or punctuation-only query safely returns no hits
        assert!(repo.search_meetings_fts("   ").unwrap().is_empty());
        assert!(repo.search_meetings_fts("---").unwrap().is_empty());
    }

    #[test]
    fn fts_incremental_updates_keep_content_from_every_stage_searchable() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        repo.create_meeting("mtg-inc", Some("Initial Title"), 1_700_000_300)
            .unwrap();
        repo.append_transcript_segment("mtg-inc", Speaker::Me, 0, 1000, "alpha stage segment")
            .unwrap();
        repo.update_manual_notes("mtg-inc", "beta stage notes").unwrap();
        repo.append_transcript_segment(
            "mtg-inc",
            Speaker::Others,
            1000,
            2000,
            "gamma stage segment",
        )
        .unwrap();
        repo.update_meeting_title("mtg-inc", Some("Delta Title"))
            .unwrap();

        // Every stage must remain indexed after the later incremental updates.
        for term in ["alpha", "beta", "gamma", "Delta"] {
            let hits = repo.search_meetings_fts(term).unwrap();
            assert_eq!(hits.len(), 1, "FTS lost content for '{term}'");
            assert_eq!(hits[0].meeting.id, "mtg-inc");
        }
    }

    #[test]
    fn reset_all_data_purges_wiped_rows_from_database_and_wal() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("reset_purge.db");
        let db = Database::open(&db_path).unwrap();
        let repo = db.repository();

        let marker = "purge-marker-8f2c4a1d-transcript";
        repo.create_meeting("mtg-purge", Some(marker), 1_700_000_400)
            .unwrap();
        repo.append_transcript_segment("mtg-purge", Speaker::Me, 0, 1000, marker)
            .unwrap();
        repo.update_manual_notes("mtg-purge", marker).unwrap();

        repo.reset_all_data().unwrap();

        let mut remnants = String::new();
        for path in [db_path.clone(), db_path.with_extension("db-wal")] {
            if let Ok(bytes) = std::fs::read(&path) {
                remnants.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
        assert!(
            !remnants.contains(marker),
            "wiped data is still recoverable from the database file or WAL"
        );
    }

    #[test]
    fn phase1_startup_crash_recovery_moves_interrupted_meetings_to_failed() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        // 1. RECORDING -> interrupted -> FAILED (last_valid_status = RECORDING)
        repo.create_meeting("m-rec", Some("Recording Crash"), 100)
            .unwrap();
        repo.transition_meeting_status("m-rec", MeetingStatus::Recording)
            .unwrap();

        // 2. FINALIZING_TRANSCRIPT -> interrupted -> FAILED
        repo.create_meeting("m-fin", Some("Finalizing Crash"), 200)
            .unwrap();
        repo.transition_meeting_status("m-fin", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("m-fin", MeetingStatus::FinalizingTranscript)
            .unwrap();

        // 3. GENERATING_INSIGHTS -> interrupted -> FAILED
        repo.create_meeting("m-ins", Some("Insights Crash"), 300)
            .unwrap();
        repo.transition_meeting_status("m-ins", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("m-ins", MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status("m-ins", MeetingStatus::GeneratingInsights)
            .unwrap();

        // 4. DISPATCHING -> interrupted -> FAILED
        repo.create_meeting("m-dsp", Some("Dispatch Crash"), 400)
            .unwrap();
        repo.transition_meeting_status("m-dsp", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("m-dsp", MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status("m-dsp", MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status("m-dsp", MeetingStatus::ReadyForReview)
            .unwrap();
        repo.transition_meeting_status("m-dsp", MeetingStatus::Dispatching)
            .unwrap();

        // 5. READY_FOR_REVIEW, IDLE, COMPLETED must remain untouched
        repo.create_meeting("m-idle", Some("Idle Meeting"), 500)
            .unwrap();

        repo.create_meeting("m-rev", Some("Review Ready"), 600)
            .unwrap();
        repo.transition_meeting_status("m-rev", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("m-rev", MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status("m-rev", MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status("m-rev", MeetingStatus::ReadyForReview)
            .unwrap();

        repo.create_meeting("m-done", Some("Completed Meeting"), 700)
            .unwrap();
        repo.transition_meeting_status("m-done", MeetingStatus::Recording)
            .unwrap();
        repo.transition_meeting_status("m-done", MeetingStatus::FinalizingTranscript)
            .unwrap();
        repo.transition_meeting_status("m-done", MeetingStatus::GeneratingInsights)
            .unwrap();
        repo.transition_meeting_status("m-done", MeetingStatus::ReadyForReview)
            .unwrap();
        repo.transition_meeting_status("m-done", MeetingStatus::Dispatching)
            .unwrap();
        repo.transition_meeting_status("m-done", MeetingStatus::Completed)
            .unwrap();

        let recovered = repo.recover_interrupted_meetings().unwrap();
        assert_eq!(recovered.len(), 4);

        let expected = [
            ("m-rec", MeetingStatus::Recording),
            ("m-fin", MeetingStatus::FinalizingTranscript),
            ("m-ins", MeetingStatus::GeneratingInsights),
            ("m-dsp", MeetingStatus::Dispatching),
        ];
        for (id, prev) in expected {
            let m = repo.get_meeting(id).unwrap();
            assert_eq!(m.status, MeetingStatus::Failed);
            assert_eq!(m.last_valid_status, Some(prev));
            assert_eq!(m.last_error.as_deref(), Some(INTERRUPTED_SHUTDOWN_ERROR));

            // Verify retry restores the exact previous state
            let retried = repo.retry_meeting(id).unwrap();
            assert_eq!(retried.status, prev);
            assert_eq!(retried.last_valid_status, None);
            assert_eq!(retried.last_error, None);
        }

        assert_eq!(repo.get_meeting("m-idle").unwrap().status, MeetingStatus::Idle);
        assert_eq!(
            repo.get_meeting("m-rev").unwrap().status,
            MeetingStatus::ReadyForReview
        );
        assert_eq!(
            repo.get_meeting("m-done").unwrap().status,
            MeetingStatus::Completed
        );
    }

    #[test]
    fn contacts_directory_upserts_searches_and_lists_known_names() {
        let db = Database::open_in_memory().unwrap();
        let repo = db.repository();

        repo.upsert_contact(
            "Noelia Garcia",
            "Noelia.Garcia@Example.com",
            Some("Acme"),
            "manual",
        )
        .unwrap();
        repo.upsert_contact(
            "Carlos Ruiz",
            "carlos@example.com",
            Some("Helpy"),
            "calendar",
        )
        .unwrap();
        // Upserting same email updates display_name without duplicating rows
        repo.upsert_contact(
            "Noelia Garcia-Lopez",
            "noelia.garcia@example.com",
            None,
            "manual",
        )
        .unwrap();

        let noelia_hits = repo.search_saved_contacts("noelia").unwrap();
        assert_eq!(noelia_hits.len(), 1);
        assert_eq!(noelia_hits[0].display_name, "Noelia Garcia-Lopez");
        assert_eq!(noelia_hits[0].email, "noelia.garcia@example.com");
        assert_eq!(noelia_hits[0].organization.as_deref(), Some("Acme"));

        let org_hits = repo.search_saved_contacts("helpy").unwrap();
        assert_eq!(org_hits.len(), 1);
        assert_eq!(org_hits[0].display_name, "Carlos Ruiz");

        let known_names = repo.list_known_contact_names(10).unwrap();
        assert_eq!(known_names.len(), 2);
        assert!(known_names.contains(&"Noelia Garcia-Lopez".to_string()));
        assert!(known_names.contains(&"Carlos Ruiz".to_string()));

        assert!(repo.upsert_contact("Bad", "not-an-email", None, "manual").is_err());

        repo.reset_all_data().unwrap();
        assert!(repo.list_known_contact_names(10).unwrap().is_empty());
    }
}
