use anyhow::Result;
use rusqlite::{Connection, OpenFlags, params};
use std::path::{Path, PathBuf};

use crate::model::{CustomSummary, SectionType, ServiceItem, ServiceItemKind, Slide};
use crate::xml::{parse_openlp_xml, serialize_custom_xml, strip_chords};

pub struct CustomStore {
    db_path: PathBuf,
}

impl CustomStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        Ok(Self {
            db_path: db_path.to_path_buf(),
        })
    }

    fn open_conn(&self, read_only: bool) -> Result<Connection> {
        if !read_only {
            crate::backup::before_write();
        }
        let flags = if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
        };
        if !read_only {
            if let Some(parent) = self.db_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open_with_flags(&self.db_path, flags)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if !read_only {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS custom_slide (
                    id INTEGER NOT NULL PRIMARY KEY,
                    title VARCHAR(255) NOT NULL,
                    text TEXT NOT NULL,
                    credits TEXT,
                    theme_name VARCHAR(128)
                );",
            )?;
        }
        Ok(conn)
    }

    pub fn list(&self, query: &str) -> Result<Vec<CustomSummary>> {
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let conn = self.open_conn(true)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, text, credits, theme_name FROM custom_slide ORDER BY title COLLATE NOCASE",
        )?;
        let q = query.trim().to_lowercase();
        let rows = stmt
            .query_map([], |r| {
                let id: i64 = r.get(0)?;
                let title: String = r.get(1)?;
                let text: String = r.get(2)?;
                let credits: Option<String> = r.get(3)?;
                let theme_name: Option<String> = r.get(4)?;
                Ok((id, title, text, credits, theme_name))
            })?
            .filter_map(|r| r.ok())
            .filter(|(_, title, text, _, _)| {
                q.is_empty()
                    || title.to_lowercase().contains(&q)
                    || text.to_lowercase().contains(&q)
            })
            .map(|(id, title, text, credits, theme_name)| {
                let slide_count = parse_openlp_xml(&text).len().max(1);
                CustomSummary {
                    id,
                    title,
                    credits: credits.filter(|c| !c.trim().is_empty()),
                    theme_name: theme_name.filter(|t| !t.trim().is_empty()),
                    slide_count,
                }
            })
            .collect();
        Ok(rows)
    }

    pub fn get_service_item(&self, id: i64) -> Result<Option<ServiceItem>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let conn = self.open_conn(true)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, text, credits, theme_name FROM custom_slide WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let id: i64 = row.get(0)?;
        let title: String = row.get(1)?;
        let xml: String = row.get(2)?;
        let credits: Option<String> = row.get(3)?;
        let theme_name: Option<String> = row.get(4)?;

        let footer = credits.clone().filter(|c| !c.trim().is_empty());
        let parsed = parse_openlp_xml(&xml);
        let slides: Vec<Slide> = parsed
            .into_iter()
            .enumerate()
            .map(|(idx, v)| {
                let clean = strip_chords(v.raw_text.trim());
                Slide {
                    id: format!("custom-{}-{}", id, idx),
                    tag: format!("{}", idx + 1),
                    openlp_key: Some(v.key()),
                    section_type: SectionType::Custom,
                    text: clean,
                    raw_text: v.raw_text.trim().to_string(),
                    footer: footer.clone(),
                    verse_ref: None,
                    bible_meta: None,
                    second_text: None,
                    image: None,
                }
            })
            .collect();

        Ok(Some(ServiceItem {
            id: uuid::Uuid::new_v4().to_string(),
            kind: ServiceItemKind::Custom,
            title,
            subtitle: footer,
            slides,
            notes: String::new(),
            theme_name: theme_name.filter(|t| !t.trim().is_empty()),
            source_id: Some(id),
            authors: None,
            copyright: None,
            ccli_number: None,
            media_path: None,
            macro_id: None,
            background_audio: Vec::new(),
            auto_play: Default::default(),
            play: Default::default(),
            web: None,
            own_words: false,
        }))
    }

    pub fn create(&self, title: &str, slide_texts: &[String], credits: Option<&str>, theme_name: Option<&str>) -> Result<i64> {
        let conn = self.open_conn(false)?;
        let slides: Vec<String> = slide_texts.iter().map(|t| t.trim().to_string()).collect();
        let xml = serialize_custom_xml(&slides);
        conn.execute(
            "INSERT INTO custom_slide (title, text, credits, theme_name) VALUES (?1, ?2, ?3, ?4)",
            params![title.trim(), xml, credits.unwrap_or(""), theme_name.unwrap_or("")],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update(&self, id: i64, title: &str, slide_texts: &[String], credits: Option<&str>, theme_name: Option<&str>) -> Result<()> {
        let conn = self.open_conn(false)?;
        let slides: Vec<String> = slide_texts.iter().map(|t| t.trim().to_string()).collect();
        // Slides saved as they were (the editor shows them trimmed) keep the stored text as it
        // is, byte for byte; otherwise it is written as OpenLP's custom slide editor does.
        let old: Option<String> = conn.query_row("SELECT text FROM custom_slide WHERE id=?1", params![id], |r| r.get(0)).ok();
        let same_slides = old.as_deref().is_some_and(|x| {
            let v = parse_openlp_xml(x);
            v.len() == slides.len() && v.iter().zip(&slides).all(|(a, b)| a.raw_text.trim() == b)
        });
        let xml = match old {
            Some(x) if same_slides => x,
            _ => serialize_custom_xml(&slides),
        };
        conn.execute(
            "UPDATE custom_slide SET title=?1, text=?2, credits=?3, theme_name=?4 WHERE id=?5",
            params![
                title.trim(),
                xml,
                credits.unwrap_or(""),
                theme_name.unwrap_or(""),
                id
            ],
        )?;
        Ok(())
    }

    /// OpenLP's service-load match for custom slides: same title and credits.
    pub fn find_for_service(&self, title: &str, credits: &str) -> Result<Option<i64>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let conn = self.open_conn(true)?;
        Ok(conn
            .query_row(
                "SELECT id FROM custom_slide WHERE title = ?1 AND COALESCE(credits, '') = ?2 ORDER BY id LIMIT 1",
                params![title, credits],
                |r| r.get(0),
            )
            .ok())
    }

    /// How many custom slides use theme `name`.
    pub fn theme_ref_count(&self, name: &str) -> Result<usize> {
        if !self.db_path.exists() {
            return Ok(0);
        }
        let n: i64 = self
            .open_conn(true)?
            .query_row("SELECT COUNT(*) FROM custom_slide WHERE theme_name = ?1", params![name], |r| r.get(0))?;
        Ok(n as usize)
    }

    /// Point custom slides that used theme `old` at `new`.
    pub fn rename_theme_refs(&self, old: &str, new: &str) -> Result<usize> {
        if !self.db_path.exists() {
            return Ok(0);
        }
        Ok(self
            .open_conn(false)?
            .execute("UPDATE custom_slide SET theme_name = ?1 WHERE theme_name = ?2", params![new, old])?)
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        if !self.db_path.exists() {
            return Ok(());
        }
        let conn = self.open_conn(false)?;
        conn.execute("DELETE FROM custom_slide WHERE id=?1", params![id])?;
        Ok(())
    }
}
