//! OpenLP's saved alerts (`Data/alerts/alerts.sqlite`, table `alerts(id, text)`).

use anyhow::Result;
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct SavedAlert {
    pub id: i64,
    pub text: String,
}

pub struct AlertStore {
    db_path: PathBuf,
}

impl AlertStore {
    pub fn open(db_path: &Path) -> Self {
        Self { db_path: db_path.to_path_buf() }
    }

    fn conn(&self, write: bool) -> Result<Connection> {
        if write {
            if let Some(parent) = self.db_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let flags = if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_NO_MUTEX
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
        };
        let conn = Connection::open_with_flags(&self.db_path, flags)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if write {
            // Same schema OpenLP creates.
            conn.execute_batch("CREATE TABLE IF NOT EXISTS alerts (id INTEGER NOT NULL, text TEXT NOT NULL, PRIMARY KEY (id));")?;
        }
        Ok(conn)
    }

    pub fn list(&self) -> Result<Vec<SavedAlert>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let conn = self.conn(false)?;
        let mut st = conn.prepare("SELECT id, text FROM alerts ORDER BY text COLLATE NOCASE")?;
        let rows = st
            .query_map([], |r| Ok(SavedAlert { id: r.get(0)?, text: r.get(1)? }))?
            .filter_map(|r| r.ok())
            .collect();
        Ok(rows)
    }

    pub fn save(&self, id: Option<i64>, text: &str) -> Result<i64> {
        let conn = self.conn(true)?;
        match id {
            Some(id) => {
                conn.execute("UPDATE alerts SET text = ?1 WHERE id = ?2", params![text, id])?;
                Ok(id)
            }
            None => {
                conn.execute("INSERT INTO alerts (text) VALUES (?1)", params![text])?;
                Ok(conn.last_insert_rowid())
            }
        }
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        if !self.db_path.exists() {
            return Ok(());
        }
        self.conn(true)?.execute("DELETE FROM alerts WHERE id = ?1", params![id])?;
        Ok(())
    }
}
