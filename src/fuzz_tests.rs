//! Property tests for the parsers outside the song importers (those are in
//! `songimport::fuzz_tests`): Bible references (Bulgarian and English book names), OpenLP lyrics
//! XML and Quick Edit, Planning Center lyrics, theme files (.otz, OpenLP 2 XML themes), service
//! files (.osz / .osj) and zip entry names. Bad input must give an error or nothing, never a
//! panic, in bounded time; what is written must stay readable by OpenLP.

use proptest::prelude::*;
use std::sync::Arc;

use crate::fuzz_util::{bounded, damaged_zip, mutated, zip_of};

// ---------------------------------------------------------------------------------------------
// Bible references

const REFS: &[&str] = &[
    "Йоан 3:16", "1 Кор 13:4-7", "1Коринтяни 13:4", "Йоан 3:16-18,20", "Йоан 3:16-18; 4:1", "Йоан 3:36-4:2", "Псалм 23",
    "Псалм 23-24", "Пс. 119:1–176", "John 3:16–18", "Ps 23", "Gen 1:1-2:3", "Откр 22:21", "Ис 53", "Йоан 3,16", "2 Йн 1",
    "Rev. 1.1", "Мат 5:3-12; 6:9-13; 7:1",
];
const REF_TOKENS: &[&str] = &[":", "-", "–", "—", ",", ";", ".", " ", "0", "00", "9", "-0", "1:", ":1", "::", "--", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "Бит", "1", "2 ", "Йо", "ан"];

/// A small Bible in OpenLP's format: Битие (3 chapters), Псалми (150), Йоан (21).
fn bible_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let c = rusqlite::Connection::open(dir.path().join("Тест.sqlite")).unwrap();
    c.execute_batch(
        "CREATE TABLE metadata (key VARCHAR(255) NOT NULL PRIMARY KEY, value VARCHAR(255));
         CREATE TABLE book (id INTEGER NOT NULL PRIMARY KEY, book_reference_id INTEGER, testament_reference_id INTEGER, name VARCHAR(50));
         CREATE TABLE verse (id INTEGER NOT NULL PRIMARY KEY, book_id INTEGER, chapter INTEGER, verse INTEGER, text TEXT);
         INSERT INTO metadata VALUES ('name', 'Тест');
         INSERT INTO book VALUES (1, 1, 1, 'Битие'), (2, 19, 1, 'Псалми'), (3, 43, 2, 'Йоан');",
    )
    .unwrap();
    let tx = c.unchecked_transaction().unwrap();
    for (book, chapters, verses) in [(1, 3, 20), (2, 150, 12), (3, 21, 30)] {
        for ch in 1..=chapters {
            for v in 1..=verses {
                tx.execute("INSERT INTO verse (book_id, chapter, verse, text) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![book, ch, v, format!("Стих {ch}:{v} думи думи думи")]).unwrap();
            }
        }
    }
    tx.commit().unwrap();
    dir
}

fn bibles() -> &'static (tempfile::TempDir, crate::db::bibles::BibleStore) {
    static B: std::sync::OnceLock<(tempfile::TempDir, crate::db::bibles::BibleStore)> = std::sync::OnceLock::new();
    B.get_or_init(|| {
        let d = bible_dir();
        let s = crate::db::bibles::BibleStore::open(d.path()).unwrap();
        (d, s)
    })
}

fn metrics() -> crate::db::bibles::SlideBoxMetrics {
    crate::db::bibles::SlideBoxMetrics::default_metrics()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn bible_reference_parser_never_panics(s in prop_oneof![mutated(REFS, REF_TOKENS), any::<String>()]) {
        if let Some(p) = crate::db::bibles::parse_bible_reference(&s) {
            prop_assert!(!p.book_query.is_empty());
            prop_assert!(!p.ranges.is_empty());
            for r in &p.ranges {
                prop_assert!(r.start_chapter >= 1 && r.end_chapter >= 1);
            }
        }
    }

    #[test]
    fn bible_lookup_never_panics(s in mutated(REFS, REF_TOKENS), layout in 0..4usize) {
        use crate::model::BibleLayoutStyle::*;
        let layout = [VersePerSlide, VersePerLine, Continuous, ContinuousWholeVerses][layout];
        let (_, store) = bibles();
        let id = store.list()[0].id.clone();
        if let Ok(Some(item)) = store.lookup_reference_styled(&id, &s, layout, &metrics()) {
            let keys = crate::db::bibles::item_verse_keys(&item);
            let again = store.passage_from_keys_dual(&id, None, &keys, layout, &metrics()).unwrap();
            prop_assert!(again.is_some());
            let _ = crate::db::bibles::item_passage_title(&item);
        }
        let _ = store.search_verses(&id, &s, 50);
        let _ = store.search_text(&id, &s, 50);
        let _ = store.web_chapters_for_reference(&id, &s, crate::model::WebBibleMode::Keep);
    }

    #[test]
    fn bible_ids_and_steps_never_panic(book in any::<i64>(), ch in any::<i64>(), v in any::<i64>(), sv in any::<Option<i64>>(), ev in any::<Option<i64>>(), delta in -3i64..=3) {
        let (_, store) = bibles();
        let id = store.list()[0].id.clone();
        let _ = store.lookup_by_ids(&id, book % 5, ch % 200, sv, ev, crate::model::BibleLayoutStyle::VersePerSlide, &metrics());
        let _ = store.lookup_by_ids(&id, book, ch, sv, ev, crate::model::BibleLayoutStyle::Continuous, &metrics());
        let _ = store.passage_from_keys_dual(&id, Some(&id), &[[book % 5, ch % 200, v % 40], [book, ch, v]], crate::model::BibleLayoutStyle::VersePerLine, &metrics());
        let meta = crate::model::BibleVerseRef {
            bible_id: id.clone(), bible_name: "Тест".into(), book_id: book % 5, book_name: "x".into(),
            chapter: ch, verse: v, start_verse: None, second_bible_id: None,
        };
        let _ = store.step_verse(&meta, delta.saturating_mul(if v == i64::MIN { 0 } else { 1 }));
    }
}

/// A reference repeating a whole book many times must not build a gigantic item (it is typed
/// into a search box on a phone, or sent by anyone on the network).
#[test]
fn bible_reference_with_huge_repeats_stays_bounded() {
    let (_, store) = bibles();
    let id = store.list()[0].id.clone();
    let reference = format!("Пс {}", "1-150;".repeat(20_000));
    let n = bounded(20, move || {
        let (_, store) = bibles();
        store
            .lookup_reference_styled(&id, &reference, crate::model::BibleLayoutStyle::VersePerSlide, &metrics())
            .unwrap()
            .map(|i| i.slides.len())
    });
    let _ = store;
    assert!(n.is_none_or(|n| n <= crate::db::bibles::MAX_REFERENCE_VERSES), "{n:?} slides");
}

// ---------------------------------------------------------------------------------------------
// OpenLP lyrics XML (songs.lyrics, custom_slide.text) and Quick Edit

const LYRICS: &[&str] = &[
    "<?xml version='1.0' encoding='UTF-8'?>\n<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[Слава [G]на Бог\n[---]\nред]]></verse><verse type=\"c\" label=\"1\" lang=\"bg\"><![CDATA[Припев{r}x{/r}[--}{--]два]]></verse></lyrics></song>",
    "<song version=\"1.0\"><lyrics><verse label=\"2\" type=\"custom\">plain &amp; text</verse><verse/></lyrics></song>",
    "Plain text lyrics\n\nsecond verse",
];
const LYRICS_TOKENS: &[&str] = &["<verse type=\"v\" label=\"1\">", "</verse>", "]]>", "<![CDATA[", "[---]", "[--}{--]", "{r}", "{/r}", "{st}", "[G]", "[", "]", "type=\"\"", "label=\"\""];

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn lyrics_xml_never_panics(xml in mutated(LYRICS, LYRICS_TOKENS), order in mutated(&["v1 c1 v1 c1", "", "V1 X9 c"], &["v1", "c", " ", "o1", "v99999999999"]), new in mutated(&["нов текст", "a]]>b"], LYRICS_TOKENS), key in mutated(&["v1", "c1", ""], &[])) {
        let verses = crate::xml::parse_openlp_xml(&xml);
        let slides = crate::xml::build_song_slides(7, &xml, &order, Some("f".into()));
        for s in &slides {
            let _ = crate::xml::slide_pages(&s.raw_text);
            let _ = crate::xml::strip_chords(&s.raw_text);
            let _ = crate::xml::remove_format_tags(&s.raw_text);
        }
        let _ = crate::xml::openlp_search_lyrics(&verses);
        // Quick Edit of a song OpenLP can read must leave a song OpenLP can read.
        let updated = crate::xml::update_verse_in_xml(&xml, &key, &new, verses.first().map(|v| v.raw_text.as_str()));
        if crate::xml::openlp_lyrics_readable(&xml) {
            prop_assert!(crate::xml::openlp_lyrics_readable(&updated), "{:?} -> {:?}", xml, updated);
        }
        // Writing parsed verses back always gives readable lyrics with the same verses.
        let fixed: Vec<_> = verses.iter().cloned().map(|mut v| {
            if v.verse_type.trim().is_empty() { v.verse_type = "v".into(); }
            if v.label.trim().is_empty() { v.label = "1".into(); }
            v
        }).collect();
        if !fixed.is_empty() {
            let out = crate::xml::serialize_openlp_xml(&fixed);
            prop_assert!(crate::xml::openlp_lyrics_readable(&out), "{:?}", out);
            let back = crate::xml::parse_openlp_xml(&out);
            prop_assert_eq!(back.len(), fixed.len());
            for (a, b) in fixed.iter().zip(&back) {
                prop_assert_eq!(crate::xml::xml_safe_text(&a.raw_text), b.raw_text.clone());
            }
        }
    }

    #[test]
    fn pco_lyrics_never_panic(s in mutated(&["Verse 1\nСлава на Бог\n\nChorus\nАлилуя\n\n(Repeat)\nVERSE 2:\nx", "<p>Verse</p><br><b>x</b>&amp;&nbsp;&#1040;", "[Verse 1]\nG    C\nline\n{Chorus}\n"], &["Verse", "Chorus", "Bridge", "Tag", "Ending", "<br>", "<p>", "</p>", "&", "&#", "&#x", ";", "\n\n", "  "])) {
        let p = crate::pco_lyrics::parse_pco_lyrics(&s, "Заглавие");
        let _ = p.verse_order(&["Verse 1".into(), "Chorus".into(), s.clone()]);
        let _ = crate::pco_lyrics::lyrics_from_chord_chart(&s);
        let _ = crate::pco_lyrics::html_details_to_text(&s);
        let _ = crate::pco_lyrics::split_authors(&s);
    }
}

#[test]
fn huge_verse_order_stays_bounded() {
    let xml = "<song version=\"1.0\"><lyrics><verse type=\"v\" label=\"1\"><![CDATA[x]]></verse></lyrics></song>";
    let order = "v1 ".repeat(1_000_000);
    let n = bounded(20, move || crate::xml::build_song_slides(1, xml, &order, None).len());
    assert!(n <= crate::xml::MAX_ORDER_SLIDES, "{n} slides");
}

// ---------------------------------------------------------------------------------------------
// Zip entry names (theme files, service files, backups)

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn unsafe_entry_names_are_refused(name in mutated(&["Theme/Theme.json", "a/b/c.png", "..\\x", "C:\\x", "/etc/passwd", "x/../y", "\\\\srv\\share"], &["..", "/", "\\", ":", ".", " ", "\0", "C:", "..."])) {
        if let Some(parts) = crate::otz::safe_entry_parts(&name) {
            for p in &parts {
                prop_assert!(!p.is_empty() && p != "." && p != "..");
                prop_assert!(!p.contains(['/', '\\', ':', '\0']));
                prop_assert!(!p.trim_end_matches(['.', ' ']).is_empty());
            }
            let joined = parts.iter().fold(std::path::PathBuf::from("/base"), |a, p| a.join(p));
            prop_assert!(joined.starts_with("/base"));
            prop_assert!(joined.components().all(|c| !matches!(c, std::path::Component::ParentDir)));
        }
        let _ = crate::backup::restore::classify(&name);
        if crate::backup::restore::safe_component(&name) {
            prop_assert!(!name.contains(['/', '\\']) && name != ".." && name != ".");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Theme files

const THEME_XML: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<theme version="2.0"><name>Стара тема</name><background type="image"><filename>C:\Users\x\bg.jpg</filename><borderColor>#000000</borderColor></background><font type="main"><name>Arial</name><color>#FFFFFF</color><size>40</size><bold>True</bold><italics>False</italics><line_adjustment>0</line_adjustment><shadow shadowColor="#000000" shadowSize="5">True</shadow><outline outlineColor="#000000" outlineSize="2">False</outline><location override="False" x="10" y="10" width="1004" height="690"/></font><font type="footer"><name>Arial</name><color>#FFFFFF</color><size>12</size></font><display><horizontalAlign>2</horizontalAlign><verticalAlign>1</verticalAlign><slideTransition>False</slideTransition></display></theme>"##;
const THEME_JSON: &str = r##"{"background_border_color": "#000000", "background_color": "#1a2b3c", "background_direction": "vertical", "background_end_color": "#000000", "background_filename": {"__Path__": ["bg.png"]}, "background_source": null, "background_start_color": "#000000", "background_type": "image", "display_horizontal_align": 0, "display_slide_transition": false, "display_vertical_align": 0, "font_footer_bold": false, "font_footer_color": "#FFFFFF", "font_footer_height": 78, "font_footer_name": "Arial", "font_footer_size": 12, "font_main_bold": true, "font_main_color": "#FFFFFF", "font_main_name": "Arial", "font_main_size": 40, "font_main_shadow": true, "font_main_shadow_size": 5, "theme_name": "Нова тема"}"##;

fn theme_store() -> (tempfile::TempDir, crate::db::themes::ThemeStore) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("themes")).unwrap();
    let store = crate::db::themes::ThemeStore::open(&dir.path().join("themes")).unwrap();
    (dir, store)
}

/// Every file under `dir`, with its bytes.
fn snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.clone(), std::fs::read(&p).unwrap_or_default());
            }
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn xml_theme_conversion_never_panics(xml in mutated(&[THEME_XML], &["<theme version=\"\">", "version=\"1.9\"", "version=\"NaN\"", "version=\"inf\"", "<name></name>", "<name>..</name>", "<name>a/b</name>", "<size>-1</size>", "<size>99999999999999999999</size>", "#GGGGGG", "True", "False", "<font type=\"main\">"])) {
        if let Ok((name, doc)) = crate::otz::xml_theme_to_json(&xml) {
            prop_assert!(crate::db::themes::sanitize_theme_name(&name).is_ok());
            let json = crate::otz::py_json_dumps(&doc);
            prop_assert!(serde_json::from_str::<serde_json::Value>(&json).is_ok(), "{}", json);
        }
    }

    #[test]
    fn otz_import_never_panics_or_writes_outside(
        json in mutated(&[THEME_JSON], &["\"theme_name\": \"\"", "\"theme_name\": \"..\"", "\"theme_name\": \"../x\"", "{\"__Path__\": [\"..\", \"x\"]}", "{\"__Path__\": []}", "null", "[]", "{}", "1e999", "-0", "\\u0000", "\\ud800"]),
        names in prop::sample::subsequence(vec!["Нова тема/Нова тема.json", "Нова тема/bg.png", "../evil.json", "Нова тема/../../evil.png", "C:/x.json", "a/b/c/d/e.json", "Нова тема.png", "Other/Other.xml"], 1..4),
        xml in any::<bool>(),
        deflate in any::<bool>(),
        mode in 0..4usize,
    ) {
        let (dir, store) = theme_store();
        let data = dir.path().to_path_buf();
        let png = {
            let mut b = Vec::new();
            image::RgbImage::new(4, 3).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
            b
        };
        let entries: Vec<(&str, Vec<u8>)> = names.iter().map(|n| (*n, if n.ends_with(".png") { png.clone() } else if xml || n.ends_with(".xml") { THEME_XML.as_bytes().to_vec() } else { json.as_bytes().to_vec() })).collect();
        let refs: Vec<(&str, &[u8])> = entries.iter().map(|(n, b)| (*n, b.as_slice())).collect();
        let z = zip_of(&refs, deflate);
        let mode = [crate::otz::OnConflict::Ask, crate::otz::OnConflict::Replace, crate::otz::OnConflict::Skip, crate::otz::OnConflict::Rename("Друга".into())][mode].clone();
        let before = snapshot(&data);
        let out = crate::otz::import_otz(&store, &data, std::io::Cursor::new(z.clone()), &mode);
        let after = snapshot(&data);
        // Nothing outside the themes folder (and OpenWorship's own folders) is written.
        for p in after.keys() {
            let rel = p.strip_prefix(&data).unwrap();
            prop_assert!(rel.starts_with("themes") || rel.to_string_lossy().starts_with("openworship"), "wrote {}", rel.display());
        }
        if out.status == crate::otz::Status::Error {
            prop_assert!(before == after, "a failed import changed files: {:?}", out.error);
        }
        // Every theme it wrote is OpenLP 3 JSON with a name and a valid folder name.
        for (p, b) in &after {
            if p.extension().is_some_and(|e| e == "json") && p.strip_prefix(&data).unwrap().starts_with("themes") {
                let v: serde_json::Value = serde_json::from_slice(b).map_err(|e| TestCaseError::fail(format!("{}: {e}", p.display())))?;
                prop_assert!(v.get("theme_name").and_then(|n| n.as_str()).is_some_and(|n| crate::db::themes::sanitize_theme_name(n).is_ok()));
            }
        }
        // And a damaged copy of the same file.
        let (dir2, store2) = theme_store();
        let data2 = dir2.path().to_path_buf();
        let damaged = bounded(10, move || {
            use proptest::strategy::ValueTree;
            let mut runner = proptest::test_runner::TestRunner::deterministic();
            damaged_zip(z).new_tree(&mut runner).unwrap().current()
        });
        let _ = crate::otz::import_otz(&store2, &data2, std::io::Cursor::new(damaged), &crate::otz::OnConflict::Replace);
    }
}

// ---------------------------------------------------------------------------------------------
// Service files

const OSJ: &str = r#"[{"openlp_core": {"lite-service": false, "service-theme": "Тема", "openlp-servicefile-version": 3}},
 {"serviceitem": {"header": {"name": "songs", "plugin": "songs", "theme": null, "title": "Нова песен", "footer": ["Нова песен", "Автор"], "type": 1, "audit": ["Нова песен", ["Автор"], "", ""], "notes": "бележка", "from_plugin": false, "capabilities": [2, 1, 5, 8, 9, 13, 15], "search": "", "data": {"title": "нова песен@", "alternate_title": "", "authors": "Автор", "ccli_number": "", "copyright": ""}, "xml_version": "<?xml version='1.0' encoding='UTF-8'?>\n<song xmlns=\"http://openlyrics.info/namespace/2009/song\" version=\"0.8\"><properties><titles><title>Нова песен</title></titles><verseOrder>v1 c1</verseOrder></properties><lyrics><verse name=\"v1\"><lines>Ред</lines></verse><verse name=\"c1\"><lines>Припев</lines></verse></lyrics></song>", "auto_play_slides_once": false, "auto_play_slides_loop": false, "timed_slide_interval": 0, "start_time": 0, "end_time": 0, "media_length": 0, "theme_overwritten": false, "will_auto_start": false, "processor": null, "metadata": [], "sha256_file_hash": null, "stored_filename": null, "openworship_slide_notes": {"0": "note"}}, "data": [{"title": "Ред", "raw_slide": "Ред", "verseTag": "V1"}, {"title": "Припев", "raw_slide": "Припев", "verseTag": "C1"}]}},
 {"serviceitem": {"header": {"name": "bibles", "type": 1, "title": "Йоан 3:16 Тест", "footer": ["Йоан 3:16", "Тест"], "data": {"bibles": [{"version": "Тест"}, {"version": "Друга"}]}}, "data": [{"title": "Йоан 3:16", "raw_slide": "{su}16{/su}Стих", "verseTag": "3:16"}]}},
 {"serviceitem": {"header": {"name": "custom", "type": 1, "title": "Обяви", "footer": ["Обяви "]}, "data": [{"title": "x", "raw_slide": "Добре дошли"}]}},
 {"serviceitem": {"header": {"name": "images", "type": 2, "title": "Снимки", "background_audio": []}, "data": [{"title": "a.png", "path": "/nonexistent/a.png", "image": "/x/thumb.png", "file_hash": "abc"}, {"title": "../../b.png", "path": "../../b.png"}]}},
 {"serviceitem": {"header": {"name": "presentations", "type": 3, "title": "Слайдове.pdf", "processor": "Pdf", "stored_filename": "../x.pdf", "sha256_file_hash": "zz"}, "data": [{"title": "Слайдове.pdf", "path": "C:\\x", "display_title": "x", "notes": "n"}]}},
 {"serviceitem": {"header": {"name": "media", "type": 3, "title": "video.mp4"}, "data": [{"path": "/x/video.mp4"}]}}]"#;

fn service_db() -> (tempfile::TempDir, Arc<crate::db::Database>) {
    let dir = tempfile::tempdir().unwrap();
    let data = crate::extras_tests::make_data(dir.path());
    let bd = bible_dir();
    for e in std::fs::read_dir(bd.path()).unwrap().flatten() {
        std::fs::copy(e.path(), data.join("bibles").join(e.file_name())).unwrap();
    }
    let db = Arc::new(crate::db::Database::open(data).unwrap());
    (dir, db)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 120, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn osz_import_never_panics(
        osj in mutated(&[OSJ], &["null", "[]", "{}", "\"songs\"", "\"bibles\"", "\"custom\"", "\"images\"", "1", "-1", "1e400", "\"header\": 5", "\"data\": \"x\"", "\"footer\": [1]", "[[[[[[[[", "]]]]"]),
        // (Nothing the service names is in the zip, and it has no background_audio: those files
        // would be unpacked into OpenWorship's own folder in the user's profile.)
        extra in prop::sample::subsequence(vec!["../../escape.txt", "/abs.png", "C:\\win.png", "q.png", "thumbnails/x.png", "service_data.osd"], 0..4),
        zipped in any::<bool>(),
        add_missing in any::<bool>(),
        local in any::<bool>(),
    ) {
        let (dir, db) = service_db();
        let data = db.data_dir.clone();
        let file = if zipped {
            let mut entries: Vec<(&str, &[u8])> = vec![("service_data.osj", osj.as_bytes())];
            for e in &extra {
                entries.push((e, b"\x89PNG\r\n\x1a\nnot really"));
            }
            zip_of(&entries, true)
        } else {
            osj.into_bytes()
        };
        let songs_before = std::fs::read(data.join("songs/songs.sqlite")).unwrap();
        let res = bounded(30, {
            let db = Arc::clone(&db);
            move || {
                crate::osz::import(&db, std::io::Cursor::new(file), crate::model::BibleLayoutStyle::VersePerSlide, &metrics(), add_missing, local).map(|s| s.items.len())
            }
        });
        let _ = res;
        // The song library is still a database OpenLP can open, with the same tables.
        let c = rusqlite::Connection::open(data.join("songs/songs.sqlite")).unwrap();
        let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        prop_assert_eq!(ok, "ok");
        if !add_missing {
            prop_assert_eq!(std::fs::read(data.join("songs/songs.sqlite")).unwrap(), songs_before);
        }
        drop(dir);
    }

    #[test]
    fn damaged_osz_never_panics(z in damaged_zip(zip_of(&[("service_data.osj", OSJ.as_bytes()), ("q.png", b"x")], true))) {
        let (_dir, db) = service_db();
        bounded(30, move || {
            let _ = crate::osz::import(&db, std::io::Cursor::new(z), crate::model::BibleLayoutStyle::Continuous, &metrics(), true, false);
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Server robustness: a panicking handler and a poisoned lock

#[tokio::test]
async fn a_panicking_handler_answers_500_and_the_server_carries_on() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    let app = axum::Router::new()
        .route("/boom", axum::routing::get(|| async { if true { panic!("index out of bounds") } else { "never" } }))
        .route("/ok", axum::routing::get(|| async { "ok" }))
        .layer(crate::api::catch_panics());
    let r = app.clone().oneshot(Request::get("/boom").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let r = app.oneshot(Request::get("/ok").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_lock_poisoned_by_a_panic_does_not_wedge_the_api() {
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    let env = crate::extras_tests::env();
    *env.state.display_launched_at.lock().unwrap() = Some(std::time::Instant::now());
    // A handler that panics while holding the lock, as a bug would.
    let st = Arc::clone(&env.state);
    let _ = std::thread::spawn(move || {
        let _g = st.display_launched_at.lock().unwrap();
        panic!("bug while holding the lock");
    })
    .join();
    let app = crate::api::router(Arc::clone(&env.state)).layer(MockConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 5000))));
    // This route locks it again (and, launched a moment ago, opens no window).
    let req = Request::post("/api/display/launch")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"left":0,"top":0,"width":800,"height":600,"auto":true}"#))
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let r = app.oneshot(Request::get("/api/state").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
}

// ---------------------------------------------------------------------------------------------
// Songs the import wizard commits (sent by the browser as JSON, so anything)

fn odd_text() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => mutated(&["Слава на Бог", "Amazing Grace", "", " ", "a]]>b", "<x>&amp;", "line\nline\r\nline"], &[]),
        1 => any::<String>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 60, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn committed_songs_are_stored_as_openlp_reads_them(
        songs in proptest::collection::vec(
            (odd_text(), proptest::option::of(odd_text()), proptest::collection::vec((odd_text(), odd_text()), 0..3),
             proptest::collection::vec((odd_text(), odd_text(), odd_text()), 0..4), proptest::option::of(odd_text()),
             proptest::option::of(odd_text()), proptest::option::of(odd_text()), proptest::collection::vec(odd_text(), 0..2)),
            1..4),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let data = crate::extras_tests::make_data(dir.path());
        let db = crate::db::Database::open(data.clone()).unwrap();
        let input: Vec<crate::songimport::ImportedSong> = songs.into_iter().map(|(title, alt, authors, verses, order, copyright, raw, topics)| {
            crate::songimport::ImportedSong {
                title,
                alternate_title: alt,
                authors: authors.into_iter().map(|(name, author_type)| crate::songimport::ImportedAuthor { name, author_type }).collect(),
                topics,
                verses: verses.into_iter().map(|(verse_type, label, text)| crate::songimport::ImportedVerse { verse_type, label, text, lang: None }).collect(),
                verse_order: order,
                copyright,
                raw_lyrics: raw,
                ..Default::default()
            }
        }).collect();
        let results = db.songs.import_songs(&input).unwrap();
        prop_assert_eq!(results.len(), input.len());
        let c = rusqlite::Connection::open(data.join("songs/songs.sqlite")).unwrap();
        let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        prop_assert_eq!(ok, "ok");
        for id in results.iter().filter_map(|r| r.as_ref().ok()) {
            let (title, lyrics, st, sl): (String, String, String, String) = c.query_row(
                "SELECT title, lyrics, search_title, search_lyrics FROM songs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
            prop_assert!(!title.trim().is_empty());
            prop_assert!(crate::xml::openlp_lyrics_readable(&lyrics), "{:?}", lyrics);
            prop_assert!(st.contains('@'));
            let _ = sl;
            // Every author link points at an author, and the author has a display name.
            let orphans: i64 = c.query_row(
                "SELECT COUNT(*) FROM authors_songs a LEFT JOIN authors b ON b.id = a.author_id WHERE a.song_id = ?1 AND (b.id IS NULL OR b.display_name IS NULL OR b.display_name = '')", [id], |r| r.get(0)).unwrap();
            prop_assert_eq!(orphans, 0);
            let editable = db.songs.get_editable(*id).unwrap();
            prop_assert!(editable.is_some());
            prop_assert!(db.songs.get_service_item(*id).unwrap().is_some());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Uploads: the browser's file name must not choose where the server writes

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn upload_file_names_never_escape(name in mutated(&["песен.cho", "../../../../tmp/evil.cho", "C:\\Windows\\x.cho", "..", ".", "a/b/c.cho", ".hidden", "con.cho"], &["..", "/", "\\", ":", "\0", "*", "?", "\"", "<", ">", "|", "%2e%2e", "\u{202e}"])) {
        use axum::body::Body;
        use axum::extract::connect_info::MockConnectInfo;
        use axum::http::Request;
        use tower::ServiceExt;
        let env = crate::extras_tests::env();
        let app = crate::api::router(Arc::clone(&env.state)).layer(MockConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 5000))));
        let uri = format!("/api/songs/import/upload?format=chord_pro&name={}", urlencoding::encode(&name));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (status, body) = rt.block_on(async {
            let r = app.oneshot(Request::post(uri).body(Body::from("{title: Песен}\nред")).unwrap()).await.unwrap();
            let status = r.status();
            (status, axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap())
        });
        prop_assert!(status.is_success() || status.is_client_error(), "{status}");
        if status.is_success() {
            let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let file = v["files"][0]["file"].as_str().unwrap_or("").to_string();
            prop_assert!(!file.contains(['/', '\\', ':']) && file != ".." && !file.starts_with('.'), "{file:?}");
        }
        // Nothing was left behind next to the temporary folder.
        let leftovers = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("evil")).count();
        prop_assert_eq!(leftovers, 0);
    }
}
