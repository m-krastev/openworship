//! Bible importer & standalone Bible onboarding:
//! - Import existing OpenLP `.sqlite` Bibles (validated, safely copied)
//! - Import OSIS XML, Zefania XML, OpenSong XML, and CSV into OpenLP 3-compatible `.sqlite`
//! - Create OpenLP Web Bible `.sqlite` shells (BibleGateway, BibleServer, Crosswalk)

pub mod api;
pub mod books;
pub mod parsers;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};

use crate::model::BibleInfo;

use self::books::CANONICAL_BOOKS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BibleFormat {
    Auto,
    OpenLpSqlite,
    Osis,
    Zefania,
    OpenSong,
    Csv,
}

#[derive(Debug, Clone)]
pub struct ParsedVerse {
    pub chapter: i64,
    pub verse: i64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ParsedBook {
    pub ref_id: i64,
    pub testament_id: i64,
    pub name: String,
    pub verses: Vec<ParsedVerse>,
}

#[derive(Debug, Clone)]
pub struct ParsedBible {
    pub name: Option<String>,
    pub books: Vec<ParsedBook>,
}

/// Sanitize a Bible name or filename stem into a safe `.sqlite` filename (no path traversal,
/// no Windows-illegal characters, no reserved device names).
pub fn sanitize_bible_stem(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let stem = base
        .strip_suffix(".sqlite")
        .or_else(|| base.strip_suffix(".SQLITE"))
        .or_else(|| base.strip_suffix(".xml"))
        .or_else(|| base.strip_suffix(".XML"))
        .or_else(|| base.strip_suffix(".xmm"))
        .or_else(|| base.strip_suffix(".XMM"))
        .or_else(|| base.strip_suffix(".csv"))
        .or_else(|| base.strip_suffix(".CSV"))
        .unwrap_or(base);
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim().to_string();
    let upper = trimmed.to_ascii_uppercase();
    let is_device = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit());
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("alternative_book_names")
        || is_device
    {
        format!("bible-{}", &uuid::Uuid::new_v4().to_string()[..8])
    } else {
        trimmed
    }
}

/// Pick a destination `<bibles_dir>/<stem>.sqlite` that does not silently overwrite an existing
/// file (appending ` (2)`, ` (3)`, ... if needed).
fn unique_sqlite_path(bibles_dir: &Path, stem: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(bibles_dir)
        .with_context(|| format!("Cannot create Bibles folder {}", bibles_dir.display()))?;
    let safe = sanitize_bible_stem(stem);
    let candidate = bibles_dir.join(format!("{safe}.sqlite"));
    if !candidate.exists() {
        return Ok(candidate);
    }
    for n in 2..=999 {
        let next = bibles_dir.join(format!("{safe} ({n}).sqlite"));
        if !next.exists() {
            return Ok(next);
        }
    }
    Ok(bibles_dir.join(format!("{safe}-{}.sqlite", &uuid::Uuid::new_v4().to_string()[..8])))
}

/// Create the exact OpenLP 3 Bible SQLite schema on `conn`.
fn create_openlp_bible_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE metadata (
            key VARCHAR(255) NOT NULL,
            value VARCHAR(255),
            PRIMARY KEY (key)
        );
        CREATE TABLE book (
            id INTEGER NOT NULL,
            book_reference_id INTEGER,
            testament_reference_id INTEGER,
            name VARCHAR(50),
            PRIMARY KEY (id)
        );
        CREATE TABLE verse (
            id INTEGER NOT NULL,
            book_id INTEGER,
            chapter INTEGER,
            verse INTEGER,
            text TEXT,
            PRIMARY KEY (id),
            FOREIGN KEY(book_id) REFERENCES book (id)
        );
        CREATE INDEX idx_verse_lookup ON verse (book_id, chapter, verse);",
    )?;
    Ok(())
}

/// The entries OpenLP writes for every Bible. It reads the copyright and permissions without
/// checking that they are there, so showing a verse from a Bible without them fails in OpenLP.
/// Entries the file already has stay as they are.
fn complete_metadata(conn: &Connection, name: &str) -> rusqlite::Result<()> {
    for (key, value) in [("version", "2"), ("name", name), ("copyright", ""), ("permissions", ""), ("full_license", "")] {
        conn.execute(
            "INSERT INTO metadata (key, value) SELECT ?1, ?2 WHERE NOT EXISTS (SELECT 1 FROM metadata WHERE key = ?1)",
            [key, value],
        )?;
    }
    Ok(())
}

/// Write a `ParsedBible` into a brand-new OpenLP 3-compatible `.sqlite` database in `bibles_dir`.
/// Returns the `BibleInfo` of the created database.
pub fn write_openlp_bible(
    bibles_dir: &Path,
    display_name: &str,
    parsed: &ParsedBible,
) -> Result<BibleInfo> {
    let final_name = display_name.trim();
    if final_name.is_empty() {
        bail!("Bible name cannot be empty");
    }
    let dest = unique_sqlite_path(bibles_dir, final_name)?;
    let tmp = bibles_dir.join(format!(".importing-{}.sqlite.tmp", uuid::Uuid::new_v4()));

    let write_res: Result<(usize, usize)> = (|| {
        let mut conn = Connection::open(&tmp)?;
        conn.execute_batch("PRAGMA synchronous = OFF; PRAGMA journal_mode = MEMORY;")?;
        create_openlp_bible_schema(&conn)?;

        let tx = conn.transaction()?;
        complete_metadata(&tx, final_name)?;

        let mut book_count = 0usize;
        let mut verse_count = 0usize;
        {
            let mut ins_book = tx.prepare(
                "INSERT INTO book (id, book_reference_id, testament_reference_id, name) VALUES (?1, ?2, ?3, ?4)",
            )?;
            let mut ins_verse = tx.prepare(
                "INSERT INTO verse (book_id, chapter, verse, text) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (idx, book) in parsed.books.iter().enumerate() {
                let book_id = (idx as i64) + 1;
                ins_book.execute(params![book_id, book.ref_id, book.testament_id, book.name])?;
                book_count += 1;
                for v in &book.verses {
                    ins_verse.execute(params![book_id, v.chapter, v.verse, v.text])?;
                    verse_count += 1;
                }
            }
        }
        tx.commit()?;
        Ok((book_count, verse_count))
    })();

    let (book_count, verse_count) = match write_res {
        Ok(counts) => counts,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };

    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).context("Failed to finalize imported Bible database");
    }

    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    let id = file_name.trim_end_matches(".sqlite").to_string();
    Ok(BibleInfo {
        id,
        name: final_name.to_string(),
        file_name,
        book_count,
        verse_count,
        download_source: None,
    })
}

/// Validate an uploaded OpenLP `.sqlite` Bible and copy it safely into `bibles_dir`.
pub fn import_openlp_sqlite(
    src_path: &Path,
    bibles_dir: &Path,
    original_filename: &str,
    custom_name: Option<&str>,
) -> Result<BibleInfo> {
    // 1. Verify SQLite header magic bytes before opening
    let mut header = [0u8; 16];
    {
        use std::io::Read;
        let mut f = std::fs::File::open(src_path)?;
        let n = f.read(&mut header)?;
        if n < 16 || &header != b"SQLite format 3\0" {
            bail!("File is not a valid SQLite database");
        }
    }

    // 2. Open read-only and validate OpenLP Bible tables & columns
    let conn = Connection::open_with_flags(
        src_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .context("Could not open SQLite database")?;

    let table_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('book', 'verse')",
            [],
            |r| r.get(0),
        )
        .context("Database is corrupt or unreadable")?;
    if table_count < 2 {
        bail!("Not a valid OpenLP Bible database (missing 'book' or 'verse' table)");
    }

    // Verify expected columns exist by preparing representative queries
    let book_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM book WHERE id IS NOT NULL AND name IS NOT NULL", [], |r| r.get(0))
        .context("Invalid 'book' table structure in SQLite database")?;
    let verse_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM verse WHERE book_id IS NOT NULL AND chapter IS NOT NULL AND verse IS NOT NULL AND text IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .context("Invalid 'verse' table structure in SQLite database")?;

    let db_name: Option<String> = conn
        .query_row("SELECT value FROM metadata WHERE key = 'name' LIMIT 1", [], |r| r.get::<_, String>(0))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let download_source: Option<String> = conn
        .query_row(
            "SELECT value FROM metadata WHERE key = 'download_source' LIMIT 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if book_count == 0 && download_source.is_none() {
        bail!("SQLite Bible database contains no books");
    }
    if verse_count == 0 && download_source.is_none() {
        bail!("SQLite Bible database contains no verses");
    }
    drop(conn);

    // 3. Determine final display name and safe unique destination path
    let stem_source = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(db_name.as_deref())
        .unwrap_or(original_filename);
    let final_name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(db_name.as_deref())
        .map(str::to_string)
        .unwrap_or_else(|| sanitize_bible_stem(original_filename));

    let dest = unique_sqlite_path(bibles_dir, stem_source)?;
    let tmp = bibles_dir.join(format!(".importing-{}.sqlite.tmp", uuid::Uuid::new_v4()));
    std::fs::copy(src_path, &tmp).context("Failed to copy Bible database")?;

    // The name the user gave, and whatever OpenLP needs that the file lacks.
    let completed = (|| {
        let rw = Connection::open(&tmp)?;
        rw.execute(
            "CREATE TABLE IF NOT EXISTS metadata (key VARCHAR(255) NOT NULL PRIMARY KEY, value VARCHAR(255))",
            [],
        )?;
        if let Some(custom) = custom_name.map(str::trim).filter(|s| !s.is_empty()) {
            rw.execute("UPDATE metadata SET value = ?1 WHERE key = 'name'", [custom])?;
        }
        complete_metadata(&rw, &final_name)
    })();
    if let Err(e) = completed {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).context("Could not prepare the Bible database");
    }

    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).context("Failed to finalize Bible database");
    }

    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    let id = file_name.trim_end_matches(".sqlite").to_string();
    Ok(BibleInfo {
        id,
        name: final_name,
        file_name,
        book_count: book_count as usize,
        verse_count: verse_count as usize,
        download_source,
    })
}

/// The text of a Bible file: UTF-8 (or UTF-16 with a byte-order mark), or an old Windows code page,
/// the one its XML declaration names or else Cyrillic when most of its letters aren't English.
fn decode_text(bytes: &[u8]) -> Result<String> {
    use crate::songimport::text::{decode_text, is_supported};
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Ok(decode_text(bytes, ""));
    }
    let Err(e) = std::str::from_utf8(bytes) else { return Ok(decode_text(bytes, "")) };
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).into_owned();
    let declared = head
        .trim_start()
        .strip_prefix("<?xml")
        .and_then(|h| h.split("?>").next())
        .and_then(|h| h.split_once("encoding="))
        .and_then(|(_, v)| v.split(['"', '\'']).nth(1));
    // Real UTF-8 letters before the bad byte, or a file that says so: a damaged file, which would
    // turn into nonsense in any code page.
    let damaged = !bytes[..e.valid_up_to()].is_ascii() || declared.is_some_and(|d| d.eq_ignore_ascii_case("utf-8"));
    if damaged || declared.is_some_and(|d| !is_supported(d)) {
        bail!("The file's text can't be read; save it as UTF-8 and import it again");
    }
    let (mut high, mut latin) = (0usize, 0usize);
    for b in bytes {
        high += usize::from(*b >= 0xC0);
        latin += usize::from(b.is_ascii_alphabetic());
    }
    Ok(decode_text(bytes, declared.unwrap_or(if high > latin { "cp1251" } else { "cp1252" })))
}

/// Import a Bible file from `src_path` (either OpenLP `.sqlite`, OSIS/Zefania/OpenSong `.xml`,
/// or `.csv`) into `bibles_dir`.
pub fn import_bible_file(
    src_path: &Path,
    bibles_dir: &Path,
    original_filename: &str,
    format: BibleFormat,
    custom_name: Option<&str>,
) -> Result<BibleInfo> {
    let bytes = std::fs::read(src_path).context("Could not read uploaded Bible file")?;
    if bytes.is_empty() {
        bail!("Uploaded file is empty");
    }

    let text = decode_text(&bytes);
    let resolved_format = match format {
        BibleFormat::Auto => {
            let start = text.as_ref().map(|t| t.as_bytes()).unwrap_or(&bytes);
            parsers::detect_format(if bytes.starts_with(b"SQLite") { &bytes } else { start }, original_filename)?
        }
        explicit => explicit,
    };

    if resolved_format == BibleFormat::OpenLpSqlite {
        return import_openlp_sqlite(src_path, bibles_dir, original_filename, custom_name);
    }

    let text = &text?;

    let parsed = match resolved_format {
        BibleFormat::Osis => parsers::parse_osis(text)?,
        BibleFormat::Zefania => parsers::parse_zefania(text)?,
        BibleFormat::OpenSong => parsers::parse_opensong(text)?,
        BibleFormat::Csv => parsers::parse_csv(text)?,
        BibleFormat::Auto | BibleFormat::OpenLpSqlite => unreachable!(),
    };

    let display_name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| parsed.name.clone())
        .unwrap_or_else(|| sanitize_bible_stem(original_filename));

    write_openlp_bible(bibles_dir, &display_name, &parsed)
}

/// Normalize and validate a Web Bible provider name.
pub fn normalize_web_source(raw: &str) -> Result<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "biblegateway" | "bible gateway" => Ok("BibleGateway"),
        "bibleserver" | "bible server" => Ok("BibleServer"),
        "crosswalk" | "biblestudytools" => Ok("Crosswalk"),
        other => bail!("Unsupported web Bible source '{other}' (expected BibleGateway, BibleServer, or Crosswalk)"),
    }
}

/// Create an OpenLP 3-compatible Web Bible `.sqlite` shell in `bibles_dir` with the standard 66
/// canonical books so `crate::webbible` can fetch and cache chapters on demand.
pub fn create_web_bible(
    bibles_dir: &Path,
    name: &str,
    source: &str,
    version_code: &str,
) -> Result<BibleInfo> {
    let display_name = name.trim();
    if display_name.is_empty() {
        bail!("Bible name is required");
    }
    let canon_source = normalize_web_source(source)?;
    let code = version_code.trim();
    if code.is_empty() {
        bail!("Version code is required (e.g. BG1940, NIV, ESV, LUT)");
    }
    if code.chars().any(|c| c.is_control() || c == '/' || c == '\\') {
        bail!("Version code contains invalid characters");
    }

    let dest = unique_sqlite_path(bibles_dir, display_name)?;
    let tmp = bibles_dir.join(format!(".importing-{}.sqlite.tmp", uuid::Uuid::new_v4()));

    let write_res: Result<()> = (|| {
        let mut conn = Connection::open(&tmp)?;
        create_openlp_bible_schema(&conn)?;
        let tx = conn.transaction()?;
        complete_metadata(&tx, display_name)?;
        tx.execute("INSERT INTO metadata (key, value) VALUES ('download_source', ?1)", [canon_source])?;
        tx.execute("INSERT INTO metadata (key, value) VALUES ('download_name', ?1)", [code])?;
        {
            let mut ins_book = tx.prepare(
                "INSERT INTO book (id, book_reference_id, testament_reference_id, name) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for b in CANONICAL_BOOKS {
                ins_book.execute(params![b.ref_id, b.ref_id, b.testament_id, b.name])?;
            }
        }
        tx.commit()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).context("Failed to finalize Web Bible database");
    }

    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    let id = file_name.trim_end_matches(".sqlite").to_string();
    Ok(BibleInfo {
        id,
        name: display_name.to_string(),
        file_name,
        book_count: CANONICAL_BOOKS.len(),
        verse_count: 0,
        download_source: Some(canon_source.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::bibles::BibleStore;
    use crate::model::WebBibleMode;

    #[test]
    fn imports_osis_container_and_milestone_and_reloads_store() {
        let dir = tempfile::tempdir().unwrap();
        let bibles_dir = dir.path().join("bibles");
        let store = BibleStore::open(&bibles_dir).unwrap();
        assert!(store.list().is_empty());

        let osis = r#"<?xml version="1.0" encoding="UTF-8"?>
<osis xmlns="http://www.bibletechnologies.net/2003/OSIS/namespace">
  <osisText osisIDWork="KJV">
    <header>
      <work osisWork="KJV"><title>King James Test</title></work>
    </header>
    <div type="book" osisID="Gen">
      <chapter osisID="Gen.1">
        <title>Creation</title>
        <verse osisID="Gen.1.1">In the beginning God created the heaven and the earth.<note>A footnote</note></verse>
      </chapter>
    </div>
    <div type="book" osisID="John">
      <chapter osisID="John.3">
        <verse sID="John.3.16" osisID="John.3.16"/>For God so loved <transChange type="added">the</transChange> world.<verse eID="John.3.16"/>
      </chapter>
    </div>
  </osisText>
</osis>"#;

        let src = dir.path().join("kjv.xml");
        std::fs::write(&src, osis).unwrap();

        let info = import_bible_file(&src, &bibles_dir, "kjv.xml", BibleFormat::Auto, None).unwrap();
        assert_eq!(info.name, "King James Test");
        assert_eq!(info.book_count, 2);
        assert_eq!(info.verse_count, 2);

        // Live reload & verse lookup (both English and Bulgarian reference!)
        store.reload().unwrap();
        assert_eq!(store.list().len(), 1);
        let item = store.lookup_reference(&info.id, "Йоан 3:16").unwrap().unwrap();
        assert_eq!(item.slides.len(), 1);
        assert_eq!(item.slides[0].text, "For God so loved the world.");
        let genesis = store.lookup_reference(&info.id, "Gen 1:1").unwrap().unwrap();
        assert_eq!(genesis.slides[0].text, "In the beginning God created the heaven and the earth.");
    }

    #[test]
    fn imports_zefania_xml() {
        let dir = tempfile::tempdir().unwrap();
        let bibles_dir = dir.path().join("bibles");
        let zef = r#"<?xml version="1.0" encoding="utf-8"?>
<XMLBIBLE biblename="Българска Библия">
  <INFORMATION><title>ББД Тест</title></INFORMATION>
  <BIBLEBOOK bnumber="43" bname="Йоан">
    <CHAPTER cnumber="3">
      <CAPTION>Никодим</CAPTION>
      <VERS vnumber="16">Защото Бог толкова възлюби света.<NOTE>бел.</NOTE></VERS>
      <VERS vnumber="17">Понеже Бог не прати Сина на света да съди света.</VERS>
    </CHAPTER>
  </BIBLEBOOK>
</XMLBIBLE>"#;
        let src = dir.path().join("bbd.xml");
        std::fs::write(&src, zef).unwrap();

        let info = import_bible_file(&src, &bibles_dir, "bbd.xml", BibleFormat::Auto, None).unwrap();
        assert_eq!(info.name, "ББД Тест");
        assert_eq!(info.book_count, 1);
        assert_eq!(info.verse_count, 2);

        let store = BibleStore::open(&bibles_dir).unwrap();
        let item = store.lookup_reference(&info.id, "John 3:16-17").unwrap().unwrap();
        assert_eq!(item.slides.len(), 2);
        assert_eq!(item.slides[0].text, "Защото Бог толкова възлюби света.");
    }

    #[test]
    fn imports_opensong_xml() {
        let dir = tempfile::tempdir().unwrap();
        let bibles_dir = dir.path().join("bibles");
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<bible>
  <b n="Psalms">
    <c n="23">
      <v n="1">The LORD is my shepherd; I shall not want.</v>
    </c>
  </b>
</bible>"#;
        let src = dir.path().join("NIV.xmm");
        std::fs::write(&src, xml).unwrap();

        let info = import_bible_file(&src, &bibles_dir, "NIV.xmm", BibleFormat::Auto, Some("NIV Custom")).unwrap();
        assert_eq!(info.name, "NIV Custom");
        assert_eq!(info.verse_count, 1);

        let store = BibleStore::open(&bibles_dir).unwrap();
        let item = store.lookup_reference(&info.id, "Пс 23:1").unwrap().unwrap();
        assert_eq!(item.slides[0].text, "The LORD is my shepherd; I shall not want.");
    }

    #[test]
    fn imports_csv_with_quotes_and_book_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let bibles_dir = dir.path().join("bibles");
        let csv = "\u{feff}book,chapter,verse,text\n\
                   Genesis,1,1,\"In the beginning, God created \"\"heaven\"\" and earth.\"\n\
                   43,3,16,\"For God so loved the world, that He gave His Son.\"\n";
        let src = dir.path().join("my_bible.csv");
        std::fs::write(&src, csv).unwrap();

        let info = import_bible_file(&src, &bibles_dir, "my_bible.csv", BibleFormat::Auto, None).unwrap();
        assert_eq!(info.name, "my_bible");
        assert_eq!(info.book_count, 2);
        assert_eq!(info.verse_count, 2);

        let store = BibleStore::open(&bibles_dir).unwrap();
        let genesis = store.lookup_reference(&info.id, "Битие 1:1").unwrap().unwrap();
        assert_eq!(genesis.slides[0].text, "In the beginning, God created \"heaven\" and earth.");
        let jn = store.lookup_reference(&info.id, "Йоан 3:16").unwrap().unwrap();
        assert_eq!(jn.slides[0].text, "For God so loved the world, that He gave His Son.");
    }

    #[test]
    fn imports_openlp_sqlite_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let bibles_dir = dir.path().join("bibles");

        // Build a valid source OpenLP sqlite
        let src = dir.path().join("source.sqlite");
        {
            let conn = Connection::open(&src).unwrap();
            create_openlp_bible_schema(&conn).unwrap();
            conn.execute("INSERT INTO metadata VALUES ('name', 'Test SQLite')", []).unwrap();
            conn.execute("INSERT INTO book VALUES (1, 43, 2, 'John')", []).unwrap();
            conn.execute("INSERT INTO verse VALUES (1, 1, 3, 16, 'God so loved the world.')", []).unwrap();
        }

        let first = import_bible_file(&src, &bibles_dir, "../../evil/source.sqlite", BibleFormat::Auto, None).unwrap();
        assert_eq!(first.file_name, "Test SQLite.sqlite");
        // Importing again does not silently overwrite
        let second = import_bible_file(&src, &bibles_dir, "source.sqlite", BibleFormat::Auto, None).unwrap();
        assert_eq!(second.file_name, "Test SQLite (2).sqlite");
        assert!(bibles_dir.join(&first.file_name).exists());
        assert!(bibles_dir.join(&second.file_name).exists());
    }

    #[test]
    fn creates_web_bible_shell_ready_for_on_demand_fetch() {
        let dir = tempfile::tempdir().unwrap();
        let bibles_dir = dir.path().join("bibles");
        let store = BibleStore::open(&bibles_dir).unwrap();

        let info = create_web_bible(&bibles_dir, "Български 1940", "BibleGateway", "BG1940").unwrap();
        assert_eq!(info.book_count, 66);
        assert_eq!(info.verse_count, 0);
        assert_eq!(info.download_source.as_deref(), Some("BibleGateway"));

        store.reload().unwrap();
        let fetches = store.web_chapters_for_reference(&info.id, "Йоан 3:16", WebBibleMode::Keep);
        assert_eq!(fetches.len(), 1);
        assert_eq!(fetches[0].source, "BibleGateway");
        assert_eq!(fetches[0].download_name, "BG1940");
        assert_eq!(fetches[0].book_reference_id, 43);
        assert_eq!(fetches[0].book_name, "John");
        assert_eq!(fetches[0].chapter, 3);
    }

    #[test]
    fn rejects_malformed_xml_and_arbitrary_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let bibles_dir = dir.path().join("bibles");

        // Arbitrary non-Bible SQLite (e.g. songs.sqlite)
        let bad_db = dir.path().join("songs.sqlite");
        {
            let conn = Connection::open(&bad_db).unwrap();
            conn.execute("CREATE TABLE songs (id INTEGER PRIMARY KEY, title TEXT)", []).unwrap();
        }
        assert!(import_bible_file(&bad_db, &bibles_dir, "songs.sqlite", BibleFormat::Auto, None).is_err());

        // Corrupt bytes pretending to be .sqlite
        let junk = dir.path().join("junk.sqlite");
        std::fs::write(&junk, b"not a sqlite file at all").unwrap();
        assert!(import_bible_file(&junk, &bibles_dir, "junk.sqlite", BibleFormat::OpenLpSqlite, None).is_err());

        // Malformed XML
        let bad_xml = dir.path().join("broken.xml");
        std::fs::write(&bad_xml, "<osis><div type=\"book\"><unclosed></osis>").unwrap();
        assert!(import_bible_file(&bad_xml, &bibles_dir, "broken.xml", BibleFormat::Osis, None).is_err());

        // Wrong XML root
        let other_xml = dir.path().join("other.xml");
        std::fs::write(&other_xml, "<html><body>hello</body></html>").unwrap();
        assert!(import_bible_file(&other_xml, &bibles_dir, "other.xml", BibleFormat::Auto, None).is_err());
    }

    fn metadata(dir: &Path, info: &BibleInfo) -> std::collections::BTreeMap<String, String> {
        let c = Connection::open(dir.join(&info.file_name)).unwrap();
        let mut q = c.prepare("SELECT key, value FROM metadata").unwrap();
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect()
    }

    fn import(dir: &Path, name: &str, bytes: &[u8]) -> Result<BibleInfo> {
        let src = dir.join("upload.tmp");
        std::fs::write(&src, bytes).unwrap();
        import_bible_file(&src, &dir.join("bibles"), name, BibleFormat::Auto, None)
    }

    fn verse(dir: &Path, info: &BibleInfo) -> String {
        let c = Connection::open(dir.join("bibles").join(&info.file_name)).unwrap();
        c.query_row("SELECT text FROM verse LIMIT 1", [], |r| r.get(0)).unwrap()
    }

    /// OpenLP shows an error for a verse when these are missing (it reads them unchecked).
    #[test]
    fn every_new_bible_has_the_entries_openlp_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let bibles = tmp.path().join("bibles");
        let made = import(tmp.path(), "a.csv", "Битие,1,1,В начало".as_bytes()).unwrap();
        let web = create_web_bible(&bibles, "Web", "BibleGateway", "BG1940").unwrap();
        // An OpenLP-like file that lacks them, imported again under a name of its own
        let bare = tmp.path().join("bare.sqlite");
        {
            let c = Connection::open(&bare).unwrap();
            create_openlp_bible_schema(&c).unwrap();
            c.execute_batch(
                "INSERT INTO metadata VALUES ('name', 'Old'), ('copyright', 'Kept');
                 INSERT INTO book VALUES (1, 1, 1, 'Genesis'); INSERT INTO verse VALUES (1, 1, 1, 1, 'In');",
            )
            .unwrap();
        }
        let copied = import_openlp_sqlite(&bare, &bibles, "bare.sqlite", Some("New")).unwrap();
        for info in [&made, &web, &copied] {
            let m = metadata(&bibles, info);
            for key in ["version", "name", "copyright", "permissions", "full_license"] {
                assert!(m.contains_key(key), "{} lacks {key}", info.name);
            }
            assert_eq!(m["version"], "2");
        }
        let m = metadata(&bibles, &copied);
        assert_eq!((m["name"].as_str(), m["copyright"].as_str()), ("New", "Kept"));
    }

    #[test]
    fn reads_old_cyrillic_files_and_refuses_damaged_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let cp1251 = |s: &str| -> Vec<u8> {
            s.chars()
                .map(|c| match c {
                    'А'..='я' => (c as u32 - 'А' as u32 + 0xC0) as u8,
                    c => c as u8,
                })
                .collect()
        };
        let csv = import(tmp.path(), "b.csv", &cp1251("Битие,1,1,В начало Бог създаде небето и земята")).unwrap();
        assert_eq!(verse(tmp.path(), &csv), "В начало Бог създаде небето и земята");
        let xml = r#"<?xml version="1.0" encoding="windows-1251"?><XMLBIBLE biblename="Проба"><BIBLEBOOK bnumber="1" bname="Битие"><CHAPTER cnumber="1"><VERS vnumber="1">В начало</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>"#;
        let x = import(tmp.path(), "c.xml", &cp1251(xml)).unwrap();
        assert_eq!((x.name.as_str(), verse(tmp.path(), &x).as_str()), ("Проба", "В начало"));
        let mut broken = "Битие,1,1,В начало ".as_bytes().to_vec();
        broken.push(0xD0);
        assert!(import(tmp.path(), "d.csv", &broken).is_err());
    }

    #[test]
    fn keeps_words_apart_and_unknown_entities_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let z = |t: &str| format!(r#"<XMLBIBLE><BIBLEBOOK bnumber="1" bname="Genesis"><CHAPTER cnumber="1"><VERS vnumber="1">{t}</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>"#);
        let info = import(tmp.path(), "a.xml", z("one<BR/>two&nbsp;three &mdash; four &amp; &odd; five").as_bytes()).unwrap();
        let text = verse(tmp.path(), &info);
        assert!(text.starts_with("one two") && text.ends_with("five"), "{text}");
        let osis = r#"<osis><osisText><div type="book" osisID="Ps"><chapter osisID="Ps.1"><verse osisID="Ps.1.1"><l>Blessed</l><l>is the man</l><lb/>that</verse></chapter></div></osisText></osis>"#;
        let info = import(tmp.path(), "o.xml", osis.as_bytes()).unwrap();
        assert_eq!(verse(tmp.path(), &info), "Blessed is the man that");
    }

    #[test]
    fn books_outside_the_66_get_openlps_numbers() {
        let tmp = tempfile::tempdir().unwrap();
        let info = import(tmp.path(), "t.csv", b"Tobit,1,1,The book\nMade Up,1,1,Text").unwrap();
        let c = Connection::open(tmp.path().join("bibles").join(&info.file_name)).unwrap();
        let mut q = c.prepare("SELECT book_reference_id, testament_reference_id FROM book ORDER BY 1").unwrap();
        let rows: Vec<(i64, i64)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(rows, [(69, 3), (85, 3)]);
    }
}
