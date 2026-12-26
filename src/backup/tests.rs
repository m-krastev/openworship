use super::archive::{self, Part};
use super::restore::{self, Group};
use super::*;
use rusqlite::Connection;
use std::io::Write;

const SONGS_SCHEMA: &str = "
CREATE TABLE authors (id INTEGER PRIMARY KEY, first_name TEXT, last_name TEXT, display_name TEXT NOT NULL);
CREATE TABLE songs (id INTEGER PRIMARY KEY, title TEXT NOT NULL, lyrics TEXT NOT NULL);
CREATE TABLE authors_songs (author_id INTEGER, song_id INTEGER);";

struct Env {
    _dir: tempfile::TempDir,
    data: PathBuf,
    folder: PathBuf,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    let folder = dir.path().join("Backups");
    std::fs::create_dir_all(&folder).unwrap();
    for sub in ["songs/audio/7", "custom", "bibles", "themes/Blue", "themes/thumbnails", "alerts"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    let songs = Connection::open(data.join("songs/songs.sqlite")).unwrap();
    songs.execute_batch(SONGS_SCHEMA).unwrap();
    for i in 1..=20 {
        songs.execute("INSERT INTO songs (id, title, lyrics) VALUES (?1, ?2, 'la la')", rusqlite::params![i, format!("Song {i}")]).unwrap();
    }
    drop(songs);
    Connection::open(data.join("custom/custom.sqlite"))
        .unwrap()
        .execute_batch("CREATE TABLE custom_slide (id INTEGER PRIMARY KEY, title TEXT, text TEXT, credits TEXT, theme_name TEXT); INSERT INTO custom_slide (title, text) VALUES ('Welcome', 'x');")
        .unwrap();
    Connection::open(data.join("bibles/KJV.sqlite"))
        .unwrap()
        .execute_batch("CREATE TABLE metadata (key TEXT, value TEXT); CREATE TABLE book (id INTEGER, name TEXT); CREATE TABLE verse (id INTEGER, text TEXT); INSERT INTO verse VALUES (1, 'In the beginning');")
        .unwrap();
    Connection::open(data.join("alerts/alerts.sqlite")).unwrap().execute_batch("CREATE TABLE alerts (id INTEGER, text TEXT);").unwrap();
    std::fs::write(data.join("themes/Blue/Blue.json"), r#"{"theme_name": "Blue"}"#).unwrap();
    std::fs::write(data.join("themes/Blue/sky.jpg"), vec![7u8; 5000]).unwrap();
    std::fs::write(data.join("themes/Blue.png"), vec![1u8; 300]).unwrap();
    std::fs::write(data.join("themes/thumbnails/Blue.png"), vec![1u8; 300]).unwrap();
    std::fs::write(data.join("songs/audio/7/intro.mp3"), vec![3u8; 2000]).unwrap();
    std::fs::write(data.join("openworship_settings.json"), serde_json::to_string(&crate::model::AppSettings::default()).unwrap()).unwrap();
    std::fs::write(data.join("openworship_state.json"), "{}").unwrap();
    std::fs::write(data.join("openworship_pco.json"), r#"{"secret": "do-not-back-up"}"#).unwrap();
    std::fs::write(data.join("2026-12-20 15-30.conf"), "[General]\n").unwrap();
    Env { _dir: dir, data, folder }
}

fn service(e: &Env) -> Arc<BackupService> {
    BackupService::new(e.data.clone(), BackupSettings { folder: Some(e.folder.display().to_string()), ..Default::default() })
}

fn files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

fn entries(path: &Path) -> Vec<String> {
    let z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut v: Vec<String> = z.file_names().map(str::to_string).collect();
    v.sort();
    v
}

fn song_count(data: &Path) -> i64 {
    Connection::open(data.join("songs/songs.sqlite")).unwrap().query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0)).unwrap()
}

/// Give a backup an older name (as if made on an earlier day).
fn backdate(folder: &Path, name: &str, days: i64) -> String {
    let n = names::parse(name).unwrap();
    let older = BackupName { at: n.at - chrono::Duration::days(days), seq: 1 }.file_name();
    std::fs::rename(folder.join(name), folder.join(&older)).unwrap();
    older
}

fn written(o: Outcome) -> String {
    match o {
        Outcome::Written { name, .. } => name,
        other => panic!("expected a backup, got {other:?}"),
    }
}

#[test]
fn a_new_empty_library_is_no_failure_but_a_vanished_one_is() {
    let e = env();
    let empty = e.folder.join("new-data");
    std::fs::create_dir_all(&empty).unwrap();
    let on = BackupSettings { auto: true, folder: Some(e.folder.display().to_string()), ..Default::default() };
    let s = BackupService::new(empty.clone(), on.clone());
    s.ensure_today("start");
    assert!(s.notice().is_none() && s.last_result().is_none(), "nothing to say to a new user");

    let name = written(service(&e).run("start", false).unwrap());
    backdate(&e.folder, &name, 1);
    let s = BackupService::new(empty, on);
    s.ensure_today("start");
    assert!(s.notice().is_some(), "the songs were there before");
}

#[test]
fn copies_a_database_that_is_open_for_writing() {
    let e = env();
    let db = e.data.join("songs/songs.sqlite");
    // Another program (OpenLP) is in the middle of a write that it hasn't committed.
    let writer = Connection::open(&db).unwrap();
    writer.execute_batch("BEGIN; INSERT INTO songs (title, lyrics) VALUES ('half-written', 'x');").unwrap();
    let copy = e.folder.join("copy.sqlite");
    archive::snapshot_db(&db, &copy).unwrap();
    restore::check_database(&copy, "songs/songs.sqlite").unwrap();
    let c = Connection::open(&copy).unwrap();
    assert_eq!(c.query_row("SELECT COUNT(*) FROM songs", [], |r| r.get::<_, i64>(0)).unwrap(), 20, "only committed rows");
    writer.execute_batch("COMMIT").unwrap();

    // And while another connection keeps committing (WAL mode, as a busy database might be).
    writer.execute_batch("PRAGMA journal_mode=WAL").unwrap();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (db2, stop2) = (db.clone(), Arc::clone(&stop));
    let t = std::thread::spawn(move || {
        let w = Connection::open(&db2).unwrap();
        w.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
        let mut n = 0;
        while !stop2.load(std::sync::atomic::Ordering::Relaxed) {
            w.execute("INSERT INTO songs (title, lyrics) VALUES ('new', ?1)", [n.to_string().repeat(200)]).unwrap();
            n += 1;
        }
        n
    });
    for i in 0..5 {
        let copy = e.folder.join(format!("copy{i}.sqlite"));
        archive::snapshot_db(&db, &copy).unwrap();
        restore::check_database(&copy, "songs/songs.sqlite").unwrap();
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(t.join().unwrap() > 0);
}

#[test]
fn writes_one_finished_file_and_nothing_else() {
    let e = env();
    std::fs::write(e.folder.join("my notes.txt"), "mine").unwrap();
    let svc = service(&e);
    let name = written(svc.run("manual", true).unwrap());
    assert!(names::parse(&name).is_some());
    assert_eq!(files(&e.folder), vec![name.clone(), "my notes.txt".to_string()], "no temporary or lock files left");
    let inside = entries(&e.folder.join(&name));
    for f in [
        "manifest.json",
        "README.txt",
        "songs/songs.sqlite",
        "songs/audio/7/intro.mp3",
        "custom/custom.sqlite",
        "bibles/KJV.sqlite",
        "themes/Blue/Blue.json",
        "themes/Blue/sky.jpg",
        "themes/Blue.png",
        "alerts/alerts.sqlite",
        "openworship_settings.json",
        "openworship_state.json",
        "2026-12-20 15-30.conf",
    ] {
        assert!(inside.contains(&f.to_string()), "{f} missing from {inside:?}");
    }
    assert!(!inside.iter().any(|f| f.contains("openworship_pco.json")), "no credentials in backups");
    assert!(!inside.iter().any(|f| f.contains("thumbnails")));
    let (_, m) = restore::open(&e.folder.join(&name)).unwrap();
    assert_eq!(m.parts[&Part::Songs].count, Some(20));
    assert_eq!(m.parts[&Part::Custom].count, Some(1));
    assert_eq!(m.parts[&Part::Themes].count, Some(1));
    assert_eq!(m.parts[&Part::Bibles].count, Some(1));
}

#[test]
fn a_failed_backup_leaves_no_file() {
    let e = env();
    // A "database" that SQLite can't read makes the backup fail half-way.
    std::fs::write(e.data.join("custom/custom.sqlite"), b"this is not a database at all, but long enough to look like one").unwrap();
    let svc = service(&e);
    assert!(svc.run("manual", true).is_err());
    assert!(files(&e.folder).is_empty(), "{:?}", files(&e.folder));
    assert_eq!(svc.last_result().unwrap().outcome, "failed");
}

#[test]
fn a_missing_chosen_folder_is_an_error_not_a_new_folder() {
    let e = env();
    let gone = e.folder.join("MEGA");
    let svc = BackupService::new(e.data.clone(), BackupSettings { folder: Some(gone.display().to_string()), ..Default::default() });
    let err = svc.run("startup", false).unwrap_err().to_string();
    assert!(err.contains("not there"), "{err}");
    assert!(!gone.exists());
    assert!(svc.notice().is_some(), "an automatic backup that failed is shown in the console");
    assert_eq!(svc.notice().unwrap().code, Some("folder_missing"));
    // And automatic tries wait a while (song saves don't each try again).
    assert!(svc.retry_after().is_some());
}

#[test]
fn skips_when_nothing_changed_and_points_to_unchanged_bibles() {
    let e = env();
    let svc = service(&e);
    let first = written(svc.run("manual", true).unwrap());
    let first = backdate(&e.folder, &first, 1);
    // A new day, nothing changed: no new file.
    let svc = service(&e);
    assert!(matches!(svc.run("startup", false).unwrap(), Outcome::Unchanged));
    assert_eq!(files(&e.folder).len(), 1);
    // The service state changing (at every service) is not a change either.
    std::fs::write(e.data.join("openworship_state.json"), r#"{"x": 1}"#).unwrap();
    let svc = service(&e);
    assert!(matches!(svc.run("startup", false).unwrap(), Outcome::Unchanged));

    // A song changes: a new backup, which points to the first one for the unchanged Bibles,
    // song audio and theme pictures instead of copying them again.
    Connection::open(e.data.join("songs/songs.sqlite")).unwrap().execute("UPDATE songs SET title = 'Changed' WHERE id = 3", []).unwrap();
    let svc = service(&e);
    let second = written(svc.run("before_write", false).unwrap());
    let inside = entries(&e.folder.join(&second));
    assert!(inside.contains(&"songs/songs.sqlite".to_string()));
    assert!(!inside.iter().any(|f| f.starts_with("bibles/") || f == "themes/Blue/sky.jpg" || f.starts_with("songs/audio/")), "{inside:?}");
    let (_, m) = restore::open(&e.folder.join(&second)).unwrap();
    assert_eq!(m.parts[&Part::Bibles].stored_in.as_deref(), Some(first.as_str()));
    assert_eq!(m.parts[&Part::ThemeFiles].stored_in.as_deref(), Some(first.as_str()));
    assert_eq!(m.parts[&Part::SongAudio].stored_in.as_deref(), Some(first.as_str()));
    // Today's backup is there now: the next automatic check does nothing.
    assert!(matches!(svc.run("scheduled", false).unwrap(), Outcome::Exists));

    // The Bible changes: in the next backup again.
    Connection::open(e.data.join("bibles/KJV.sqlite")).unwrap().execute("INSERT INTO verse VALUES (2, 'x')", []).unwrap();
    let second = backdate(&e.folder, &second, 1);
    let _ = second;
    let third = written(service(&e).run("startup", false).unwrap());
    assert!(entries(&e.folder.join(&third)).contains(&"bibles/KJV.sqlite".to_string()));
}

#[test]
fn pruning_deletes_only_our_own_old_backups() {
    let e = env();
    let svc = BackupService::new(
        e.data.clone(),
        BackupSettings { folder: Some(e.folder.display().to_string()), keep: 3, keep_monthly: false, ..Default::default() },
    );
    // The holder of the Bibles, made long ago.
    let holder = backdate(&e.folder, &written(svc.run("manual", true).unwrap()), 400);
    // Other people's files that look a bit like ours.
    let others = [
        "OpenWorship backup 2020-01-01 0900.zip.bak",
        "OpenWorship backup 2020-01-01 0900 (1).zip",
        "openworship backup 2020-01-01 0900.zip",
        "Copy of OpenWorship backup 2020-01-01 0900.zip",
        "OpenWorship backup 2020-01-03 0900.ZIP",
        "family photos.zip",
    ];
    for o in others {
        std::fs::write(e.folder.join(o), "not ours").unwrap();
    }
    std::fs::create_dir(e.folder.join("OpenWorship backup 2020-01-02 0900.zip")).unwrap();
    // Small backups that only point to the holder for the Bibles.
    let mut made = Vec::new();
    for day in (1..=6).rev() {
        Connection::open(e.data.join("songs/songs.sqlite")).unwrap().execute("UPDATE songs SET title = ?1 WHERE id = 1", [format!("v{day}")]).unwrap();
        let n = written(svc.run("manual", true).unwrap());
        made.push(backdate(&e.folder, &n, day));
    }
    let left = files(&e.folder);
    for o in others {
        assert!(left.contains(&o.to_string()), "{o} must stay");
    }
    assert!(left.contains(&"OpenWorship backup 2020-01-02 0900.zip".to_string()), "a folder with our name stays");
    assert!(left.contains(&holder), "the backup holding the Bibles stays while newer ones point to it");
    // The newest 3 of ours (pruning ran after each backup, before it was back-dated: the last
    // run kept the 3 newest at that time).
    let ours: Vec<&String> = left.iter().filter(|n| names::parse(n).is_some() && e.folder.join(n).is_file()).collect();
    assert_eq!(ours.len(), 4, "{ours:?}");
    // Unfinished files of our own, old ones removed; others' temp files stay.
    let stale = e.folder.join(names::temp_name("OpenWorship backup 2020-01-01 0900.zip"));
    std::fs::write(&stale, "half").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    std::fs::File::options().write(true).open(&stale).unwrap().set_modified(old).unwrap();
    std::fs::write(e.folder.join("~$report.docx"), "word lock file").unwrap();
    svc.run("manual", true).unwrap();
    assert!(!stale.exists());
    assert!(e.folder.join("~$report.docx").exists());
}

#[test]
fn restores_songs_after_one_was_deleted() {
    let e = env();
    let svc = service(&e);
    let name = written(svc.run("manual", true).unwrap());
    let name = backdate(&e.folder, &name, 1);
    Connection::open(e.data.join("songs/songs.sqlite")).unwrap().execute("DELETE FROM songs WHERE id = 5", []).unwrap();
    std::fs::write(e.data.join("custom/custom.sqlite.keep"), "x").unwrap();
    assert_eq!(song_count(&e.data), 19);
    // OpenLP (or OpenWorship) has the database open while it is restored.
    let open_conn = Connection::open(e.data.join("songs/songs.sqlite")).unwrap();
    let r = svc.restore(&name, &[Group::Songs]).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.changed.contains(&Part::Songs));
    assert_eq!(song_count(&e.data), 20);
    let n: i64 = open_conn.query_row("SELECT COUNT(*) FROM songs WHERE id = 5", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "an open connection sees the restored song too");
    // The song audio (held in that backup) came back too; the safety copy has the state
    // before the restore (19 songs).
    assert!(e.data.join("songs/audio/7/intro.mp3").exists());
    let safety = e.folder.join(&r.safety_backup);
    assert!(safety.exists());
    let (mut z, m) = restore::open(&safety).unwrap();
    assert_eq!(m.reason, "before_restore");
    assert_eq!(m.parts[&Part::Songs].count, Some(19));
    let _ = z.by_name("songs/songs.sqlite").unwrap();
    assert!(!restore::staging_dir(&e.data).exists(), "no scratch folder left in the Data folder");
}

#[test]
fn restores_theme_pictures_from_the_backup_that_holds_them() {
    let e = env();
    let svc = service(&e);
    let first = backdate(&e.folder, &written(svc.run("manual", true).unwrap()), 2);
    std::fs::write(e.data.join("themes/Blue/Blue.json"), r#"{"theme_name": "Blue", "v": 2}"#).unwrap();
    let second = written(service(&e).run("startup", false).unwrap());
    assert!(!entries(&e.folder.join(&second)).contains(&"themes/Blue/sky.jpg".to_string()));
    std::fs::remove_dir_all(e.data.join("themes/Blue")).unwrap();
    let r = svc.restore(&second, &[Group::Themes]).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert!(std::fs::read_to_string(e.data.join("themes/Blue/Blue.json")).unwrap().contains("\"v\": 2"));
    assert_eq!(std::fs::read(e.data.join("themes/Blue/sky.jpg")).unwrap().len(), 5000);
    // Without the holder the definitions still come back, with a warning.
    std::fs::remove_file(e.folder.join(&first)).unwrap();
    std::fs::remove_dir_all(e.data.join("themes/Blue")).unwrap();
    let r = svc.restore(&second, &[Group::Themes]).unwrap();
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
    assert!(e.data.join("themes/Blue/Blue.json").exists());
}

fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn manifest_with(parts: &[Part]) -> Vec<u8> {
    let m = archive::Manifest {
        format: 1,
        app: "OpenWorship".into(),
        app_version: "x".into(),
        created: "2026-12-21T09:30:00+02:00".into(),
        reason: "manual".into(),
        data_dir: "x".into(),
        change_fingerprint: "x".into(),
        parts: parts
            .iter()
            .map(|p| (*p, archive::PartInfo { fingerprint: "f".into(), files: 1, bytes: 1, stored_in: None, count: None }))
            .collect(),
    };
    serde_json::to_vec(&m).unwrap()
}

#[test]
fn refuses_malicious_or_damaged_backups() {
    let e = env();
    let svc = service(&e);
    let before = std::fs::read(e.data.join("songs/songs.sqlite")).unwrap();
    let m = manifest_with(&[Part::Songs, Part::Settings]);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("traversal", zip_with(&[("manifest.json", &m), ("songs/../../evil.txt", b"x")])),
        ("traversal2", zip_with(&[("manifest.json", &m), ("../songs/songs.sqlite", b"x")])),
        ("absolute", zip_with(&[("manifest.json", &m), ("/etc/evil", b"x")])),
        ("drive", zip_with(&[("manifest.json", &m), ("C:/Windows/evil.dll", b"x")])),
        ("backslash", zip_with(&[("manifest.json", &m), ("songs\\..\\..\\evil", b"x")])),
        ("device", zip_with(&[("manifest.json", &m), ("themes/CON/x.json", b"x")])),
        ("no manifest", zip_with(&[("songs/songs.sqlite", b"x")])),
        ("not a database", zip_with(&[("manifest.json", &m), ("songs/songs.sqlite", b"SQLite format 3\0 but then garbage, garbage, garbage")])),
        ("not a zip", b"PK\x03\x04 nope".to_vec()),
    ];
    let mut n = 0;
    for (what, bytes) in &cases {
        n += 1;
        let name = format!("OpenWorship backup 2026-01-{n:02} 0900.zip");
        std::fs::write(e.folder.join(&name), bytes).unwrap();
        let err = svc.restore(&name, &[Group::Songs, Group::Settings]);
        assert!(err.is_err(), "{what} must be refused");
    }
    // A real SQLite file that isn't OpenLP's songs database.
    let other = e.folder.join("other.sqlite");
    Connection::open(&other).unwrap().execute_batch("CREATE TABLE x (y)").unwrap();
    let other_bytes = std::fs::read(&other).unwrap();
    std::fs::write(e.folder.join("OpenWorship backup 2026-02-01 0900.zip"), zip_with(&[("manifest.json", &m), ("songs/songs.sqlite", &other_bytes)])).unwrap();
    let err = svc.restore("OpenWorship backup 2026-02-01 0900.zip", &[Group::Songs]).unwrap_err().to_string();
    assert!(err.contains("no songs table"), "{err}");
    // A zip bomb: claims a small size, unpacks to much more.
    let mut bomb = crate::zip_limits::tests::zeros_zip("songs/songs.sqlite", 3 * crate::zip_limits::MB);
    crate::zip_limits::tests::fake_size(&mut bomb, 1000);
    let mut z = zip::ZipWriter::new_append(std::io::Cursor::new(bomb)).unwrap();
    z.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(&m).unwrap();
    let bomb = z.finish().unwrap().into_inner();
    std::fs::write(e.folder.join("OpenWorship backup 2026-03-01 0900.zip"), bomb).unwrap();
    let err = format!("{:#}", svc.restore("OpenWorship backup 2026-03-01 0900.zip", &[Group::Songs]).unwrap_err());
    assert!(err.contains("more than it says") || err.contains("damaged"), "{err}");
    // Names outside our pattern (or with a path in them) are never opened.
    for bad in ["../Data/songs/songs.sqlite", "x.zip", "OpenWorship backup 2026-03-01 0900.zip/../../x"] {
        assert!(svc.restore(bad, &[Group::Songs]).is_err(), "{bad}");
    }

    // Nothing was changed, no safety copies were made, nothing was written outside.
    assert_eq!(std::fs::read(e.data.join("songs/songs.sqlite")).unwrap(), before);
    assert!(!e.data.parent().unwrap().join("evil.txt").exists());
    assert!(!e.data.join("evil.txt").exists());
    let made: Vec<String> = files(&e.folder).into_iter().filter(|f| f.contains("2026-12") || f.starts_with("~$")).collect();
    assert!(made.is_empty(), "{made:?}");
    assert!(!restore::staging_dir(&e.data).exists());
}

#[test]
fn integrity_check_finds_a_damaged_database() {
    let e = env();
    let db = e.data.join("songs/songs.sqlite");
    restore::check_database(&db, "songs/songs.sqlite").unwrap();
    // An index that doesn't match its table (what a torn write or a bad disk leaves behind).
    let broken = e.folder.join("broken.sqlite");
    std::fs::copy(&db, &broken).unwrap();
    {
        let c = Connection::open(&broken).unwrap();
        c.execute_batch("CREATE INDEX songs_title ON songs(title);").unwrap();
        let table_root: i64 = c.query_row("SELECT rootpage FROM sqlite_master WHERE name = 'authors'", [], |r| r.get(0)).unwrap();
        c.execute_batch(&format!("PRAGMA writable_schema = ON; UPDATE sqlite_master SET rootpage = {table_root} WHERE name = 'songs_title'; PRAGMA writable_schema = OFF;")).unwrap();
    }
    assert!(restore::check_database(&broken, "songs/songs.sqlite").is_err());
}

#[test]
fn entry_names() {
    use restore::{Entry, classify};
    assert_eq!(classify("songs/songs.sqlite").unwrap(), Entry::Part(Part::Songs));
    assert_eq!(classify("themes/Blue/Blue.json").unwrap(), Entry::Part(Part::Themes));
    assert_eq!(classify("themes/Blue/sky.jpg").unwrap(), Entry::Part(Part::ThemeFiles));
    assert_eq!(classify("themes/Blue.png").unwrap(), Entry::Part(Part::ThemeFiles));
    assert_eq!(classify("bibles/Библия (РИ ББД).sqlite").unwrap(), Entry::Part(Part::Bibles));
    assert_eq!(classify("songusage/songusage.sqlite").unwrap(), Entry::Part(Part::Other));
    assert_eq!(classify("2026-12-20 15-30.conf").unwrap(), Entry::Part(Part::Settings));
    assert_eq!(classify("themes/Blue/").unwrap(), Entry::Unknown);
    assert_eq!(classify("songs/other.sqlite").unwrap(), Entry::Unknown);
    assert_eq!(classify("openworship_pco.json").unwrap(), Entry::Unknown);
    for bad in ["../x", "a/../b", "/x", "a//b", "C:x", "a\\b", "themes/a./b", "themes/nul.txt/x", "lpt1", "x\u{1}y", ""] {
        assert!(classify(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn settings_are_kept_from_phones() {
    // update_settings (PUT /api/settings, allowed from phones) leaves the backup settings alone.
    let e = env();
    let data = e.folder.join("EmptyData");
    for sub in ["songs", "bibles", "custom", "songusage", "themes", "alerts", "media", "images", "presentations"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
    }
    let db = Arc::new(crate::db::Database::open(data).unwrap());
    let state = crate::state::AppState::new(db, crate::mpv::MpvController::new(), 0);
    let mine = BackupSettings { folder: Some(e.folder.display().to_string()), keep: 12, ..Default::default() };
    state.set_backup_settings(mine.clone());
    let mut s = state.get_settings();
    s.backup = BackupSettings { folder: Some("/tmp/elsewhere".into()), keep: 1, auto: false, ..Default::default() };
    state.update_settings(s);
    assert_eq!(state.get_settings().backup, mine);
}

#[test]
fn overlays_and_slide_items_are_backed_up() {
    let e = env();
    let overlays = r#"{"version": 1, "overlays": [{"id": "o1", "name": "Начало", "items": []}]}"#;
    let slide_items = r#"{"version": 1, "songs": {"7": {"v1": [{"type": "text", "text": "x"}]}}, "custom": {}}"#;
    std::fs::write(e.data.join(crate::overlays::OVERLAYS_FILE), overlays).unwrap();
    std::fs::write(e.data.join(crate::overlays::SLIDE_ITEMS_FILE), slide_items).unwrap();
    let svc = service(&e);
    let name = written(svc.run("manual", true).unwrap());
    let inside = entries(&e.folder.join(&name));
    assert!(inside.contains(&crate::overlays::OVERLAYS_FILE.to_string()), "{inside:?}");
    assert!(inside.contains(&crate::overlays::SLIDE_ITEMS_FILE.to_string()), "{inside:?}");
    use restore::{Entry, classify};
    assert_eq!(classify(crate::overlays::OVERLAYS_FILE).unwrap(), Entry::Part(Part::Settings));
    assert_eq!(classify(crate::overlays::SLIDE_ITEMS_FILE).unwrap(), Entry::Part(Part::Songs));
}

#[test]
fn openworship_song_sidecars_are_backed_up_with_the_songs() {
    let e = env();
    let sidecars = ["openworship_favourites.json", "openworship_slide_notes.json"];
    for f in sidecars {
        std::fs::write(e.data.join(f), r#"{"version": 1}"#).unwrap();
        assert_eq!(restore::classify(f).unwrap(), restore::Entry::Part(Part::Songs), "{f}");
    }
    let svc = service(&e);
    let name = written(svc.run("manual", true).unwrap());
    let inside = entries(&e.folder.join(&name));
    for f in sidecars {
        assert!(inside.contains(&f.to_string()), "{f} missing from {inside:?}");
    }
}

#[test]
fn service_templates_are_backed_up_and_come_back() {
    let e = env();
    let dir = e.data.join(archive::TEMPLATES);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("Неделя сутрин.osz"), "the template").unwrap();
    std::fs::write(dir.join(".half.osz"), "x").unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    let svc = service(&e);
    let name = written(svc.run("manual", true).unwrap());
    let inside = entries(&e.folder.join(&name));
    let ours: Vec<&String> = inside.iter().filter(|f| f.starts_with(archive::TEMPLATES)).collect();
    assert_eq!(ours, ["openworship_service_templates/Неделя сутрин.osz"]);

    std::fs::remove_dir_all(&dir).unwrap();
    let r = svc.restore(&name, &[restore::Group::Settings]).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(std::fs::read_to_string(dir.join("Неделя сутрин.osz")).unwrap(), "the template");
}

/// A small backup file of our own, made `days` ago, whose parts are held by other backups.
fn pointing_backup(folder: &Path, days: i64, holders: &[(Part, &str)]) -> String {
    let at = (Local::now() - chrono::Duration::days(days)).naive_local();
    let name = BackupName { at: at.with_second(0).unwrap().with_nanosecond(0).unwrap(), seq: 1 }.file_name();
    let mut m: archive::Manifest = serde_json::from_slice(&manifest_with(&[])).unwrap();
    for (part, holder) in holders {
        m.parts.insert(*part, archive::PartInfo { fingerprint: "f".into(), files: 1, bytes: 1, stored_in: Some(holder.to_string()), count: None });
    }
    std::fs::write(folder.join(&name), zip_with(&[("manifest.json", &serde_json::to_vec(&m).unwrap())])).unwrap();
    name
}
use chrono::Timelike;

fn keep_three() -> BackupSettings {
    BackupSettings { keep: 3, keep_monthly: false, ..Default::default() }
}

#[test]
fn pruning_keeps_holders_of_holders() {
    let e = env();
    // B3 (kept) points to A1 for its Bibles, A1 points to A0 for the theme pictures: both stay.
    let a0 = pointing_backup(&e.folder, 400, &[]);
    let a1 = pointing_backup(&e.folder, 300, &[(Part::ThemeFiles, &a0)]);
    let lone = pointing_backup(&e.folder, 350, &[]);
    let b1 = pointing_backup(&e.folder, 3, &[]);
    let b2 = pointing_backup(&e.folder, 2, &[]);
    let b3 = pointing_backup(&e.folder, 1, &[(Part::Bibles, &a1), (Part::SongAudio, "OpenWorship backup 2001-01-01 0900.zip")]);
    let removed = prune(&e.folder, &keep_three()).unwrap();
    assert_eq!(removed, vec![lone.clone()]);
    let left = files(&e.folder);
    for n in [&a0, &a1, &b1, &b2, &b3] {
        assert!(left.contains(n), "{n} must stay: {left:?}");
    }
    // A loop of holders (a hand-edited manifest) doesn't hang.
    let c0 = pointing_backup(&e.folder, 500, &[(Part::Bibles, &b3)]);
    let _ = pointing_backup(&e.folder, 0, &[(Part::Bibles, &c0)]);
    assert!(prune(&e.folder, &keep_three()).is_ok());
    assert!(files(&e.folder).contains(&c0));
}

#[cfg(unix)]
#[test]
fn pruning_stops_when_a_kept_backup_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;
    let e = env();
    let a0 = pointing_backup(&e.folder, 400, &[]);
    let a1 = pointing_backup(&e.folder, 300, &[(Part::ThemeFiles, &a0)]);
    let lone = pointing_backup(&e.folder, 350, &[]);
    pointing_backup(&e.folder, 3, &[]);
    let b2 = pointing_backup(&e.folder, 2, &[]);
    pointing_backup(&e.folder, 1, &[(Part::Bibles, &a1)]);
    let lock = |n: &str, mode| std::fs::set_permissions(e.folder.join(n), std::fs::Permissions::from_mode(mode)).unwrap();
    if std::fs::File::open(e.folder.join(&a1)).is_ok() {
        lock(&a1, 0o000);
        if std::fs::File::open(e.folder.join(&a1)).is_ok() {
            lock(&a1, 0o644);
            eprintln!("running as root: file permissions can't make a backup unreadable here");
            return;
        }
    }
    // The holder A1 is held open by a sync client: what it points to (A0) can't be known, so
    // nothing at all is deleted, not even the backup nobody needs.
    assert!(prune(&e.folder, &keep_three()).is_err());
    lock(&a1, 0o644);
    // A kept backup that can't be read: the same.
    lock(&b2, 0o000);
    assert!(prune(&e.folder, &keep_three()).is_err());
    let left = files(&e.folder);
    assert!(left.contains(&a0) && left.contains(&lone), "{left:?}");
    lock(&b2, 0o644);
    assert_eq!(prune(&e.folder, &keep_three()).unwrap(), vec![lone]);
    assert!(files(&e.folder).contains(&a0));
}

#[test]
fn restores_at_the_same_time_wait_for_each_other() {
    let e = env();
    let svc = service(&e);
    let name = backdate(&e.folder, &written(svc.run("manual", true).unwrap()), 1);
    Connection::open(e.data.join("songs/songs.sqlite")).unwrap().execute("DELETE FROM songs WHERE id > 10", []).unwrap();
    // Two consoles press Restore at once (and a "Back up now" comes in between): each runs
    // as one job, so none takes the other's scratch folder away.
    let threads: Vec<_> = (0..3)
        .map(|i| {
            let (svc, name) = (Arc::clone(&svc), name.clone());
            std::thread::spawn(move || {
                if i == 1 {
                    svc.run("manual", true).map(|_| None)
                } else {
                    svc.restore(&name, &[Group::Songs, Group::Themes]).map(Some)
                }
            })
        })
        .collect();
    for t in threads {
        if let Some(r) = t.join().unwrap().unwrap() {
            assert!(r.errors.is_empty(), "{:?}", r.errors);
            assert!(r.changed.contains(&Part::Songs));
        }
    }
    assert_eq!(song_count(&e.data), 20);
    assert!(!restore::staging_dir(&e.data).exists());
}

#[test]
fn a_write_after_the_small_parts_are_copied_is_not_in_the_backup() {
    let e = env();
    let db = e.data.join("songs/songs.sqlite");
    let n = std::cell::Cell::new(0);
    let exists = |_: &str| false;
    // Called before the Bibles and theme pictures are read: a song save goes on from here.
    let captured = || {
        n.set(n.get() + 1);
        Connection::open(&db).unwrap().execute("DELETE FROM songs WHERE id = 1", []).unwrap();
        std::fs::write(e.data.join("openworship_favourites.json"), "changed after").unwrap();
    };
    std::fs::write(e.data.join("openworship_favourites.json"), "before").unwrap();
    let w = archive::write_backup(&archive::Plan {
        data_dir: &e.data,
        folder: &e.folder,
        final_name: "OpenWorship backup 2026-12-21 0930.zip".into(),
        reason: "before_write",
        theme_files: true,
        previous: None,
        exists: &exists,
        captured: &captured,
    })
    .unwrap();
    assert_eq!(n.get(), 1);
    assert_eq!(w.manifest.parts[&Part::Songs].count, Some(20), "the songs as they were before the save");
    let (mut z, _) = restore::open(&e.folder.join(&w.name)).unwrap();
    let mut fav = String::new();
    std::io::Read::read_to_string(&mut z.by_name("openworship_favourites.json").unwrap(), &mut fav).unwrap();
    assert_eq!(fav, "before");
    assert!(entries(&e.folder.join(&w.name)).contains(&"bibles/KJV.sqlite".to_string()));
}

#[test]
fn the_first_write_of_the_day_waits_only_for_the_small_parts() {
    let e = env();
    let svc = service(&e);
    let started = std::time::Instant::now();
    svc.before_write_wait(std::time::Duration::from_secs(30));
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    {
        let st = svc.status.lock().unwrap();
        let today = Local::now().date_naive();
        assert!(st.captured_day == Some(today) || st.done_day == Some(today), "today's backup has the songs as they were");
    }
    // The backup it started finishes on its own.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !svc.done_today() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(svc.done_today());
    assert_eq!(BackupService::list(&e.folder).unwrap().len(), 1);
    // Later writes don't wait at all.
    let t = std::time::Instant::now();
    svc.before_write_wait(std::time::Duration::from_secs(30));
    assert!(t.elapsed() < std::time::Duration::from_millis(50));

    // A chosen folder that is missing: the write goes on (the backup failed, it's retried later).
    let e2 = env();
    let missing = BackupService::new(e2.data.clone(), BackupSettings { folder: Some(e2.folder.join("gone").display().to_string()), ..Default::default() });
    let t = std::time::Instant::now();
    missing.before_write_wait(std::time::Duration::from_secs(30));
    assert!(t.elapsed() < std::time::Duration::from_secs(10));
    assert!(missing.retry_after().is_some());

    // Choosing another folder after today's backup: the next write backs up into the new folder.
    let other = e.folder.join("moved");
    std::fs::create_dir_all(&other).unwrap();
    svc.set_settings(BackupSettings { folder: Some(other.display().to_string()), ..Default::default() });
    svc.before_write_wait(std::time::Duration::from_secs(30));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !svc.done_today() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(BackupService::list(&other).unwrap().len(), 1, "a backup in the new folder");
}
