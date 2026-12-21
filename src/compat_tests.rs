//! Saving without a change leaves OpenLP's files as they were, byte for byte, and what is
//! written is in the form OpenLP 3 itself writes. Each case here was found by the OpenLP
//! compatibility run on a copy of the church's data (scripts/openlp-compat/run.sh).

use crate::extras_tests::make_data;

fn last_modified(data: &std::path::Path, id: i64) -> String {
    rusqlite::Connection::open(data.join("songs/songs.sqlite"))
        .unwrap()
        .query_row("SELECT COALESCE(last_modified, '') FROM songs WHERE id = ?1", [id], |r| r.get(0))
        .unwrap()
}

fn set_last_modified(data: &std::path::Path, id: i64, when: &str) {
    rusqlite::Connection::open(data.join("songs/songs.sqlite"))
        .unwrap()
        .execute("UPDATE songs SET last_modified = ?1 WHERE id = ?2", rusqlite::params![when, id])
        .unwrap();
}

#[test]
fn a_song_saved_without_a_change_is_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let data = make_data(dir.path());
    let db = crate::db::Database::open(data.clone()).unwrap();
    // As the editor saves it: first one real save (OpenWorship's search columns), then again.
    let song = db.songs.get_editable(12).unwrap().unwrap();
    db.songs.save_song(&song).unwrap();
    set_last_modified(&data, 12, "2020-01-01 10:00:00");
    let song = db.songs.get_editable(12).unwrap().unwrap();
    db.songs.save_song(&song).unwrap();
    assert_eq!(last_modified(&data, 12), "2020-01-01 10:00:00");
    // A real change is saved, and dated.
    let mut changed = song.clone();
    changed.title = "Amazing Grace (2)".into();
    db.songs.save_song(&changed).unwrap();
    assert_ne!(last_modified(&data, 12), "2020-01-01 10:00:00");

    // Quick Edit closed without a change: nothing is written either.
    set_last_modified(&data, 336, "2020-01-01 10:00:00");
    let before: String = rusqlite::Connection::open(data.join("songs/songs.sqlite"))
        .unwrap()
        .query_row("SELECT lyrics FROM songs WHERE id = 336", [], |r| r.get(0))
        .unwrap();
    db.songs.quick_edit_verse(336, "v1", "Първи куплет", Some("Първи куплет")).unwrap();
    let after: String = rusqlite::Connection::open(data.join("songs/songs.sqlite"))
        .unwrap()
        .query_row("SELECT lyrics FROM songs WHERE id = 336", [], |r| r.get(0))
        .unwrap();
    assert_eq!(before, after);
    assert_eq!(last_modified(&data, 336), "2020-01-01 10:00:00");
}

#[test]
fn custom_slides_keep_their_text_and_are_written_as_openlp_writes_them() {
    let dir = tempfile::tempdir().unwrap();
    let data = make_data(dir.path());
    let db = crate::db::Database::open(data.clone()).unwrap();
    let text = |id: i64| -> String {
        rusqlite::Connection::open(data.join("custom/custom.sqlite"))
            .unwrap()
            .query_row("SELECT text FROM custom_slide WHERE id = ?1", [id], |r| r.get(0))
            .unwrap()
    };
    // Stored by an older OpenLP: double-quoted header, <lyrics language="en">.
    let stored = text(5);
    db.custom.update(5, "Обяви", &["Добре дошли".into(), "Молитва".into()], Some(""), Some("")).unwrap();
    assert_eq!(text(5), stored, "unchanged slides keep the stored text");
    db.custom.update(5, "Обяви", &["Добре дошли!".into(), "Молитва".into()], Some(""), Some("")).unwrap();
    // What OpenLP 3.1's CustomXML.extract_xml() gives for these slides (lxml).
    assert_eq!(
        text(5),
        "<?xml version='1.0' encoding='utf-8'?>\n<song version=\"1.0\"><lyrics language=\"en\"><verse type=\"custom\" label=\"1\"><![CDATA[Добре дошли!]]></verse><verse type=\"custom\" label=\"2\"><![CDATA[Молитва]]></verse></lyrics></song>"
    );
    let id = db.custom.create("Нов", &["a ]]> b".into()], None, None).unwrap();
    assert_eq!(
        text(id),
        "<?xml version='1.0' encoding='utf-8'?>\n<song version=\"1.0\"><lyrics language=\"en\"><verse type=\"custom\" label=\"1\"><![CDATA[a ]]]]><![CDATA[> b]]></verse></lyrics></song>"
    );
}

#[test]
fn a_theme_saved_without_a_change_keeps_its_file_and_changes_are_written_like_openlp() {
    let dir = tempfile::tempdir().unwrap();
    let data = make_data(dir.path());
    let theme_dir = data.join("themes/Тъмна");
    std::fs::create_dir_all(&theme_dir).unwrap();
    // OpenLP's own key order and json.dumps style (non-ASCII escaped, floats as 972.0).
    let original = r##"{"background_border_color": "#000000", "background_color": "#000000", "background_direction": "vertical", "background_end_color": "#000000", "background_filename": null, "background_start_color": "#000000", "background_type": "solid", "display_horizontal_align": 0, "display_horizontal_align_footer": 0, "display_slide_transition": false, "display_slide_transition_type": 0, "display_slide_transition_speed": 0, "display_vertical_align": 0, "display_vertical_align_footer": 0, "font_footer_bold": false, "font_footer_color": "#FFFFFF", "font_footer_height": 78, "font_footer_italics": false, "font_footer_name": "Arial", "font_footer_override": false, "font_footer_size": 12, "font_footer_width": 1004, "font_footer_x": 10, "font_footer_y": 690, "font_main_bold": false, "font_main_color": "#FFFFFF", "font_main_height": 972.0, "font_main_italics": false, "font_main_line_adjustment": 0, "font_main_name": "Arial", "font_main_outline": false, "font_main_override": false, "font_main_shadow": true, "font_main_shadow_color": "#000000", "font_main_shadow_size": 5, "font_main_size": 40, "font_main_width": 1004, "font_main_x": 10, "font_main_y": 10, "theme_name": "\u0422\u044a\u043c\u043d\u0430"}"##;
    let json = theme_dir.join("Тъмна.json");
    std::fs::write(&json, original).unwrap();
    let db = crate::db::Database::open(data.clone()).unwrap();
    let theme = db.themes.get("Тъмна").unwrap();
    db.themes.save_theme(&theme).unwrap();
    assert_eq!(std::fs::read_to_string(&json).unwrap(), original);
    // A change: the same file with only that field different.
    let mut t = theme.clone();
    t.font_main_size = 44;
    db.themes.save_theme(&t).unwrap();
    assert_eq!(std::fs::read_to_string(&json).unwrap(), original.replace("\"font_main_size\": 40", "\"font_main_size\": 44"));
}
