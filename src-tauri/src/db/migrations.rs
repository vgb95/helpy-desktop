use chrono::Utc;
use rusqlite::Connection;

use crate::error::HelpyResult;

/// Current SQLite schema version managed by this module.
pub const LATEST_SCHEMA_VERSION: i64 = 1;

const MIGRATION_V1_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS meetings (
    id TEXT PRIMARY KEY,
    title TEXT,
    status TEXT NOT NULL,
    last_valid_status TEXT,
    last_error TEXT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    manual_notes TEXT DEFAULT '',
    insights_json TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS transcript_segments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    speaker TEXT NOT NULL CHECK (speaker IN ('me', 'others')),
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    text TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS connectors (
    id TEXT PRIMARY KEY,
    type TEXT NOT NULL,
    name TEXT NOT NULL,
    config_json TEXT NOT NULL,
    enabled INTEGER DEFAULT 1,
    auto_dispatch INTEGER DEFAULT 0
);

CREATE TABLE IF NOT EXISTS dispatch_logs (
    id TEXT PRIMARY KEY,
    meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    connector_id TEXT NOT NULL REFERENCES connectors(id),
    idempotency_key TEXT UNIQUE NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('PENDING', 'SENT', 'FAILED')),
    error_message TEXT,
    sent_at INTEGER
);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS meetings_fts USING fts5(
    meeting_id UNINDEXED,
    title,
    manual_notes,
    insights_text,
    transcript_text
);

CREATE INDEX IF NOT EXISTS idx_meetings_status ON meetings(status);
CREATE INDEX IF NOT EXISTS idx_meetings_started_at ON meetings(started_at DESC);
CREATE INDEX IF NOT EXISTS idx_transcript_segments_meeting_id ON transcript_segments(meeting_id, start_ms, id);
CREATE INDEX IF NOT EXISTS idx_dispatch_logs_meeting_id ON dispatch_logs(meeting_id);

CREATE TABLE IF NOT EXISTS contacts (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    email TEXT NOT NULL,
    organization TEXT,
    source TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_contacts_email ON contacts(email);

-- v0.2 Extension Hook (sqlite-vec):
-- Migration v2 will load the sqlite-vec extension and create a vector virtual table
-- for semantic retrieval alongside FTS5 lexical search, for example:
--   CREATE VIRTUAL TABLE IF NOT EXISTS meeting_embeddings USING vec0(
--       meeting_id TEXT,
--       chunk_index INTEGER,
--       embedding FLOAT[384]
--   );
"#;

/// Returns the highest applied migration version, or 0 if none have been applied.
pub fn current_schema_version(conn: &Connection) -> HelpyResult<i64> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;
    let version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;
    Ok(version)
}

/// Runs all pending database migrations idempotently.
pub fn run_migrations(conn: &mut Connection) -> HelpyResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let v1_applied: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 1)",
        [],
        |row| row.get(0),
    )?;

    if !v1_applied {
        let tx = conn.transaction()?;
        tx.execute_batch(MIGRATION_V1_SQL)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            rusqlite::params![1_i64, Utc::now().timestamp()],
        )?;
        tx.commit()?;
    }

    // Ensure contacts directory table exists even for DBs created before it was in MIGRATION_V1_SQL.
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
