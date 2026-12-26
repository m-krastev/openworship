//! Which of the files YouTube has for a video is taken, from what `yt-dlp -J` lists.
//!
//! H.264 with AAC sound and nothing else: the old laptops this must run on play it (with the
//! graphics chip's help), and not AV1 or VP9.

use serde_json::Value;

/// The shorter side of the picture: a video filmed upright counts as wide as it is. More is never
/// taken, and less when the operator wants less.
const MAX_LINES: u64 = 1080;

/// What the operator wants of a video.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Want {
    /// Picture and sound, with this many lines at most.
    Lines(u64),
    /// The sound alone, as it is: AAC in an .m4a.
    Sound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// yt-dlp's names for the files: one with picture and sound, or the picture and the sound.
    pub ids: Vec<String>,
    pub lines: u64,
    /// All of it, when YouTube says.
    pub bytes: Option<u64>,
    /// Less than 720 lines, or than the operator wants, though YouTube has more of them in formats
    /// that aren't taken: said to the operator, who may have expected better.
    pub small: bool,
}

fn text<'a>(f: &'a Value, key: &str) -> &'a str {
    f[key].as_str().unwrap_or("")
}

fn lines(f: &Value) -> u64 {
    match (f["width"].as_u64(), f["height"].as_u64()) {
        (Some(w), Some(h)) => w.min(h),
        (_, h) => h.unwrap_or(0),
    }
}

fn bytes(f: &Value) -> Option<u64> {
    f["filesize"].as_u64().or_else(|| f["filesize_approx"].as_f64().map(|b| b as u64))
}

fn rate(f: &Value) -> f64 {
    f["tbr"].as_f64().unwrap_or(0.0)
}

/// A file that can be fetched as it is (a stream, "m3u8", comes in another container), by a name
/// that goes on yt-dlp's command line and becomes a file's name.
fn is_file(f: &Value) -> bool {
    let id = text(f, "format_id");
    let good_id = !id.is_empty() && !id.starts_with(['-', '.']) && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    good_id && text(f, "protocol") == "https" && f["has_drm"].as_bool() != Some(true)
}

/// Err: why there is none, as a code.
pub fn choose(info: &Value, want: Want) -> Result<Choice, &'static str> {
    if matches!(text(info, "live_status"), "is_live" | "is_upcoming" | "post_live") {
        return Err("live");
    }
    let all: Vec<&Value> = info["formats"].as_array().into_iter().flatten().collect();
    let h264: Vec<&Value> = all.iter().copied().filter(|f| text(f, "vcodec").starts_with("avc1")).collect();
    let mut pictures: Vec<&Value> = h264.iter().copied().filter(|f| is_file(f) && text(f, "ext") == "mp4" && (1..=MAX_LINES).contains(&lines(f))).collect();
    pictures.sort_by(|a, b| lines(a).cmp(&lines(b)).then(rate(a).total_cmp(&rate(b))));

    // The language the video was made in before a translated voice, and the sound as it is before
    // the one made evenly loud.
    let order = |f: &Value| (f["language_preference"].as_i64().unwrap_or(0), !text(f, "format_id").contains("-drc"));
    let sound = all
        .iter()
        .copied()
        .filter(|f| is_file(f) && text(f, "ext") == "m4a" && text(f, "vcodec") == "none" && text(f, "acodec").starts_with("mp4a"))
        .max_by(|a, b| order(a).cmp(&order(b)).then(rate(a).total_cmp(&rate(b))));

    let id = |f: &Value| text(f, "format_id").to_string();
    // No picture at all is trouble with yt-dlp, not with the video.
    let nothing = !all.iter().any(|f| !matches!(text(f, "vcodec"), "" | "none"));
    let max = match want {
        Want::Sound => {
            let a = sound.ok_or(if nothing { "outdated" } else { "no_sound" })?;
            return Ok(Choice { ids: vec![id(a)], lines: 0, bytes: bytes(a), small: false });
        }
        Want::Lines(n) => n,
    };
    // Rather more than was wanted than no video.
    let least = pictures.first().map_or(0, |f| lines(f));
    pictures.retain(|f| lines(f) <= max.max(least));

    let whole = pictures.iter().copied().rfind(|f| text(f, "acodec").starts_with("mp4a"));
    let silent = pictures.iter().copied().rfind(|f| text(f, "acodec") == "none");
    let most = all.iter().filter(|f| text(f, "vcodec") != "none").map(|f| lines(f)).max().unwrap_or(0);
    let small = |f: &Value| lines(f) < 720.min(max).min(most);
    match (whole, silent, sound) {
        (Some(w), s, a) if a.is_none() || s.is_none_or(|s| lines(s) <= lines(w)) => Ok(Choice { ids: vec![id(w)], lines: lines(w), bytes: bytes(w), small: small(w) }),
        (_, Some(s), Some(a)) => {
            let bytes = bytes(s).zip(bytes(a)).map(|(s, a)| s.saturating_add(a));
            Ok(Choice { ids: vec![id(s), id(a)], lines: lines(s), bytes, small: small(s) })
        }
        _ if nothing => Err("outdated"),
        _ if h264.is_empty() => Err("no_h264"),
        _ => Err("stream_only"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn picture(id: &str, codec: &str, w: u64, h: u64) -> Value {
        json!({ "format_id": id, "ext": "mp4", "protocol": "https", "vcodec": codec, "acodec": "none", "width": w, "height": h, "tbr": h, "filesize": h * 1000 })
    }
    fn sound(id: &str, tbr: f64, language: i64) -> Value {
        json!({ "format_id": id, "ext": "m4a", "protocol": "https", "vcodec": "none", "acodec": "mp4a.40.2", "tbr": tbr, "language_preference": language, "filesize": 500 })
    }
    fn old_18() -> Value {
        json!({ "format_id": "18", "ext": "mp4", "protocol": "https", "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "width": 640, "height": 360, "tbr": 500 })
    }
    fn pick(formats: Value) -> Result<Choice, &'static str> {
        choose(&json!({ "live_status": "not_live", "formats": formats }), Want::Lines(1080))
    }

    #[test]
    fn the_best_h264_up_to_1080_with_its_own_sound() {
        let got = pick(json!([
            { "format_id": "sb0", "ext": "mhtml", "protocol": "mhtml", "vcodec": "none", "acodec": "none" },
            sound("139", 48.0, 10), sound("140-1", 129.0, -1), sound("140-drc", 130.0, 10), sound("140", 129.0, 10),
            { "format_id": "251", "ext": "webm", "protocol": "https", "vcodec": "none", "acodec": "opus", "tbr": 160 },
            old_18(),
            picture("136", "avc1.4d401f", 1280, 720), picture("137", "avc1.640028", 1920, 1080), picture("264", "avc1.640032", 2560, 1440),
            picture("399", "av01.0.08M.08", 1920, 1080), picture("401", "av01.0.12M.08", 3840, 2160), picture("248", "vp9", 1920, 1080),
        ]));
        assert_eq!(got, Ok(Choice { ids: vec!["137".into(), "140".into()], lines: 1080, bytes: Some(1_080_500), small: false }));
        // Filmed upright.
        assert_eq!(pick(json!([sound("140", 129.0, 0), picture("137", "avc1.640028", 1080, 1920)])).unwrap().lines, 1080);
    }

    #[test]
    fn the_small_ready_made_file_when_there_is_nothing_better() {
        assert_eq!(pick(json!([old_18()])).unwrap(), Choice { ids: vec!["18".into()], lines: 360, bytes: None, small: false });
        assert_eq!(pick(json!([old_18(), sound("140", 129.0, 0), picture("133", "avc1.4d4015", 426, 240)])).unwrap().ids, ["18"]);
        let got = pick(json!([old_18(), picture("137", "avc1.640028", 1920, 1080)])).unwrap();
        assert_eq!((got.ids, got.small), (vec!["18".to_string()], true), "no sound to go with 137, and that is said");
        assert!(pick(json!([old_18(), picture("399", "av01.0.08M.08", 1920, 1080)])).unwrap().small);
    }

    #[test]
    fn av1_and_vp9_are_never_taken_instead() {
        assert_eq!(pick(json!([sound("140", 129.0, 0), picture("399", "av01.0.08M.08", 1920, 1080), picture("248", "vp9", 1920, 1080)])), Err("no_h264"));
        let mut locked = picture("137", "avc1.640028", 1920, 1080);
        locked["has_drm"] = json!(true);
        assert_eq!(pick(json!([sound("140", 129.0, 0), locked])), Err("stream_only"));
        let mut stream = picture("270", "avc1.640028", 1920, 1080);
        stream["protocol"] = json!("m3u8_native");
        assert_eq!(pick(json!([sound("140", 129.0, 0), stream])), Err("stream_only"));
        assert_eq!(pick(json!([])), Err("outdated"));
        assert_eq!(pick(Value::Null), Err("outdated"));
        assert_eq!(choose(&json!({ "live_status": "is_live", "formats": [old_18()] }), Want::Lines(1080)), Err("live"));
    }

    #[test]
    fn no_more_lines_than_the_operator_wants() {
        let all = |formats: Value| json!({ "formats": formats });
        let info = all(json!([
            old_18(), sound("140", 129.0, 0), picture("135", "avc1.4d401f", 854, 480), picture("136", "avc1.4d401f", 1280, 720),
            picture("137", "avc1.640028", 1920, 1080), picture("401", "av01.0.12M.08", 3840, 2160),
        ]));
        for (max, id) in [(1080, "137"), (720, "136"), (480, "135")] {
            let got = choose(&info, Want::Lines(max)).unwrap();
            assert_eq!((&got.ids[0][..], got.lines, got.small), (id, max, false), "what was wanted is not too small");
        }
        let info = all(json!([old_18(), sound("140", 129.0, 0), picture("397", "av01.0.04M.08", 854, 480)]));
        assert!(choose(&info, Want::Lines(480)).unwrap().small);
        let info = all(json!([sound("140", 129.0, 0), picture("136", "avc1.4d401f", 1280, 720), picture("137", "avc1.640028", 1920, 1080)]));
        assert_eq!(choose(&info, Want::Lines(480)).unwrap().lines, 720, "the smallest there is, when there is none that small");
    }

    #[test]
    fn the_sound_alone() {
        let sound_of = |formats: Value| choose(&json!({ "formats": formats }), Want::Sound);
        let vp9 = picture("248", "vp9", 1920, 1080);
        let got = sound_of(json!([old_18(), sound("139", 48.0, 10), sound("140-1", 129.0, -1), sound("140", 129.0, 10), vp9])).unwrap();
        assert_eq!(got, Choice { ids: vec!["140".into()], lines: 0, bytes: Some(500), small: false }, "whatever the picture is");
        assert_eq!(sound_of(json!([old_18(), vp9])), Err("no_sound"));
        assert_eq!(sound_of(json!([])), Err("outdated"));
        assert_eq!(choose(&json!({ "live_status": "is_live" }), Want::Sound), Err("live"));
    }

    #[test]
    fn a_name_that_could_be_an_option_or_a_path_is_passed_over() {
        for id in ["--exec", "../x", "a/b", "137+140", "1,2", ""] {
            assert_eq!(pick(json!([sound("140", 129.0, 0), picture(id, "avc1.640028", 1920, 1080)])), Err("stream_only"), "{id}");
        }
    }
}
