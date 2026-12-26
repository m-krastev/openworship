//! OpenLP's folder libraries: `Data/images/images.sqlite`, `Data/media/media.sqlite` and
//! `Data/presentations/presentations.sqlite` share one schema (OpenLP 3.1's `FolderMixin` /
//! `ItemMixin`): `folder(id, name, parent_id)` and `item(id, name, file_path, file_hash,
//! folder_id)`. OpenLP 3.1 writes a new item the way `FolderLibraryItem.validate_and_load`
//! does: `name` and `file_path` are the full path as a plain string, `file_hash` the SHA-256
//! of the file. Rows migrated from OpenLP 2.x hold just the file name in `name`, and older
//! ones may hold an OpenLP JSON path (`{"parts": [...]}`), so both are read. A folder id of 0
//! or NULL means the top level (OpenLP writes 0 when an item is dragged back to the top).

use anyhow::{Result, anyhow};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct LibraryFolder {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LibraryItem {
    pub id: i64,
    /// File name, as OpenLP's list shows it.
    pub name: String,
    pub path: String,
    pub folder_id: Option<i64>,
    pub hash: Option<String>,
    /// The file exists on this computer (OpenLP libraries often hold paths from another PC).
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LibraryTree {
    pub folders: Vec<LibraryFolder>,
    pub items: Vec<LibraryItem>,
}

impl LibraryTree {
    /// "Christmas / 2024"; none at the top level.
    pub fn folder_path(&self, mut id: Option<i64>) -> Option<String> {
        let mut parts = Vec::new();
        // At most 32 deep: a damaged database may have a folder inside itself.
        while let Some(f) = id.filter(|_| parts.len() < 32).and_then(|id| self.folders.iter().find(|f| f.id == id)) {
            parts.push(f.name.as_str());
            id = f.parent_id;
        }
        parts.reverse();
        (!parts.is_empty()).then(|| parts.join(" / "))
    }
}

/// `item` columns: id, name, file_path, file_hash, folder_id.
type ItemRow = (i64, String, Option<String>, Option<String>, Option<i64>);

pub struct FolderLibrary {
    db_path: PathBuf,
    data_dir: PathBuf,
    /// Images keeps OpenLP's schema version row (`metadata.version = 4`); the others have none.
    schema_version: Option<i64>,
}

impl FolderLibrary {
    pub fn open(db_path: &Path, data_dir: &Path, schema_version: Option<i64>) -> Self {
        Self { db_path: db_path.to_path_buf(), data_dir: data_dir.to_path_buf(), schema_version }
    }

    fn read(&self) -> Result<Option<Connection>> {
        if !self.db_path.exists() {
            return Ok(None);
        }
        let c = Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(Some(c))
    }

    /// Open for writing, creating the database with OpenLP's schema when it doesn't exist yet.
    fn write(&self) -> Result<Connection> {
        if let Some(dir) = self.db_path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let fresh = !self.db_path.exists();
        let conn = Connection::open(&self.db_path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // OpenLP (SQLAlchemy on SQLite) doesn't enforce foreign keys and leaves rows with
        // folder_id 0; behave the same so such rows never block a change.
        conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS folder (
                id INTEGER NOT NULL, name VARCHAR(255) NOT NULL, parent_id INTEGER,
                PRIMARY KEY (id), FOREIGN KEY(parent_id) REFERENCES folder (id));
             CREATE INDEX IF NOT EXISTS ix_folder_name ON folder (name);
             CREATE TABLE IF NOT EXISTS item (
                id INTEGER NOT NULL, name VARCHAR(255) NOT NULL, file_path VARCHAR(255),
                file_hash VARCHAR(255), folder_id INTEGER,
                PRIMARY KEY (id), FOREIGN KEY(folder_id) REFERENCES folder (id));
             CREATE INDEX IF NOT EXISTS ix_item_name ON item (name);",
        )?;
        // An older database: `item` is there without the columns that came with folders.
        for (column, kind) in [("file_path", "VARCHAR(255)"), ("file_hash", "VARCHAR(255)"), ("folder_id", "INTEGER REFERENCES folder (id)")] {
            if !has_item_column(&conn, column) {
                conn.execute_batch(&format!("ALTER TABLE item ADD COLUMN {column} {kind};"))?;
            }
        }
        if let (true, Some(v)) = (fresh, self.schema_version) {
            // What OpenLP's DBManager writes for a new database, so it doesn't try to upgrade it.
            conn.execute_batch(r#"CREATE TABLE IF NOT EXISTS metadata ("key" VARCHAR(64) NOT NULL, value TEXT, PRIMARY KEY ("key"));"#)?;
            conn.execute("INSERT OR REPLACE INTO metadata (key, value) VALUES ('version', ?1)", [v.to_string()])?;
        }
        Ok(conn)
    }

    pub fn tree(&self) -> Result<LibraryTree> {
        let Some(conn) = self.read()? else { return Ok(LibraryTree::default()) };
        let mut out = LibraryTree::default();
        // An older database may have no folders yet.
        if let Ok(mut st) = conn.prepare("SELECT id, name, parent_id FROM folder") {
            out.folders = st
                .query_map([], |r| {
                    Ok(LibraryFolder { id: r.get(0)?, name: r.get(1)?, parent_id: r.get::<_, Option<i64>>(2)?.filter(|p| *p != 0) })
                })?
                .filter_map(|r| r.ok())
                .collect();
        }
        out.folders.sort_by(|a, b| natural_key(&a.name).cmp(&natural_key(&b.name)));
        let mut st = conn.prepare(&select_items(&conn))?;
        let rows: Vec<ItemRow> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .filter_map(|r| r.ok())
            .collect();
        let folder_ids: std::collections::HashSet<i64> = out.folders.iter().map(|f| f.id).collect();
        for row in rows {
            out.items.push(self.item_from_row(row, |f| folder_ids.contains(&f)));
        }
        out.items.sort_by(|a, b| natural_key(&a.name).cmp(&natural_key(&b.name)));
        Ok(out)
    }

    fn item_from_row(&self, row: ItemRow, folder_exists: impl Fn(i64) -> bool) -> LibraryItem {
        let (id, name, file_path, hash, folder_id) = row;
        let path = self.resolve(file_path.as_deref().unwrap_or(&name));
        let file_name = file_name_of(&path);
        LibraryItem {
            id,
            name: if file_name.is_empty() { name } else { file_name },
            exists: Path::new(&path).is_file(),
            path,
            // An item whose folder is gone shows at the top level, as in OpenLP.
            folder_id: folder_id.filter(|f| folder_exists(*f)),
            hash: hash.filter(|h| !h.is_empty()),
        }
    }

    fn resolve(&self, raw: &str) -> String {
        // OpenLP's media library also holds addresses ("networkstream:…", "devicestream:…").
        if raw.contains("://") || ["networkstream:", "devicestream:", "optical:"].iter().any(|s| raw.starts_with(s)) {
            return raw.to_string();
        }
        crate::db::songs::resolve_openlp_path(raw, Some(&self.data_dir))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw.to_string())
    }

    /// One item by id: one row read and one file checked (the list asks for every thumbnail by
    /// id, so this must not read and check the whole library each time).
    pub fn get(&self, id: i64) -> Result<Option<LibraryItem>> {
        let Some(conn) = self.read()? else { return Ok(None) };
        let row: Option<ItemRow> = conn
            .query_row(&format!("{} WHERE id = ?1", select_items(&conn)), [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .optional()?;
        Ok(row.map(|row| {
            self.item_from_row(row, |f| {
                conn.query_row("SELECT 1 FROM folder WHERE id = ?1", [f], |_| Ok(())).optional().ok().flatten().is_some()
            })
        }))
    }

    /// Add files the way OpenLP does, into `folder_id` (None = top level). A file already in
    /// the library is skipped (OpenLP refuses it with "An item with that filename already
    /// exists"). Returns the ids of the new items.
    pub fn add_files(&self, paths: &[String], folder_id: Option<i64>) -> Result<Vec<i64>> {
        let conn = self.write()?;
        let mut added = Vec::new();
        for path in paths {
            let path = path.trim();
            if path.is_empty() || !Path::new(path).is_file() {
                continue;
            }
            let exists: i64 = conn.query_row("SELECT COUNT(*) FROM item WHERE file_path = ?1 OR name = ?1", [path], |r| r.get(0))?;
            if exists > 0 {
                continue;
            }
            let hash = crate::db::media::sha256_file(Path::new(path)).ok();
            conn.execute(
                "INSERT INTO item (name, file_path, file_hash, folder_id) VALUES (?1, ?1, ?2, ?3)",
                params![path, hash, folder_id],
            )?;
            added.push(conn.last_insert_rowid());
        }
        Ok(added)
    }

    pub fn add_folder(&self, name: &str, parent_id: Option<i64>) -> Result<i64> {
        let name = name.trim();
        if name.is_empty() {
            return Err(anyhow!("folder name is empty"));
        }
        let conn = self.write()?;
        conn.execute("INSERT INTO folder (name, parent_id) VALUES (?1, ?2)", params![name, parent_id])?;
        Ok(conn.last_insert_rowid())
    }

    pub fn rename_folder(&self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(anyhow!("folder name is empty"));
        }
        self.write()?.execute("UPDATE folder SET name = ?1 WHERE id = ?2", params![name, id])?;
        Ok(())
    }

    /// Move items into a folder (None = top level), like dragging them in OpenLP's list.
    pub fn move_items(&self, ids: &[i64], folder_id: Option<i64>) -> Result<()> {
        let conn = self.write()?;
        for id in ids {
            conn.execute("UPDATE item SET folder_id = ?1 WHERE id = ?2", params![folder_id, id])?;
        }
        Ok(())
    }

    /// Remove items from the library (the files themselves stay where they are).
    pub fn delete_items(&self, ids: &[i64]) -> Result<()> {
        let conn = self.write()?;
        for id in ids {
            conn.execute("DELETE FROM item WHERE id = ?1", [id])?;
        }
        Ok(())
    }

    /// Remove a folder with everything in it, as OpenLP's `recursively_delete_folder`.
    pub fn delete_folder(&self, id: i64) -> Result<()> {
        let conn = self.write()?;
        // The folder and every folder under it, parents before children...
        let mut all = vec![id];
        let mut i = 0;
        while i < all.len() && all.len() < 10_000 {
            let children: Vec<i64> = conn
                .prepare("SELECT id FROM folder WHERE parent_id = ?1")?
                .query_map([all[i]], |r| r.get(0))?
                .filter_map(|r| r.ok())
                .filter(|c| !all.contains(c))
                .collect();
            all.extend(children);
            i += 1;
        }
        // ...removed deepest first, in one transaction.
        let tx = conn.unchecked_transaction()?;
        for fid in all.iter().rev() {
            tx.execute("DELETE FROM item WHERE folder_id = ?1", [fid])?;
            tx.execute("DELETE FROM folder WHERE id = ?1", [fid])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Whether `path` is one of the library's files (used to decide what may be served).
    pub fn contains_path(&self, path: &Path) -> bool {
        let Ok(Some(conn)) = self.read() else { return false };
        let s = path.to_string_lossy();
        let direct: Option<i64> = conn
            .query_row("SELECT id FROM item WHERE file_path = ?1 OR name = ?1 LIMIT 1", [s.as_ref()], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        direct.is_some() || self.tree().map(|t| t.items.iter().any(|i| Path::new(&i.path) == path)).unwrap_or(false)
    }
}

fn has_item_column(conn: &Connection, column: &str) -> bool {
    conn.prepare(&format!("SELECT {column} FROM item LIMIT 0")).is_ok()
}

/// The `ItemRow` columns; the ones an older database doesn't have are NULL.
fn select_items(conn: &Connection) -> String {
    let columns = ["file_path", "file_hash", "folder_id"].map(|c| if has_item_column(conn, c) { c } else { "NULL" });
    format!("SELECT id, name, {} FROM item", columns.join(", "))
}

pub fn file_name_of(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// OpenLP sorts its lists "naturally" (`get_natural_key`): case-insensitive, numbers by value.
pub fn natural_key(s: &str) -> Vec<(u8, u64, String)> {
    let mut out = Vec::new();
    let mut num = String::new();
    let mut text = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            if !text.is_empty() {
                out.push((1, 0, std::mem::take(&mut text)));
            }
            num.push(ch);
        } else {
            if !num.is_empty() {
                out.push((0, num.parse().unwrap_or(u64::MAX), String::new()));
                num.clear();
            }
            text.extend(ch.to_lowercase());
        }
    }
    if !num.is_empty() {
        out.push((0, num.parse().unwrap_or(u64::MAX), String::new()));
    }
    if !text.is_empty() {
        out.push((1, 0, text));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_like_openlp() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("images").join("images.sqlite");
        let a = dir.path().join("a 10.jpg");
        let b = dir.path().join("a 9.png");
        std::fs::write(&a, b"abc").unwrap();
        std::fs::write(&b, b"xyz").unwrap();
        let lib = FolderLibrary::open(&db, dir.path(), Some(4));
        let folder = lib.add_folder("Christmas", None).unwrap();
        let ids = lib
            .add_files(&[a.to_string_lossy().into(), b.to_string_lossy().into(), a.to_string_lossy().into()], Some(folder))
            .unwrap();
        assert_eq!(ids.len(), 2, "the same file is not added twice");
        let tree = lib.tree().unwrap();
        assert_eq!(tree.folders.len(), 1);
        // Natural order: "a 9" before "a 10".
        assert_eq!(tree.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["a 9.png", "a 10.jpg"]);
        assert!(tree.items.iter().all(|i| i.folder_id == Some(folder) && i.exists));
        // The row is what OpenLP 3.1 writes: full path in name and file_path, sha256 hash.
        let conn = Connection::open(&db).unwrap();
        let (name, fp, hash): (String, String, String) = conn
            .query_row("SELECT name, file_path, file_hash FROM item WHERE id = ?1", [ids[0]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        assert_eq!(name, a.to_string_lossy());
        assert_eq!(fp, a.to_string_lossy());
        assert_eq!(hash, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let v: String = conn.query_row("SELECT value FROM metadata WHERE key = 'version'", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "4");
        // Rows OpenLP itself left: a JSON path relative to the Data folder, and folder id 0.
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn.execute(
            r#"INSERT INTO item (name, file_path, folder_id) VALUES ('x.jpg', '{"parts": ["pics", "x.jpg"], "json_meta": {"class": "Path", "version": 1}}', 0)"#,
            [],
        )
        .unwrap();
        let tree = lib.tree().unwrap();
        let x = tree.items.iter().find(|i| i.name == "x.jpg").unwrap();
        assert_eq!(Path::new(&x.path), dir.path().join("pics").join("x.jpg"));
        assert_eq!(x.folder_id, None);
        assert!(!x.exists);
        // get(id) reads one row and gives the same item the full list does.
        for i in &tree.items {
            let g = lib.get(i.id).unwrap().unwrap();
            assert_eq!((&g.name, &g.path, g.folder_id, g.exists, &g.hash), (&i.name, &i.path, i.folder_id, i.exists, &i.hash));
        }
        assert!(lib.get(9999).unwrap().is_none());
        // Moving and deleting.
        lib.move_items(&[ids[0]], None).unwrap();
        assert_eq!(lib.get(ids[0]).unwrap().unwrap().folder_id, None);
        assert!(lib.contains_path(&a));
        let sub = lib.add_folder("Sub", Some(folder)).unwrap();
        let c = dir.path().join("c.gif");
        std::fs::write(&c, b"gif").unwrap();
        lib.add_files(&[c.to_string_lossy().into()], Some(sub)).unwrap();
        lib.delete_folder(folder).unwrap();
        let tree = lib.tree().unwrap();
        assert!(tree.folders.is_empty(), "the folder and its sub-folder are gone");
        assert_eq!(tree.items.len(), 2, "the items in the deleted folders went with them");
    }
}
