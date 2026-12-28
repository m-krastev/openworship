//! Which of the files YouTube has for a video is taken, from what `yt-dlp -J` lists.
//!
//! H.264 with AAC sound unless the operator chose another format: the old laptops this must run on
//! play it (with the graphics chip's help), and not AV1 or VP9.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How the picture is compressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    H264,
    Vp9,
    Av1,
    /// Whichever has the largest picture.
    Best,
}

/// The easiest for a computer first.
const FORMATS: [Format; 3] = [Format::H264, Format::Vp9, Format::Av1];

impl Format {
    fn of(f: &Value) -> Option<Self> {
        let codec = text(f, "vcodec");
        // Pictures made for HDR screens look grey on others.
        if !matches!(text(f, "dynamic_range"), "" | "SDR") || codec.starts_with("vp9.2") || codec.starts_with("vp09.02") {
            return None;
        }
        let known = [("avc1", Self::H264), ("vp9", Self::Vp9), ("vp09", Self::Vp9), ("av01", Self::Av1)];
        known.into_iter().find_map(|(start, format)| codec.starts_with(start).then_some(format))
    }

    /// The file it is in: VP9 comes as WebM, with Opus sound; the others as MP4, with AAC.
    fn ending(self) -> &'static str {
        if self == Self::Vp9 { "webm" } else { "mp4" }
    }

    /// The shorter side of the picture: a video filmed upright counts as wide as it is. YouTube has
    /// hardly any H.264 above it, and an old graphics chip doesn't play that.
    fn max_lines(self) -> u64 {
        if self == Self::H264 { 1080 } else { u64::MAX }
    }
}

/// What the operator wants of a video.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Want {
    /// Picture and sound, with this many lines at most.
    Picture(u64, Format),
    /// The sound alone, as it is: AAC in an .m4a.
    Sound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// yt-dlp's names for the files: one with picture and sound, or the picture and the sound.
    pub ids: Vec<String>,
    /// The files' endings in the same order; the first is also that of the finished file.
    pub endings: Vec<&'static str>,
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
    // No picture at all is trouble with yt-dlp, not with the video.
    let nothing = !all.iter().any(|f| !matches!(text(f, "vcodec"), "" | "none"));
    let (max, wanted) = match want {
        Want::Sound => {
            let a = sound(&all, "m4a").ok_or(if nothing { "outdated" } else { "no_sound" })?;
            return Ok(Choice { ids: vec![id(a)], endings: vec!["m4a"], lines: 0, bytes: bytes(a), small: false });
        }
        Want::Picture(max, wanted) => (max, wanted),
    };
    let of = |format| in_format(&all, format, max);
    let found = match wanted {
        Format::H264 => of(wanted),
        // max_by_key gives the last of equals.
        Format::Best => FORMATS.into_iter().rev().filter_map(of).max_by_key(|c| c.lines),
        // Rather another format than no video.
        _ => of(wanted).or_else(|| FORMATS.into_iter().find_map(of)),
    };
    let most = all.iter().filter(|f| text(f, "vcodec") != "none").map(|f| lines(f)).max().unwrap_or(0);
    match found {
        Some(c) => Ok(Choice { small: wanted == Format::H264 && c.lines < 720.min(max).min(most), ..c }),
        None if nothing => Err("outdated"),
        // (None of the formats is there then, not only the one that was chosen.)
        None if wanted != Format::H264 => Err(if ["m4a", "webm"].iter().all(|e| sound(&all, e).is_none()) { "no_sound" } else { "no_file" }),
        None if !all.iter().any(|f| Format::of(f) == Some(Format::H264)) => Err("no_h264"),
        None => Err("stream_only"),
    }
}

fn id(f: &Value) -> String {
    text(f, "format_id").to_string()
}

/// The sound that goes with a picture, in an .m4a (AAC) or a .webm (Opus): the language the video
/// was made in before a translated voice, and as it is before the one made evenly loud.
fn sound<'a>(all: &[&'a Value], ending: &str) -> Option<&'a Value> {
    let codec = if ending == "m4a" { "mp4a" } else { "opus" };
    let order = |f: &Value| (f["language_preference"].as_i64().unwrap_or(0), !text(f, "format_id").contains("-drc"));
    all.iter()
        .copied()
        .filter(|f| is_file(f) && text(f, "ext") == ending && text(f, "vcodec") == "none" && text(f, "acodec").starts_with(codec))
        .max_by(|a, b| order(a).cmp(&order(b)).then(rate(a).total_cmp(&rate(b))))
}

/// The largest picture in this format up to `max` lines, with sound.
fn in_format(all: &[&Value], format: Format, max: u64) -> Option<Choice> {
    let here = |f: &&Value| Format::of(f) == Some(format) && is_file(f) && text(f, "ext") == format.ending() && (1..=format.max_lines()).contains(&lines(f));
    let mut pictures: Vec<&Value> = all.iter().copied().filter(here).collect();
    pictures.sort_by(|a, b| lines(a).cmp(&lines(b)).then(rate(a).total_cmp(&rate(b))));
    // Rather more than was wanted than no video.
    let least = pictures.first().map_or(0, |f| lines(f));
    pictures.retain(|f| lines(f) <= max.max(least));

    let whole = pictures.iter().copied().rfind(|f| text(f, "acodec").starts_with("mp4a"));
    let silent = pictures.iter().copied().rfind(|f| text(f, "acodec") == "none");
    let beside = if format.ending() == "webm" { "webm" } else { "m4a" };
    match (whole, silent, sound(all, beside)) {
        (Some(w), s, a) if a.is_none() || s.is_none_or(|s| lines(s) <= lines(w)) => {
            Some(Choice { ids: vec![id(w)], endings: vec![format.ending()], lines: lines(w), bytes: bytes(w), small: false })
        }
        (_, Some(s), Some(a)) => {
            let bytes = bytes(s).zip(bytes(a)).map(|(s, a)| s.saturating_add(a));
            Some(Choice { ids: vec![id(s), id(a)], endings: vec![format.ending(), beside], lines: lines(s), bytes, small: false })
        }
        _ => None,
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
        choose(&json!({ "live_status": "not_live", "formats": formats }), Want::Picture(1080, Format::H264))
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
        assert_eq!(got, Ok(Choice { ids: vec!["137".into(), "140".into()], endings: vec!["mp4", "m4a"], lines: 1080, bytes: Some(1_080_500), small: false }));
        // Filmed upright.
        assert_eq!(pick(json!([sound("140", 129.0, 0), picture("137", "avc1.640028", 1080, 1920)])).unwrap().lines, 1080);
    }

    #[test]
    fn the_small_ready_made_file_when_there_is_nothing_better() {
        assert_eq!(pick(json!([old_18()])).unwrap(), Choice { ids: vec!["18".into()], endings: vec!["mp4"], lines: 360, bytes: None, small: false });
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
        assert_eq!(choose(&json!({ "live_status": "is_live", "formats": [old_18()] }), Want::Picture(1080, Format::H264)), Err("live"));
    }

    #[test]
    fn no_more_lines_than_the_operator_wants() {
        let all = |formats: Value| json!({ "formats": formats });
        let info = all(json!([
            old_18(), sound("140", 129.0, 0), picture("135", "avc1.4d401f", 854, 480), picture("136", "avc1.4d401f", 1280, 720),
            picture("137", "avc1.640028", 1920, 1080), picture("401", "av01.0.12M.08", 3840, 2160),
        ]));
        for (max, id) in [(1080, "137"), (720, "136"), (480, "135")] {
            let got = choose(&info, Want::Picture(max, Format::H264)).unwrap();
            assert_eq!((&got.ids[0][..], got.lines, got.small), (id, max, false), "what was wanted is not too small");
        }
        let info = all(json!([old_18(), sound("140", 129.0, 0), picture("397", "av01.0.04M.08", 854, 480)]));
        assert!(choose(&info, Want::Picture(480, Format::H264)).unwrap().small);
        let info = all(json!([sound("140", 129.0, 0), picture("136", "avc1.4d401f", 1280, 720), picture("137", "avc1.640028", 1920, 1080)]));
        assert_eq!(choose(&info, Want::Picture(480, Format::H264)).unwrap().lines, 720, "the smallest there is, when there is none that small");
    }

    #[test]
    fn another_format_when_the_operator_wants_it() {
        let webm = |mut f: Value| {
            f["ext"] = json!("webm");
            f
        };
        let mut hdr = webm(picture("337", "vp9.2", 3840, 2160));
        hdr["dynamic_range"] = json!("HDR10");
        let opus = json!({ "format_id": "251", "ext": "webm", "protocol": "https", "vcodec": "none", "acodec": "opus", "tbr": 160, "filesize": 700 });
        let mut formats = vec![
            old_18(), sound("140", 129.0, 0), opus, hdr, picture("137", "avc1.640028", 1920, 1080), webm(picture("248", "vp9", 1920, 1080)),
            webm(picture("271", "vp9", 2560, 1440)), picture("399", "av01.0.08M.08", 1920, 1080), picture("401", "av01.0.12M.08", 3840, 2160),
        ];
        let pick = |formats: &[Value], max, format| choose(&json!({ "formats": formats }), Want::Picture(max, format));
        let ids = |max, format| pick(&formats, max, format).unwrap().ids.join("+");
        assert_eq!(ids(2160, Format::H264), "137+140", "no more than an old computer plays");
        assert_eq!([1080, 1440, 2160].map(|n| ids(n, Format::Vp9)), ["248+251", "271+251", "271+251"], "not the one for HDR");
        assert_eq!([1080, 2160].map(|n| ids(n, Format::Av1)), ["399+140", "401+140"]);
        assert_eq!([1080, 1440, 2160].map(|n| ids(n, Format::Best)), ["137+140", "271+251", "401+140"], "of the same size, the easiest to play");
        let vp9 = pick(&formats, 1080, Format::Vp9).unwrap();
        assert_eq!((vp9.endings, vp9.bytes, vp9.small), (vec!["webm", "webm"], Some(1_080_700), false));
        // Not there in the format that was chosen, or without sound that fits.
        formats.retain(|f| f["ext"] != "webm");
        assert_eq!(pick(&formats, 1080, Format::Vp9).unwrap().ids, ["137", "140"]);
        assert_eq!(pick(&formats[3..], 1080, Format::Vp9), Err("no_sound"));
        let mut locked = formats[1..].to_vec();
        locked[1..].iter_mut().for_each(|f| f["has_drm"] = json!(true));
        assert_eq!(pick(&locked, 1080, Format::Best), Err("no_file"), "a new yt-dlp doesn't help with that");
        assert_eq!(pick(&[sound("140", 129.0, 0), picture("399", "av01.0.08M.08", 1920, 1080)], 1080, Format::Vp9).unwrap().ids, ["399", "140"]);
    }

    #[test]
    fn the_sound_alone() {
        let sound_of = |formats: Value| choose(&json!({ "formats": formats }), Want::Sound);
        let vp9 = picture("248", "vp9", 1920, 1080);
        let got = sound_of(json!([old_18(), sound("139", 48.0, 10), sound("140-1", 129.0, -1), sound("140", 129.0, 10), vp9])).unwrap();
        assert_eq!(got, Choice { ids: vec!["140".into()], endings: vec!["m4a"], lines: 0, bytes: Some(500), small: false }, "whatever the picture is");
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
