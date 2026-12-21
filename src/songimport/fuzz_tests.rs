//! Property tests: every song importer, given a damaged, truncated, re-encoded or random file,
//! returns songs or a clean error — never panics — and whatever songs it returns can be written
//! to songs.sqlite as lyrics OpenLP reads.

use proptest::prelude::*;

use super::*;
use crate::fuzz_util::{bounded, damaged_zip, mutated, mutated_bytes, zip_of};

/// The lyrics written for an imported song must be ones OpenLP can read back, verse for verse.
fn check_writable(songs: &[ImportedSong]) {
    for s in songs {
        let (lyrics, _search) = crate::db::songs::song_lyrics_and_search(s);
        assert!(crate::xml::openlp_lyrics_readable(&lyrics), "unreadable lyrics written for {:?}: {lyrics:?}", s.title);
        let back = crate::xml::parse_openlp_xml(&lyrics);
        if s.raw_lyrics.is_none() {
            assert_eq!(back.len(), s.verses.len(), "verses lost writing {lyrics:?}");
            for (a, b) in s.verses.iter().zip(&back) {
                assert_eq!(crate::xml::xml_safe_text(&a.text), b.raw_text);
            }
        }
        let _ = crate::db::songs::song_search_title(s);
    }
}

fn run(f: impl FnOnce() -> Result<Vec<ImportedSong>, String> + Send + 'static) {
    if let Ok(songs) = bounded(20, f) {
        check_writable(&songs);
    }
}

const CHORDPRO: &[&str] = &[
    "{title: Велик си Ти}\n{subtitle: How Great}\n{composer: Карл}\n{lyricist: Стюарт}\n{meta: topic Хваление}\n{ccli: 14181}\n# c\n\n{c: Куплет 1}\n[G]Господи мой, ко[C]гато\nсъзерцавам [D]всички\n\n{soc}\nТогава [C]пее - [G]Теб\n{eoc}\n\n[G]Когато - [C]из\n{new_song}\n{t:Втора}\nред\n",
    "{start_of_verse: V2}\nline [Am7] - x\n{end_of_verse}\n{start_of_bridge}\nb\n{eob}\n{start_of_tab}\ne|---|\n{end_of_tab}\n",
];
const CHORDPRO_TOKENS: &[&str] = &["{soc}", "{eoc}", "{sov}", "{eov}", "{new_song}", "{title:", "{c:", "{meta:", " - [", "] - ", "{", "}", "#", "{start_of_chorus}", "{x_unknown}"];

const CCLI: &[&str] = &[
    "[File]\r\nType=SongSelect Import File\r\nVersion=3.0\r\n[S A2672885]\r\nTitle=Above All\r\nAuthor=LeBlanc, Lenny | Baloche, Paul\r\nCopyright=1999 Integrity | LenSongs\r\nThemes=Cross/tKingship\r\nKeys=A\r\nFields=Verse 1/tVerse 2/tChorus 1/tMisc 1\r\nWords=Above all/nAbove/tAbove all nature/tCrucified/t(PRE-CHORUS)/nLike a rose\r\n",
    "\u{feff}Велик е нашият Бог\r\n\r\nVerse 1\r\nВелик е\r\nНебето\r\n\r\n\r\nChorus\r\nАлилуя\r\n\r\n\r\nChris Tomlin | Jesse Reeves\r\nCCLI Song # 4348399\r\n© 2004 worshiptogether.com\r\nFor use solely with the SongSelect® Terms of Use.\r\nCCLI License # 1234\r\n",
];
const CCLI_TOKENS: &[&str] = &["[S ", "[S A", "]", "Title=", "Author=", "Fields=", "Words=", "/t", "/n", "CCLI Song #", "CCLI License #", "©", "Verse", "Chorus", "Bridge", "Misc", "(PRE-CHORUS)"];

const OPENLYRICS: &[&str] = &[
    r#"<?xml version="1.0" encoding="UTF-8"?>
<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.8" createdIn="OpenLP 3.1.3">
  <properties><titles><title>Слава</title><title lang="en">Glory</title></titles>
    <authors><author type="words">Иван</author><author type="translation" lang="bg">Петър</author></authors>
    <copyright>2020</copyright><ccliNo>123</ccliNo><verseOrder>v1 c1 v1</verseOrder>
    <songbooks><songbook name="Песни" entry="7"/></songbooks><themes><theme>Хвала</theme></themes>
    <comments><comment>x</comment></comments></properties>
  <format><tags application="OpenLP"><tag name="r"><open>&lt;span&gt;</open><close>&lt;/span&gt;</close></tag></tags></format>
  <lyrics>
    <verse name="v1"><lines>Слава <chord name="G"/>на Бог<br/>и <tag name="r">мир</tag></lines><lines break="optional">b</lines></verse>
    <verse name="c1" lang="bg"><lines><chord root="D" structure="m7">Ал</chord>илуя</lines></verse>
  </lyrics>
</song>"#,
    r#"<song version="0.7"><properties><titles><title>T</title></titles></properties><lyrics><verse name="v1"><lines><line>a</line><line>b</line></lines></verse></lyrics></song>"#,
];
const XML_TOKENS: &[&str] = &["<verse name=\"\">", "<lines>", "</lines>", "<br/>", "<chord name=\"G\"/>", "<tag name=\"x\">", "</tag>", "<title>", "</title>", "xmlns:a=\"b\"", "a:", "<!-- c -->", "<!DOCTYPE x [<!ENTITY e \"y\">]>", "&e;", "<?pi x?>"];

const OPENSONG: &[&str] = &[
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<song>\n  <title>Благодат</title>\n  <author>Джон</author>\n  <copyright>x</copyright>\n  <presentation>V1 C V2 C</presentation>\n  <hymn_number>Песнарка 45</hymn_number>\n  <ccli>22025</ccli>\n  <theme>Бог: Благодат/Спасение</theme>\n  <aka>Amazing Grace</aka>\n  <lyrics>[V1]\n.G          C       G\n Благодат чудесна, Бог|\n спаси\n\n[C]\n Алилуя||\n Слава\n\n[V2]\n2 Втори\n;comment\n---\n</lyrics>\n</song>",
];
const OPENSONG_TOKENS: &[&str] = &["[V", "[C]", "[B1]", "[T]", "[", "]", "\n.", "\n;", "|", "||", "---", "-!!", "\n1", "\n 2", "_"];

const PRO6: &[&str] = &[
    r#"<RVPresentationDocument height="768" width="1024" versionNumber="600" CCLISongTitle="Слава" CCLIAuthor="Иван" CCLISongNumber="7654321" CCLICopyrightYear="2015">
  <array rvXMLIvarName="groups">
    <RVSlideGrouping name="Verse 1"><array rvXMLIvarName="slides">
      <RVDisplaySlide><array rvXMLIvarName="displayElements">
        <RVTextElement><NSString rvXMLIvarName="RTFData">e1xydGYxXGFuc2lcYW5zaWNwZzEyNTJ7XGZvbnR0YmxcZjBcZnN3aXNzIEhlbHZldGljYTt9XGYwXHBhcmQgXHUxMDU3P1x1MTA4Mz9ccGFyIFxsaW5lIHh9</NSString></RVTextElement>
      </array></RVDisplaySlide>
    </array></RVSlideGrouping>
  </array>
</RVPresentationDocument>"#,
    r#"<RVPresentationDocument versionNumber="400"><slides><RVDisplaySlide><displayElements><RVTextElement RTFData="e1xydGYxIEhlbGxvfQ=="/></displayElements></RVDisplaySlide></slides></RVPresentationDocument>"#,
    r#"<RVPresentationDocument versionNumber="500" CCLIArtistCredits="A, B"><groups><RVSlideGrouping name="Chorus"><slides><RVDisplaySlide><displayElements><RVTextElement RTFData="e1xydGYxXGFuc2l7XCdjMFwnZWJ9fQ=="/></displayElements></RVDisplaySlide></slides></RVSlideGrouping></groups></RVPresentationDocument>"#,
];
const PRO_TOKENS: &[&str] = &["versionNumber=\"600\"", "versionNumber=\"\"", "RTFData=\"\"", "RTFData=\"!!!\"", "e1xydGYx", "====", "<RVDisplaySlide>", "<RVTextElement>", "<array rvXMLIvarName=\"slides\">"];

const RTF: &[&str] = &[
    r"{\rtf1\ansi\ansicpg1251\deff0{\fonttbl{\f0\fnil\fcharset204 Arial;}{\f1\fcharset0 Times;}}{\colortbl;\red0\green0\blue0;}\viewkind4\uc1\pard\f0\fs20 \'d1\'eb\'e0\'e2\'e0\par \u1053?\u1072?\line\tab x\~y\-z\_w{\*\generator Msftedit;}{\pict ffd8}\'\par}",
    r"{\rtf1{\field{\*\fldinst HYPERLINK x}{\fldrslt link}}\uc2\u1040??\bin3 abc\par\sect\page\emdash\ldblquote\rquote}",
];
const RTF_TOKENS: &[&str] = &["\\par", "\\'", "\\'e0", "\\u", "\\u-3?", "\\u70000?", "\\uc0", "\\uc9", "\\bin", "\\bin99999999", "{\\*", "\\fcharset204", "\\ansicpg", "\\ansicpg99999", "\\fonttbl", "\\f", "\\f99999999999999999999", "\\", "{", "}", "{{{{{{{{", "}}}}"];

const GENERIC: &[&str] = &[
    "Песен едно\n\nКуплет 1:\nПърви ред\nвтори ред\n\nПрипев\nАлилуя\n\nТекст: Иван Петров\nМузика: Георги\n\u{c}Втора песен\n\n[V2]\nред\n",
    "Title\r\n\r\nVerse\r\nline\r\n\r\n(Chorus 2)\r\nc\r\n",
];
const GENERIC_TOKENS: &[&str] = &["\u{c}", "\n\n", "Припев:", "Куплет 2", "[Chorus]", "V3", "Текст:", "Words:", "Music: ", "Bridge."];

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn chordpro_never_panics(s in mutated(CHORDPRO, CHORDPRO_TOKENS)) {
        run(move || chordpro::parse(&s));
    }

    #[test]
    fn ccli_never_panics(s in mutated(CCLI, CCLI_TOKENS), usr in any::<bool>()) {
        run(move || ccli::parse(if usr { "a.usr" } else { "a.txt" }, &s));
    }

    #[test]
    fn openlyrics_never_panics(s in mutated(OPENLYRICS, XML_TOKENS)) {
        let s2 = s.clone();
        run(move || openlyrics::parse_file(&s).map(|s| vec![s]));
        run(move || openlyrics::parse_service_xml(&s2).map(|s| s.into_iter().collect()));
    }

    #[test]
    fn opensong_never_panics(s in mutated(OPENSONG, OPENSONG_TOKENS)) {
        run(move || opensong::parse(&s));
    }

    #[test]
    fn propresenter_never_panics(s in mutated(PRO6, PRO_TOKENS), cp in prop::sample::select(&["cp1251", "cp1252", "nonsense"][..])) {
        run(move || propresenter::parse("C:\\x\\Song.pro6", &s, cp));
    }

    #[test]
    fn rtf_never_panics(s in mutated(RTF, RTF_TOKENS), cp in prop::sample::select(&["cp1251", "cp1250", "x"][..])) {
        bounded(20, move || rtf::strip_rtf(&s, cp));
    }

    #[test]
    fn generic_text_never_panics(b in mutated_bytes(GENERIC, GENERIC_TOKENS)) {
        run(move || generic::parse("songs.txt", &b, "cp1251"));
    }

    #[test]
    fn text_decoding_never_panics(b in mutated_bytes(GENERIC, &[]), cp in prop::sample::select(&["cp1251", "windows-1250", "latin1", ""][..])) {
        let s = text::decode_text(&b, cp);
        // Valid UTF-8 without a BOM is taken as it is.
        if let Ok(u) = std::str::from_utf8(&b) {
            if !b.starts_with(&[0xEF, 0xBB, 0xBF]) && !b.starts_with(&[0xFF, 0xFE]) && !b.starts_with(&[0xFE, 0xFF]) && !u.contains('\0') {
                prop_assert_eq!(s, u);
            }
        }
    }

    #[test]
    fn every_text_importer_on_any_bytes(b in mutated_bytes(&["{title: x}\n[V1]\nline\n<song><lyrics/></song>\n{\\rtf1 x}"], CHORDPRO_TOKENS)) {
        // The same bytes through each importer, as when the operator picks the wrong format.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("song.txt");
        std::fs::write(&p, &b).unwrap();
        for f in [Format::OpenLyrics, Format::Ccli, Format::ChordPro, Format::OpenSong, Format::Generic, Format::ProPresenter, Format::EasyWorshipService, Format::OpenLp] {
            let p = p.clone();
            let res = bounded(20, move || read_one(f, &p, "cp1251"));
            check_writable(&res.songs);
            prop_assert!(!res.songs.is_empty() || !res.errors.is_empty());
        }
    }

    #[test]
    fn docx_and_odt_never_panic(
        doc in mutated(&[r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>Песен</w:t></w:r></w:p><w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>ред</w:t><w:br w:type="page"/><w:tab/></w:r></w:p></w:body></w:document>"#,
                         r#"<office:document-content xmlns:office="o" xmlns:text="t" xmlns:style="s"><office:automatic-styles><style:style style:name="P1"><style:paragraph-properties fo:break-before="page"/></style:style></office:automatic-styles><office:body><office:text><text:h>Заглавие</text:h><text:p text:style-name="P1">а<text:s text:c="99999999999"/>б<text:tab/><text:line-break/></text:p><text:list><text:list-item><text:p>x</text:p></text:list-item></text:list></office:text></office:body></office:document-content>"#], XML_TOKENS),
        deflate in any::<bool>(),
        odt in any::<bool>(),
    ) {
        let (name, entry) = if odt { ("songs.odt", "content.xml") } else { ("songs.docx", "word/document.xml") };
        let z = zip_of(&[(entry, doc.as_bytes())], deflate);
        run(move || generic::parse(name, &z, "cp1251"));
    }

    #[test]
    fn damaged_zips_never_panic(z in damaged_zip(zip_of(&[("word/document.xml", b"<w:document><w:body><w:p><w:r><w:t>a</w:t></w:r></w:p></w:body></w:document>"), ("content.xml", b"<x/>"), ("main.db", b"SQLite format 3\0")], true))) {
        let z2 = z.clone();
        let z3 = z.clone();
        run(move || generic::parse("a.docx", &z, "cp1251"));
        run(move || generic::parse("a.odt", &z2, "cp1251"));
        run(move || easyworship::read_ewsx(&z3, "cp1251"));
    }
}

/// Inputs built to be slow (quadratic scans, deep nesting, huge counts) must still finish
/// quickly: an import runs on the server, and a stuck one blocks a thread during a service.
#[test]
fn pathological_inputs_finish_quickly() {
    let big = 4 << 20;
    let cases: Vec<(&str, Box<dyn FnOnce() + Send>)> = vec![
        ("chordpro spaced dashes", Box::new(move || { let _ = chordpro::parse(&"x - [G]".repeat(big / 7)); })),
        ("chordpro dash after chord", Box::new(move || { let _ = chordpro::parse(&"[G] - x".repeat(big / 7)); })),
        ("chordpro one long line", Box::new(move || { let _ = chordpro::parse(&"[G]a".repeat(big / 4)); })),
        ("chordpro many tags", Box::new(move || { let _ = chordpro::parse(&"{c: x}\n".repeat(big / 7)); })),
        ("chordpro many songs", Box::new(move || { let _ = chordpro::parse(&"{new_song}\n{t:x}\na\n".repeat(big / 20)); })),
        ("ccli usr many fields", Box::new(move || { let _ = ccli::parse("a.usr", &format!("[S A1]\r\nTitle=x\r\nFields={}\r\nWords={}\r\n", "Verse/t".repeat(big / 16), "a/t".repeat(big / 6))); })),
        ("ccli txt many verses", Box::new(move || { let _ = ccli::parse("a.txt", &"Verse 1\r\nline\r\n\r\n".repeat(big / 20)); })),
        ("rtf deep groups", Box::new(move || { let _ = rtf::strip_rtf(&format!("{}x{}", "{".repeat(big / 2), "}".repeat(big / 2)), "cp1251"); })),
        ("rtf many escapes", Box::new(move || { let _ = rtf::strip_rtf(&format!("{{\\rtf1 {}}}", "\\'e0\\u1040?".repeat(big / 12)), "cp1251"); })),
        ("rtf huge bin", Box::new(move || { let _ = rtf::strip_rtf("{\\rtf1 \\bin99999999999999 x}", "cp1251"); })),
        ("generic many blank lines", Box::new(move || { let _ = generic::parse("a.txt", "\n".repeat(big).as_bytes(), "cp1251"); })),
        ("generic one huge verse", Box::new(move || { let _ = generic::parse("a.txt", "Песен\n\nред\n".repeat(big / 20).as_bytes(), "cp1251"); })),
        ("generic many pages", Box::new(move || { let _ = generic::parse("a.txt", "a\n\nb\n\u{c}".repeat(big / 6).as_bytes(), "cp1251"); })),
        ("generic authors", Box::new(move || { let _ = generic::parse("a.txt", format!("T\n\nx\n\nТекст: {}", "Иван, ".repeat(big / 12)).as_bytes(), "cp1251"); })),
        ("opensong many sections", Box::new(move || { let _ = opensong::parse(&format!("<song><title>x</title><presentation>{}</presentation><lyrics>{}</lyrics></song>", "V1 ".repeat(big / 30), "[V1]\n a\n".repeat(big / 10))); })),
        ("opensong chords", Box::new(move || { let _ = opensong::parse(&format!("<song><title>x</title><lyrics>[V]\n.{}\n {}</lyrics></song>", "G ".repeat(big / 8), "ab".repeat(big / 8))); })),
        ("openlyrics many verses", Box::new(move || { let _ = openlyrics::parse_file(&format!("<song><properties><titles><title>x</title></titles><verseOrder>{}</verseOrder></properties><lyrics>{}</lyrics></song>", "v1 ".repeat(big / 30), "<verse name=\"v1\"><lines>a<br/>b</lines></verse>".repeat(big / 100))); })),
        ("openlyrics many brs", Box::new(move || { let _ = openlyrics::parse_file(&format!("<song><properties><titles><title>x</title></titles></properties><lyrics><verse name=\"v1\"><lines>{}</lines></verse></lyrics></song>", "<br/>".repeat(big / 10))); })),
        ("openlyrics many authors", Box::new(move || { let _ = openlyrics::parse_file(&format!("<song><properties><titles><title>x</title></titles><authors>{}</authors></properties><lyrics><verse name=\"v1\"><lines>a</lines></verse></lyrics></song>", "<author>a</author>".repeat(big / 40))); })),
        ("text decode utf16", Box::new(move || { let _ = text::decode_text(&vec![0u8; big], "cp1251"); })),
        ("chordpro distinct verses", Box::new(move || { let _ = chordpro::parse(&(0..big / 12).map(|i| format!("{i}\n\n")).collect::<String>()); })),
        ("chordpro copyright lines", Box::new(move || { let _ = chordpro::parse(&(0..big / 24).map(|i| format!("{{copyright: c{i}}}\n")).collect::<String>()); })),
        ("chordpro comment lines", Box::new(move || { let _ = chordpro::parse(&"{comment: same note}\n".repeat(big / 22)); })),
        ("chordpro chorus repeats", Box::new(move || { let _ = chordpro::parse(&format!("{{soc}}\nc\n{{eoc}}\n{}", "{chorus}\n".repeat(big / 9))); })),
        ("ccli txt copyright lines", Box::new(move || { let _ = ccli::parse("a.txt", &format!("T\r\n\r\nVerse\r\nx\r\n\r\n{}", (0..big / 12).map(|i| format!("© {i}\r\n")).collect::<String>())); })),
        ("generic distinct verses", Box::new(move || { let _ = generic::parse("a.txt", (0..big / 10).map(|i| format!("{i}\n\n")).collect::<String>().as_bytes(), "cp1251"); })),
        ("author prefixes nested", Box::new(move || { let mut b = SongBuilder::new(); b.parse_author(&"Words: x Music: ".repeat(big / 64), ""); })),
        ("generic author prefix line", Box::new(move || { let _ = generic::parse("a.txt", format!("T\n\nx\n\n{}", "Текст: ".repeat(big / 32)).as_bytes(), "cp1251"); })),
        ("chordpro composer prefixes", Box::new(move || { let _ = chordpro::parse(&format!("{{composer: {}}}\nx\n", "music by ".repeat(big / 36))); })),
        ("generic many labels", Box::new(move || { let _ = generic::parse("a.txt", (0..big / 12).map(|i| format!("V{}\nx{i}\n\n", i % 50)).collect::<String>().as_bytes(), "cp1251"); })),
        ("builder authors", Box::new(move || { let mut b = SongBuilder::new(); b.parse_author(&"a and b & c, ".repeat(big / 40), ""); })),
    ];
    let mut slow = Vec::new();
    for (name, f) in cases {
        let start = std::time::Instant::now();
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bounded(15, f))).is_err() {
            slow.push(name);
        }
        eprintln!("{name}: {:?}", start.elapsed());
    }
    assert!(slow.is_empty(), "too slow or panicked: {slow:?}");
}

/// A value as EasyWorship (or a damaged database) may hold it in any column.
fn any_sql_value() -> impl Strategy<Value = rusqlite::types::Value> {
    use rusqlite::types::Value as V;
    prop_oneof![
        Just(V::Null),
        any::<i64>().prop_map(V::Integer),
        any::<f64>().prop_map(V::Real),
        mutated(&["Велик е Бог", "Chris Tomlin/Jesse Reeves", "© 2004", ""], &[]).prop_map(V::Text),
        proptest::collection::vec(any::<u8>(), 0..40).prop_map(V::Blob),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 120, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn easyworship_folder_never_panics(
        rows in proptest::collection::vec((any_sql_value(), any_sql_value(), any_sql_value(), any_sql_value(), any_sql_value(), mutated(RTF, RTF_TOKENS), any::<bool>()), 0..6),
        garbage in proptest::option::of(proptest::collection::vec(any::<u8>(), 0..2000)),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("Data").join("v6.1").join("Databases").join("Data");
        std::fs::create_dir_all(&sub).unwrap();
        let songs = sub.join("Songs.db");
        let words = sub.join("SongWords.db");
        match &garbage {
            Some(bytes) => {
                std::fs::write(&songs, bytes).unwrap();
                std::fs::write(&words, bytes).unwrap();
            }
            None => {
                let s = rusqlite::Connection::open(&songs).unwrap();
                // Loosely typed like EasyWorship's own tables (SQLite stores what it is given).
                s.execute_batch("CREATE TABLE song (rowid INTEGER PRIMARY KEY, title, author, copyright, vendor_id)").unwrap();
                let w = rusqlite::Connection::open(&words).unwrap();
                w.execute_batch("CREATE TABLE word (song_id, words)").unwrap();
                for (i, (title, author, copyright, vendor, id_val, rtf, rtf_as_blob)) in rows.iter().enumerate() {
                    s.execute("INSERT INTO song (rowid, title, author, copyright, vendor_id) VALUES (?1, ?2, ?3, ?4, ?5)",
                        rusqlite::params![i as i64 + 1, title, author, copyright, vendor]).unwrap();
                    let words_val = if *rtf_as_blob { rusqlite::types::Value::Blob(rtf.clone().into_bytes()) } else { rusqlite::types::Value::Text(rtf.clone()) };
                    w.execute("INSERT INTO word (song_id, words) VALUES (?1, ?2)", rusqlite::params![i as i64 + 1, words_val]).unwrap();
                    w.execute("INSERT INTO word (song_id, words) VALUES (?1, ?2)", rusqlite::params![id_val, words_val]).unwrap();
                }
            }
        }
        let p = dir.path().to_path_buf();
        let res = bounded(30, move || read_one(Format::EasyWorshipDb, &p, "cp1251"));
        check_writable(&res.songs);
    }
}
