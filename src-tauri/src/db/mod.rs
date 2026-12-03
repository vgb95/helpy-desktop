pub mod migrations;
pub mod repository;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;

use crate::error::{HelpyError, HelpyResult};
use repository::MeetingRepository;

/// Thread-safe handle to the local SQLite database with FTS5 enabled.
#[derive(Clone, Debug)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// Opens (or creates) a file-backed SQLite database, enables foreign keys and WAL, and runs migrations.
    pub fn open(path: &Path) -> HelpyResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )?;
        migrations::run_migrations(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Opens an isolated in-memory SQLite database with foreign keys enabled and runs migrations.
    pub fn open_in_memory() -> HelpyResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        migrations::run_migrations(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Acquires the underlying SQLite connection lock.
    pub fn lock_conn(&self) -> HelpyResult<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| HelpyError::Validation("database mutex poisoned".to_string()))
    }

    /// Returns a repository backed by this database connection.
    pub fn repository(&self) -> MeetingRepository {
        MeetingRepository::new(self)
    }
}
