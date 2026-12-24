use anyhow::Result;
use chrono::Local;
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::path::{Path, PathBuf};
use crate::sync::Mutex;
use std::time::{Duration, Instant};

use crate::model::{ServiceItem, SongUsageRecord};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UsagePrunePreview {
    pub count: usize,
    pub oldest_date: Option<String>,
    pub newest_date: Option<String>,
}

pub struct UsageStore {
    db_path: PathBuf,
    last_logged: Mutex<Option<(String, Instant)>>,
}

impl UsageStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        Ok(Self {
            db_path: db_path.to_path_buf(),
            last_logged: Mutex::new(None),
        })
    }

    fn open_conn(&self, read_only: bool) -> Result<Connection> {
        if !read_only {
            if let Some(parent) = self.db_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let flags = if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
        };
        let conn = Connection::open_with_flags(&self.db_path, flags)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        if !read_only {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS songusage_data (
                    id INTEGER NOT NULL PRIMARY KEY,
                    usagedate DATE NOT NULL,
                    usagetime TIME NOT NULL,
                    title VARCHAR(255) NOT NULL,
                    authors VARCHAR(255) NOT NULL,
                    copyright VARCHAR(255),
                    ccl_number VARCHAR(65),
                    plugin_name VARCHAR(20),
                    source VARCHAR(10)
                );",
            )?;
        }
        Ok(conn)
    }

    /// Log a song going Live (deduplicates rapid re-clicks of the same song within 60s).
    pub fn record_live_song(&self, item: &ServiceItem) -> Result<bool> {
        {
            let mut guard = self.last_logged.lock().unwrap();
            if let Some((ref prev_title, prev_at)) = *guard {
                if prev_title == &item.title && prev_at.elapsed() < Duration::from_secs(60) {
                    return Ok(false);
                }
            }
            *guard = Some((item.title.clone(), Instant::now()));
        }
        self.insert(item, "display")?;
        Ok(true)
    }

    /// Log songs whose words were printed or copied from Print Service (OpenLP's "printed").
    pub fn record_printed_songs(&self, items: &[&ServiceItem]) -> Result<usize> {
        for item in items {
            self.insert(item, "printed")?;
        }
        Ok(items.len())
    }

    fn insert(&self, item: &ServiceItem, source: &str) -> Result<()> {
        let conn = self.open_conn(false)?;
        let now = Local::now();
        let date = now.format("%Y-%m-%d").to_string();
        let time = now.format("%H:%M:%S%.6f").to_string();
        let authors = item
            .authors
            .clone()
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| "Author Unknown".to_string());
        let copyright = item.copyright.clone().unwrap_or_default();
        let ccl = item.ccli_number.clone().unwrap_or_default();

        conn.execute(
            "INSERT INTO songusage_data
             (usagedate, usagetime, title, authors, copyright, ccl_number, plugin_name, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'songs', ?7)",
            params![date, time, item.title, authors, copyright, ccl, source],
        )?;
        Ok(())
    }

    pub fn list_range(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SongUsageRecord>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let from = from.map(str::trim).filter(|s| !s.is_empty());
        let to = to.map(str::trim).filter(|s| !s.is_empty());
        let conn = self.open_conn(true)?;
        let mut stmt = conn.prepare(
            "SELECT id, usagedate, usagetime, title, authors,
                    COALESCE(copyright, ''), COALESCE(ccl_number, ''),
                    COALESCE(plugin_name, 'songs'), COALESCE(source, 'display')
             FROM songusage_data
             WHERE (?1 IS NULL OR usagedate >= ?1)
               AND (?2 IS NULL OR usagedate <= ?2)
             ORDER BY usagedate DESC, usagetime DESC, id DESC
             LIMIT ?3",
        )?;
        let list = stmt
            .query_map(params![from, to, limit as i64], |r| {
                Ok(SongUsageRecord {
                    id: r.get(0)?,
                    usage_date: r.get(1)?,
                    usage_time: r.get(2)?,
                    title: r.get(3)?,
                    authors: r.get(4)?,
                    copyright: r.get(5)?,
                    ccl_number: r.get(6)?,
                    plugin_name: r.get(7)?,
                    source: r.get(8)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(list)
    }

    /// Count and date range of usage records with `usagedate < before` (YYYY-MM-DD),
    /// for showing an explicit confirmation before deleting OpenLP's usage records.
    pub fn preview_delete_before(&self, before: &str) -> Result<UsagePrunePreview> {
        let before = before.trim();
        if !is_valid_iso_date(before) {
            anyhow::bail!("Invalid date format (expected YYYY-MM-DD)");
        }
        if !self.db_path.exists() {
            return Ok(UsagePrunePreview {
                count: 0,
                oldest_date: None,
                newest_date: None,
            });
        }
        let conn = self.open_conn(true)?;
        let (count, oldest_date, newest_date): (i64, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT COUNT(*), MIN(usagedate), MAX(usagedate)
                 FROM songusage_data WHERE usagedate < ?1",
                params![before],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
        Ok(UsagePrunePreview {
            count: count.max(0) as usize,
            oldest_date,
            newest_date,
        })
    }

    /// Delete usage records with `usagedate < before` (YYYY-MM-DD). Returns number of rows removed.
    pub fn delete_before(&self, before: &str) -> Result<usize> {
        let before = before.trim();
        if !is_valid_iso_date(before) {
            anyhow::bail!("Invalid date format (expected YYYY-MM-DD)");
        }
        if !self.db_path.exists() {
            return Ok(0);
        }
        let conn = self.open_conn(false)?;
        let deleted = conn.execute(
            "DELETE FROM songusage_data WHERE usagedate < ?1",
            params![before],
        )?;
        Ok(deleted)
    }

    pub fn export_csv(&self, from: Option<&str>, to: Option<&str>, church_ccli: &str) -> Result<String> {
        let from = from.map(str::trim).filter(|s| !s.is_empty());
        let to = to.map(str::trim).filter(|s| !s.is_empty());
        let licence = church_ccli.trim();
        let header = if licence.is_empty() {
            "Date,Time,Title,Authors,Copyright,CCLI,Plugin,Source\n"
        } else {
            "Date,Time,Title,Authors,Copyright,CCLI,CCLI Licence,Plugin,Source\n"
        };
        if !self.db_path.exists() {
            return Ok(header.to_string());
        }
        let conn = self.open_conn(true)?;
        let mut stmt = conn.prepare(
            "SELECT usagedate, usagetime, title, authors,
                    COALESCE(copyright, ''), COALESCE(ccl_number, ''),
                    COALESCE(plugin_name, 'songs'), COALESCE(source, 'display')
             FROM songusage_data
             WHERE (?1 IS NULL OR usagedate >= ?1)
               AND (?2 IS NULL OR usagedate <= ?2)
             ORDER BY usagedate DESC, usagetime DESC",
        )?;
        let mut out = String::from(header);
        let mut rows = stmt.query(params![from, to])?;
        while let Some(r) = rows.next()? {
            let mut fields: Vec<String> = (0..8)
                .map(|i| csv_escape(&r.get::<_, String>(i).unwrap_or_default()))
                .collect();
            if !licence.is_empty() {
                fields.insert(6, csv_escape(licence));
            }
            out.push_str(&fields.join(","));
            out.push('\n');
        }
        Ok(out)
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn is_valid_iso_date(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok() && s.len() == 10
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn seed_usage(store: &UsageStore, rows: &[(&str, &str, &str, &str, &str, &str)]) {
        let conn = store.open_conn(false).unwrap();
        for (date, time, title, authors, ccli, source) in rows {
            conn.execute(
                "INSERT INTO songusage_data
                 (usagedate, usagetime, title, authors, copyright, ccl_number, plugin_name, source)
                 VALUES (?1, ?2, ?3, ?4, '', ?5, 'songs', ?6)",
                params![date, time, title, authors, ccli, source],
            )
            .unwrap();
        }
    }

    #[test]
    fn list_range_filters_by_dates_and_delete_before_prunes_old_records() {
        let dir = tempdir().unwrap();
        let store = UsageStore::open(&dir.path().join("songusage.sqlite")).unwrap();
        seed_usage(
            &store,
            &[
                ("2024-01-10", "10:00:00", "Old Song", "Author A", "111", "display"),
                ("2025-03-15", "10:15:00", "Spring Song", "Author B", "222", "display"),
                ("2025-06-20", "10:30:00", "Summer Song", "Author C", "333", "printed"),
                ("2025-12-01", "11:00:00", "Winter Song", "Author D", "444", "display"),
            ],
        );

        let all = store.list_range(None, None, 100).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].title, "Winter Song");

        let mid = store.list_range(Some("2025-03-01"), Some("2025-07-01"), 100).unwrap();
        let titles: Vec<&str> = mid.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, vec!["Summer Song", "Spring Song"]);

        // Empty strings are treated as unbounded
        let unbounded = store.list_range(Some(""), Some("  "), 100).unwrap();
        assert_eq!(unbounded.len(), 4);

        // CSV respects the same range and church CCLI
        let csv = store.export_csv(Some("2025-03-01"), Some("2025-07-01"), "999888").unwrap();
        assert!(csv.contains("CCLI Licence"));
        assert!(csv.contains("Spring Song"));
        assert!(csv.contains("Summer Song"));
        assert!(!csv.contains("Old Song"));
        assert!(!csv.contains("Winter Song"));

        // Invalid date is rejected
        assert!(store.preview_delete_before("not-a-date").is_err());
        assert!(store.delete_before("not-a-date").is_err());
        assert!(store.delete_before("2025-13-99").is_err());

        // Dry-run preview before deleting
        let preview = store.preview_delete_before("2025-06-01").unwrap();
        assert_eq!(
            preview,
            UsagePrunePreview {
                count: 2,
                oldest_date: Some("2024-01-10".into()),
                newest_date: Some("2025-03-15".into()),
            }
        );

        // Delete records strictly before 2025-06-01
        let deleted = store.delete_before("2025-06-01").unwrap();
        assert_eq!(deleted, 2);
        let remaining = store.list_range(None, None, 100).unwrap();
        let rem_titles: Vec<&str> = remaining.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(rem_titles, vec!["Winter Song", "Summer Song"]);
    }
}
