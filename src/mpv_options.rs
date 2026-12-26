//! "Extra mpv options" in Settings: options of mpv's own for picture, sound, subtitles and
//! reading files.
//!
//! They go on mpv's command line, in front of OpenWorship's, so only the ones below are taken, by
//! their whole names: none that runs programs or scripts, reads other settings, names files to read
//! or write, opens a way to control mpv, or is OpenWorship's own business (the window, what plays,
//! pause, volume, the audio output, the decoder). They stay in a file of their own on this computer,
//! and no other device and no log gets to see them. Whatever is in them, mpv starts: see
//! `MpvController::ensure_running`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Json, Router, routing::get};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::extra_options::{self, Refused, split};
use crate::state::AppState;

/// The names are mpv 0.42's. Some exist only on Windows or only elsewhere: mpv itself is asked when
/// they are saved (`not_taken`).
const NAMES: &[&str] = &[
    "profile",
    // Sound.
    "af", "audio-buffer", "audio-channels", "audio-delay", "audio-exclusive", "audio-format", "audio-normalize-downmix",
    "audio-pitch-correction", "audio-samplerate", "audio-set-media-role", "audio-spdif", "audio-stream-silence", "audio-wait-open",
    "audio-resample-cutoff", "audio-resample-filter-size", "audio-resample-linear", "audio-resample-max-output-size", "audio-resample-phase-shift",
    "ad-lavc-ac3drc", "ad-lavc-downmix", "ad-lavc-threads", "alang", "gapless-audio", "initial-audio-sync",
    "replaygain", "replaygain-clip", "replaygain-fallback", "replaygain-preamp",
    // Subtitles.
    "sid", "slang", "sub-align-x", "sub-align-y", "sub-ass", "sub-ass-force-margins", "sub-ass-justify", "sub-ass-override",
    "sub-ass-scale-with-window", "sub-ass-use-video-data", "sub-ass-video-aspect-override", "sub-ass-vsfilter-color-compat", "sub-auto",
    "sub-back-color", "sub-blur", "sub-bold", "sub-border-color", "sub-border-size", "sub-border-style", "sub-clear-on-seek", "sub-codepage",
    "sub-color", "sub-delay", "sub-filter-sdh", "sub-filter-sdh-harder", "sub-fix-timing", "sub-font", "sub-font-provider", "sub-font-size",
    "sub-forced-events-only", "sub-fps", "sub-gauss", "sub-gray", "sub-hdr-peak", "sub-hinting", "sub-italic", "sub-justify", "sub-line-spacing",
    "sub-margin-x", "sub-margin-y", "sub-outline-color", "sub-outline-size", "sub-past-video-end", "sub-pos", "sub-scale", "sub-scale-by-window",
    "sub-scale-signs", "sub-scale-with-window", "sub-shadow-color", "sub-shadow-offset", "sub-shaper", "sub-spacing", "sub-speed",
    "sub-stretch-durations", "sub-use-margins", "sub-visibility", "sub-vsfilter-bidi-compat",
    "subs-fallback", "subs-fallback-forced", "subs-match-os-language", "subs-with-matching-audio", "blend-subtitles",
    // The picture, and how it gets to the screen.
    "deinterlace", "deinterlace-field-parity", "framedrop", "interpolation", "interpolation-preserve", "interpolation-threshold", "swapchain-depth",
    "video-align-x", "video-align-y", "video-aspect-method", "video-aspect-override", "video-crop", "video-latency-hacks",
    "video-margin-ratio-bottom", "video-margin-ratio-left", "video-margin-ratio-right", "video-margin-ratio-top", "video-output-levels",
    "video-pan-x", "video-pan-y", "video-rotate", "video-scale-x", "video-scale-y", "video-sync", "video-sync-max-audio-change",
    "video-sync-max-factor", "video-sync-max-video-change", "video-timing-offset", "video-unscaled", "video-zoom", "keepaspect", "panscan",
    "display-fps-override", "brightness", "contrast", "gamma", "hue", "saturation", "sharpen",
    "vo", "gpu-api", "gpu-context", "gpu-dumb-mode", "gpu-hwdec-interop", "gpu-shader-cache", "gpu-sw", "fbo-format",
    "opengl-dwmflush", "opengl-early-flush", "opengl-es", "opengl-glfinish", "opengl-pbo", "opengl-rectangle-textures", "opengl-swapinterval", "opengl-waitvsync",
    "d3d11-adapter", "d3d11-feature-level", "d3d11-flip", "d3d11-output-csp", "d3d11-output-format", "d3d11-sync-interval", "d3d11-warp",
    "vulkan-async-compute", "vulkan-async-transfer", "vulkan-device", "vulkan-queue-count", "vulkan-swap-mode",
    // Size and color.
    "scale", "scale-antiring", "scale-blur", "scale-clamp", "scale-param1", "scale-param2", "scale-radius", "scale-taper", "scale-window",
    "cscale", "cscale-antiring", "cscale-blur", "cscale-clamp", "cscale-param1", "cscale-param2", "cscale-radius", "cscale-taper", "cscale-window",
    "dscale", "dscale-antiring", "dscale-blur", "dscale-clamp", "dscale-param1", "dscale-param2", "dscale-radius", "dscale-taper", "dscale-window",
    "tscale", "tscale-antiring", "tscale-blur", "tscale-clamp", "tscale-param1", "tscale-param2", "tscale-radius", "tscale-taper", "tscale-window",
    "correct-downscaling", "linear-downscaling", "linear-upscaling", "sigmoid-upscaling", "sigmoid-center", "sigmoid-slope",
    "sws-allow-zimg", "sws-fast", "sws-scaler", "zimg-dither", "zimg-fast", "zimg-scaler", "zimg-scaler-chroma",
    "deband", "deband-grain", "deband-iterations", "deband-range", "deband-threshold", "dither", "dither-depth", "temporal-dither",
    "tone-mapping", "tone-mapping-max-boost", "tone-mapping-param", "gamut-mapping-mode", "hdr-compute-peak", "hdr-contrast-recovery",
    "hdr-reference-white", "target-colorspace-hint", "target-contrast", "target-gamut", "target-peak", "target-prim", "target-trc",
    // Decoding. Which decoder is a setting of its own.
    "hwdec-codecs", "hwdec-extra-frames", "hwdec-image-format", "hwdec-software-fallback", "hwdec-threads",
    "vd-lavc-assume-old-x264", "vd-lavc-check-hw-profile", "vd-lavc-dr", "vd-lavc-fast", "vd-lavc-film-grain", "vd-lavc-framedrop",
    "vd-lavc-skipframe", "vd-lavc-skipidct", "vd-lavc-skiploopfilter", "vd-lavc-threads",
    // Reading files.
    "cache", "cache-pause", "cache-pause-initial", "cache-pause-wait", "cache-secs",
    "demuxer-cache-wait", "demuxer-donate-buffer", "demuxer-hysteresis-secs", "demuxer-lavf-analyzeduration", "demuxer-lavf-buffersize",
    "demuxer-lavf-hacks", "demuxer-lavf-linearize-timestamps", "demuxer-lavf-probe-info", "demuxer-lavf-probescore", "demuxer-lavf-probesize",
    "demuxer-max-back-bytes", "demuxer-max-bytes", "demuxer-mkv-probe-start-time", "demuxer-mkv-probe-video-duration",
    "demuxer-mkv-subtitle-preroll", "demuxer-readahead-secs", "demuxer-seekable-cache", "demuxer-thread", "stream-buffer-size",
];

/// The console shows these when one is refused; all of them would fill the window.
const COMMON: &[&str] = &[
    "--profile", "--af", "--audio-channels", "--audio-delay", "--audio-exclusive", "--audio-samplerate", "--audio-stream-silence", "--replaygain",
    "--alang", "--slang", "--sid", "--sub-auto", "--sub-codepage", "--sub-color", "--sub-font", "--sub-font-size", "--sub-pos", "--deinterlace",
    "--framedrop", "--video-sync", "--video-aspect-override", "--video-output-levels", "--video-rotate", "--panscan", "--brightness", "--contrast",
    "--gamma", "--saturation", "--vo", "--gpu-api", "--gpu-context", "--scale", "--dither", "--deband", "--tone-mapping", "--vd-lavc-threads",
    "--vd-lavc-skiploopfilter", "--cache", "--demuxer-max-bytes", "--demuxer-readahead-secs", "…",
];

fn refused<T>(code: &'static str, option: &str) -> Result<T, Refused> {
    extra_options::refused(code, option, if code == "not_here" { COMMON.to_vec() } else { vec![] })
}

/// mpv's own profiles; one in somebody's mpv.conf could set anything.
const PROFILES: &[&str] = &["fast", "high-quality", "sw-fast"];
/// The ones that put a picture on the screen: others write files or draw letters.
const VIDEO_OUTPUTS: &[&str] = &["gpu", "gpu-next", "direct3d", "sdl", "x11", "xv", "wlshm", "dmabuf-wayland", "vaapi", "vdpau"];
/// FFmpeg has others that load code, take orders over the network, or read and write files.
const AUDIO_FILTERS: &[&str] = &[
    "acompressor", "acontrast", "adeclick", "adelay", "afftdn", "aformat", "agate", "alimiter", "anequalizer", "aresample", "asubboost", "asubcut", "bass",
    "compand", "crossfeed", "deesser", "dynaudnorm", "equalizer", "extrastereo", "format", "highpass", "highshelf", "loudnorm", "lowpass", "lowshelf",
    "pan", "scaletempo2", "speechnorm", "stereotools", "superequalizer", "treble", "virtualbass", "volume",
];

/// A chain of sound filters, bare or as `lavfi=[...]`. A filter's settings after the first go by
/// name, since one that writes a file could also be given by its place (loudnorm's `stats_file`).
fn filters_are_fine(chain: &str) -> bool {
    chain.chars().all(|c| c.is_ascii_alphanumeric() || " _.+-=:,|*()<>[]".contains(c))
        && !chain.contains("file")
        && chain.split([',', '[', ']']).map(str::trim).filter(|f| !f.is_empty()).all(|filter| {
            let (name, settings) = filter.split_once('=').unwrap_or((filter, ""));
            // In "lavfi=[a,b]" nothing follows but the bracket: what does would be a filter too.
            (name == "lavfi" && settings.is_empty() || AUDIO_FILTERS.contains(&name)) && settings.split(':').skip(1).all(|s| s.contains('='))
        })
}

fn value_is_fine(name: &str, value: &str) -> bool {
    // "help" makes mpv print a list and end.
    !value.split([',', '=', ':']).any(|v| v == "help")
        && match name {
            "profile" => value.split(',').all(|p| PROFILES.contains(&p)),
            "vo" => value.strip_suffix(',').unwrap_or(value).split(',').all(|v| VIDEO_OUTPUTS.contains(&v)),
            "af" => filters_are_fine(value),
            _ => true,
        }
}

/// The options as they go to mpv, each one word: `--name=value`.
pub fn parse(text: &str, windows: bool) -> Result<Vec<String>, Refused> {
    let mut words = split(text, windows)?.into_iter().peekable();
    let mut args = Vec::new();
    while let Some(word) = words.next() {
        let (shown, value) = word.split_once('=').map_or((&word[..], None), |(name, value)| (name, Some(value.to_string())));
        let name = shown.strip_prefix("--").unwrap_or("");
        let (name, no) = match name.strip_prefix("no-") {
            Some(name) if value.is_none() => (name, Some("no".to_string())),
            _ => (name, None),
        };
        if !NAMES.contains(&name) || text.chars().count() > 2000 {
            return refused("not_here", shown);
        }
        // mpv would take the word after it for a file to play. None can be named here, so it is
        // the value.
        let value = value.or(no).or_else(|| words.next_if(|w| !w.starts_with('-') || w[1..].starts_with(|c: char| c.is_ascii_digit())));
        let Some(mut value) = value else {
            args.push(format!("--{name}"));
            continue;
        };
        if value.contains(char::is_control) || !value_is_fine(name, &value) {
            return refused("not_here", &format!("--{name}={value}"));
        }
        // With a comma at the end mpv tries its other outputs after these: a picture all the same on
        // a computer that can't do this one.
        if name == "vo" && !value.ends_with(',') {
            value.push(',');
        }
        args.push(format!("--{name}={value}"));
    }
    Ok(args)
}

/// A twentieth of a second of silence for mpv to play: it looks at a filter's settings only when
/// there is sound.
fn silence() -> String {
    const SAMPLES: u32 = 400;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + SAMPLES).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000u32.to_le_bytes());
    wav.extend(8000u32.to_le_bytes());
    wav.extend(b"\x01\0\x08\0data");
    wav.extend(SAMPLES.to_le_bytes());
    wav.resize(wav.len() + SAMPLES as usize, 0x80);
    format!("hex://{}", wav.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Does mpv play something with these options? When it can't be told, they are given the benefit
/// of the doubt.
async fn plays_with(mpv: &Path, args: &[String]) -> bool {
    let mut c = tokio::process::Command::new(mpv);
    c.args(args)
        .args(["--no-config", "--no-terminal", "--vid=no", "--force-window=no", "--ao=null", "--idle=no", "--keep-open=no", &silence()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    match tokio::time::timeout(Duration::from_secs(20), c.status()).await {
        Ok(Ok(status)) => status.success(),
        _ => true,
    }
}

/// The option this computer's mpv doesn't take: one it doesn't know, or a wrong value.
async fn not_taken(mpv: &Path, args: &[String]) -> Option<String> {
    if args.is_empty() || plays_with(mpv, args).await {
        return None;
    }
    // Unless it is mpv that can't be asked like this.
    if !plays_with(mpv, &[]).await {
        return None;
    }
    for arg in args {
        if !plays_with(mpv, std::slice::from_ref(arg)).await {
            return Some(arg.trim_end_matches(',').to_string());
        }
    }
    Some(args.join(" "))
}

/// The options as they were typed, and as mpv gets them.
#[derive(Default)]
pub struct Extra {
    file: Option<PathBuf>,
    pub text: String,
    pub args: Vec<String>,
}

impl Extra {
    /// None in tests, which must not find the ones of this computer.
    pub fn default_file() -> Option<PathBuf> {
        if cfg!(test) && std::env::var_os("OPENWORSHIP_APP_DATA_DIR").is_none() {
            return None;
        }
        crate::auth::app_data_dir().map(|d| d.join("mpv-options.txt"))
    }

    /// And whether they can be used: the file may have been changed by hand.
    pub fn open(file: Option<PathBuf>) -> (Self, bool) {
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().trim().to_string();
        let args = parse(&text, cfg!(windows));
        let fine = args.is_ok();
        (Self { file, text, args: args.unwrap_or_default() }, fine)
    }

    pub fn change(&mut self, text: &str, args: Vec<String>) -> std::io::Result<()> {
        if let Some(file) = &self.file {
            crate::atomic::write_private(file, text.as_bytes())?;
        }
        (self.text, self.args) = (text.to_string(), args);
        Ok(())
    }
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/mpv/options", get(read).post(save))
}

type Peer = axum::extract::ConnectInfo<std::net::SocketAddr>;

async fn read(State(state): State<Arc<AppState>>, axum::extract::ConnectInfo(peer): Peer) -> Result<Json<Value>, (StatusCode, String)> {
    crate::api::local_only(&peer)?;
    Ok(Json(json!({ "options": state.mpv.options() })))
}

#[derive(Deserialize)]
struct SaveReq {
    options: String,
}

/// 400 with `Refused` as JSON when they can't be used; the ones from before stay then.
async fn save(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(peer): Peer,
    Json(req): Json<SaveReq>,
) -> Result<StatusCode, (StatusCode, String)> {
    crate::api::local_only(&peer)?;
    let no = |why: Refused| (StatusCode::BAD_REQUEST, serde_json::to_string(&why).unwrap_or_default());
    let args = parse(&req.options, cfg!(windows)).map_err(no)?;
    if let Some(mpv) = state.mpv.binary()
        && let Some(option) = not_taken(mpv, &args).await
    {
        return Err(no(Refused { code: "not_taken", option, these: vec![] }));
    }
    state.mpv.use_options(req.options.trim(), args).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    state.broadcast_now();
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        parse(text, false).unwrap_or_else(|e| panic!("{text}: {e:?}"))
    }

    #[test]
    fn options_are_read_as_mpv_or_a_person_writes_them() {
        assert_eq!(args("  "), Vec::<String>::new());
        assert_eq!(
            args("--deinterlace --profile=fast --scale bilinear --no-deband --brightness -10 --sub-font \"DejaVu Sans\""),
            ["--deinterlace", "--profile=fast", "--scale=bilinear", "--deband=no", "--brightness=-10", "--sub-font=DejaVu Sans"]
        );
        assert_eq!(args("--vo gpu-next,gpu --vo=direct3d,"), ["--vo=gpu-next,gpu,", "--vo=direct3d,"]);
        for af in ["loudnorm", "loudnorm=I=-16:TP=-1.5:LRA=11", "lavfi=[loudnorm=I=-16:TP=-1.5,volume=2dB],alimiter", "pan=mono|c0=.5*c0+.5*c1", "acompressor=0.1:ratio=4"] {
            assert_eq!(args(&format!("--af='{af}'")), [format!("--af={af}")]);
        }
    }

    #[test]
    fn what_is_not_on_the_list_is_refused_by_name() {
        for name in [
            // Programs and scripts.
            "script", "scripts", "scripts-append", "script-opts", "script-opts-append", "load-scripts", "load-auto-profiles", "ytdl", "ytdl-format",
            "ytdl-raw-options", "osc", "glsl-shader", "glsl-shaders", "opengl-shaders", "vf", "vf-add", "lavfi-complex",
            // Other settings, and ways to control it.
            "include", "config", "config-dir", "use-filedir-conf", "reset-on-next-file", "input-ipc-server", "input-ipc-client", "input-file", "input-conf",
            "input-commands", "input-default-bindings", "input-terminal", "input-media-keys", "idle", "terminal",
            // Files.
            "log-file", "dump-stats", "record-file", "stream-record", "stream-dump", "o", "of", "ovc", "oac", "ofopts", "ao", "ao-pcm-file", "vo-image-outdir",
            "screenshot-directory", "screenshot-template", "save-position-on-quit", "write-filename-in-watch-later-config", "watch-later-dir", "gpu-shader-cache-dir",
            "icc-cache-dir", "icc-profile", "cache-dir", "cache-on-disk", "demuxer-cache-dir", "sub-file", "sub-files", "sub-file-paths", "sub-fonts-dir",
            "sub-ass-styles", "audio-file", "audio-files", "external-file", "external-files", "cover-art-files", "cookies", "cookies-file", "tls-ca-file",
            "target-lut", "lut", "image-lut", "wasapi-exclusive-buffer", "sub-demuxer", "audio-demuxer", "demuxer", "demuxer-lavf-o", "stream-lavf-o", "vd-lavc-o",
            // What OpenWorship does.
            "wid", "fullscreen", "fs", "screen", "fs-screen", "fs-screen-name", "ontop", "border", "geometry", "autofit", "window-minimized", "force-window",
            "keep-open", "pause", "volume", "volume-max", "mute", "audio-device", "vid", "video", "audio", "aid", "hwdec", "loop", "loop-file", "loop-playlist",
            "start", "end", "length", "frames", "speed", "ab-loop-a", "playlist", "playlist-start", "shuffle", "player-operation-mode", "stop-playback-on-init-failure",
            "list-options", "show-profile", "version", "help", "",
        ] {
            assert_eq!(parse(&format!("--scale=bilinear --{name}=x"), false), refused("not_here", &format!("--{name}")));
            assert_eq!(parse(&format!("--{name} x"), false), refused("not_here", &format!("--{name}")));
        }
        assert!(COMMON.iter().all(|o| *o == "…" || o.strip_prefix("--").is_some_and(|n| NAMES.contains(&n))));
        for word in ["-vo", "-", "/film.mp4", "https://example.com/x", "x", "–deinterlace", "--Scale", "--scal", "--no-scal", "--{", "--}"] {
            assert_eq!(parse(word, false), refused("not_here", word));
        }
        assert_eq!(parse("--no-config", false), refused("not_here", "--no-config"));
        assert_eq!(parse("--deinterlace film.mp4 film.mp4", false), refused("not_here", "film.mp4"), "nothing left over is played");
        assert_eq!(parse(&format!("--sub-font {}", "x".repeat(2000)), false), refused("not_here", "--sub-font"));
    }

    #[test]
    fn values_that_do_more_are_refused_too() {
        for option in [
            "--vo=image", "--vo=tct", "--vo=sixel", "--vo=kitty", "--vo=caca", "--vo=null", "--vo=libmpv", "--vo=drm", "--vo=lavc", "--vo=gpu,image", "--vo=gpu,,image", "--vo=",
            "--vo=help", "--scale=help", "--profile=encoding", "--profile=pseudo-gui", "--profile=mine", "--profile=fast,mine",
            "--af=ladspa=file=/x.so", "--af=ladspa=x", "--af=lv2=plugin=x", "--af=lavfi=[amovie=x.wav]", "--af=lavfi=[movie=x.mp4]", "--af=amovie=x.wav",
            "--af=lavfi=amovie=x.wav", "--af=lavfi=graph=amovie=x.wav", "--af=lavfi-amovie=x", "--af=@a:amovie=x", "--af=!amovie", "--af=lavfi=%5%amovi",
            "--af=loudnorm,amovie=x", "--af=lavfi=[anull[a];amovie=x[b];[a][b]amix]", "--af=lavfi=[loudnorm]:amovie=x", "--af=azmq", "--af=asendcmd=f=x",
            "--af=ametadata=print:file=x", "--af=ametadata=print", "--af=loudnorm=stats_file=x", "--af=loudnorm=-16:7:-2:0:0:0:0:0:1:0:json:x", "--af=firequalizer=dumpfile=x",
            "--af=arnndn=m=x", "--af=whisper=model=x", "--af=loudnorm=I=a/b", "--af=lavfi=[am\\ovie=x]", "--af=loudnorm=help", "--af=help", "--sub-font=a\nb",
        ] {
            assert!(matches!(parse(&format!("'{option}'"), false), Err(Refused { code: "not_here", .. })), "{option}");
        }
        assert_eq!(parse("--vo image", false), refused("not_here", "--vo=image"));
    }

    #[test]
    fn they_are_kept_as_typed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mpv-options.txt");
        let (mut extra, fine) = Extra::open(Some(file.clone()));
        assert!(fine && extra.text.is_empty() && extra.args.is_empty());
        extra.change("--scale bilinear", args("--scale bilinear")).unwrap();
        let (extra, fine) = Extra::open(Some(file.clone()));
        assert!(fine);
        assert_eq!((extra.text.as_str(), extra.args), ("--scale bilinear", vec!["--scale=bilinear".to_string()]));
        // Changed by hand to something that isn't taken: shown, and not used.
        std::fs::write(&file, "--script=x.lua").unwrap();
        let (extra, fine) = Extra::open(Some(file));
        assert_eq!((extra.text.as_str(), extra.args.len(), fine), ("--script=x.lua", 0, false));
    }

    /// OPENWORSHIP_MPV=<a real mpv> cargo test -- --ignored real_mpv
    #[tokio::test]
    #[ignore = "needs a real mpv"]
    async fn a_real_mpv_knows_them() {
        let mpv = PathBuf::from(std::env::var_os("OPENWORSHIP_MPV").expect("OPENWORSHIP_MPV"));
        let list = std::process::Command::new(&mpv).args(["--no-config", "--list-options"]).output().unwrap();
        let list = String::from_utf8_lossy(&list.stdout).into_owned();
        let known: Vec<&str> = list.lines().filter_map(|l| l.trim().strip_prefix("--")?.split_whitespace().next()).collect();
        let missing: Vec<&&str> = NAMES.iter().filter(|n| !known.contains(n)).collect();
        assert!(missing.iter().all(|n| n.starts_with("d3d11-") || **n == "opengl-dwmflush"), "{missing:?}");
        for filter in AUDIO_FILTERS {
            let chain = if *filter == "pan" { "lavfi=[pan=mono|c0=c0]" } else { filter };
            assert_eq!(not_taken(&mpv, &args(&format!("--af='{chain}'"))).await, None, "{filter}");
        }
        assert_eq!(not_taken(&mpv, &args("--profile=fast --vo=gpu,direct3d --deinterlace --cache=no --sub-font-size=50 --vd-lavc-threads=2")).await, None);
        for (text, option) in [("--scale=bilinear --scale nothing", "--scale=nothing"), ("--cache=no --af=loudnorm=X=1", "--af=loudnorm=X=1"), ("--sub-scale=x --deinterlace", "--sub-scale=x")] {
            assert_eq!(not_taken(&mpv, &args(text)).await.as_deref(), Some(option));
        }
    }
}
