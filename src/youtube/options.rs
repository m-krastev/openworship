//! What the operator chose for the downloads in Settings: the picture's format and highest quality,
//! how yt-dlp connects, and options of its own for that and for what it tells YouTube.
//!
//! The options go on yt-dlp's command line, so only the ones below are taken, by their whole names:
//! none that runs a program, loads code or settings, chooses files or places, changes the files
//! (picture and sound come apart, and would no longer fit each other), or holds a password. A proxy
//! or the cookies' place is nobody else's business: all this stays in a file of its own on this
//! computer, and no other device and no log gets to see it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::formats::Format;
use crate::extra_options::{self, Refused, split};

/// With a value. The names are yt-dlp's (yt_dlp/options.py, 2026.12.12).
const WITH_VALUE: &[&str] = &[
    "--proxy", "--socket-timeout", "--source-address", "--impersonate",
    "--geo-verification-proxy", "--xff", "--geo-bypass-country", "--geo-bypass-ip-block",
    "--concurrent-fragments", "--limit-rate", "--rate-limit", "--throttled-rate", "--retries", "--file-access-retries",
    "--fragment-retries", "--extractor-retries", "--retry-sleep", "--buffer-size", "--http-chunk-size",
    "--sleep-requests", "--sleep-interval", "--min-sleep-interval", "--max-sleep-interval",
    "--user-agent", "--referer", "--add-headers", "--extractor-args",
    "--cookies", "--cookies-from-browser", "--compat-options",
];
const ALONE: &[&str] = &[
    "--force-ipv4", "--force-ipv6", "--geo-bypass", "--no-geo-bypass", "--resize-buffer", "--no-resize-buffer",
    "--legacy-server-connect", "--no-check-certificates", "--prefer-insecure", "--prefer-unsecure",
    "--no-cookies", "--no-cookies-from-browser", "--mark-watched", "--no-mark-watched", "--verbose",
];
const SHORT: &[(&str, &str)] = &[
    ("-4", "--force-ipv4"),
    ("-6", "--force-ipv6"),
    ("-N", "--concurrent-fragments"),
    ("-r", "--limit-rate"),
    ("-R", "--retries"),
    ("-v", "--verbose"),
];
/// Other names for the ones above, and ones yt-dlp's own help no longer has: taken, but not shown.
const OLDER: &[&str] = &[
    "--rate-limit", "--min-sleep-interval", "--geo-bypass-country", "--geo-bypass-ip-block", "--no-geo-bypass", "--no-resize-buffer",
    "--prefer-unsecure", "--no-cookies", "--no-cookies-from-browser", "--no-mark-watched",
];
/// Those of --compat-options' that are about connecting; others change names and files, and turn
/// off yt-dlp's own guards.
const COMPAT: &[&str] = &["no-certifi", "prefer-legacy-http-handler"];
/// In characters, as in the field.
const MAX: usize = 2000;

fn refused<T>(code: &'static str, option: &str) -> Result<T, Refused> {
    let these = [WITH_VALUE, ALONE].concat().into_iter().filter(|o| code == "not_here" && !OLDER.contains(o)).collect();
    extra_options::refused(code, option, these)
}

/// The options as they go to yt-dlp: each one word, `--name=value`, so that a value can't be taken
/// for an option by any version.
pub fn parse(text: &str, windows: bool) -> Result<Vec<String>, Refused> {
    let mut words = split(text, windows)?.into_iter().peekable();
    let mut args = Vec::new();
    while let Some(word) = words.next() {
        let short = SHORT.iter().find_map(|(s, long)| word.strip_prefix(s).map(|rest| (*s, *long, Some(rest).filter(|r| !r.is_empty()))));
        let (shown, name, value) = match (short, word.split_once('=')) {
            (Some(found), _) => found,
            (None, Some((name, value))) => (name, name, Some(value)),
            (None, None) => (&word[..], &word[..], None),
        };
        if word.contains(char::is_control) || text.chars().count() > MAX {
            return refused("not_here", shown);
        }
        if ALONE.contains(&name) && value.is_none() {
            args.push(name.to_string());
            continue;
        }
        if !WITH_VALUE.contains(&name) {
            return refused("not_here", if ALONE.contains(&name) { &word } else { shown });
        }
        let value = match value {
            Some(v) => v.to_string(),
            // An option is what comes next, not a value.
            None => match words.next_if(|w| !w.starts_with('-')) {
                Some(v) => v,
                None => return refused("no_value", shown),
            },
        };
        let bad = match name {
            // These settings can have it take its scripts from any place on GitHub.
            "--extractor-args" => value.trim_start().to_lowercase().starts_with("youtube-ejs"),
            "--compat-options" => value.split(',').any(|v| !COMPAT.contains(&v)),
            _ => false,
        };
        if bad || value.contains(char::is_control) {
            return refused("not_here", shown);
        }
        args.push(format!("{name}={value}"));
    }
    Ok(args)
}

/// yt-dlp says nothing about a cookies file that isn't there: it goes on without, and makes an
/// empty one.
fn cookies_are_there(args: &[String]) -> Result<(), Refused> {
    for file in args.iter().filter_map(|a| a.strip_prefix("--cookies=")) {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        let path = match (file.strip_prefix("~/").or_else(|| file.strip_prefix("~\\")), home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => PathBuf::from(file),
        };
        if !path.is_absolute() || !path.is_file() {
            return refused("no_file", "--cookies");
        }
    }
    Ok(())
}

/// What yt-dlp had against the operator's options when it was started: the name of one it doesn't
/// know, or its own words about a value.
pub fn rejected(args: &[String], said: &str) -> Option<String> {
    let (_, words) = said.lines().rev().find_map(|l| l.split_once(": error: ").filter(|(program, _)| !program.contains(' ')))?;
    match words.trim().strip_prefix("no such option: ") {
        // One of ours it doesn't know is not the operator's doing.
        Some(name) => args.iter().any(|a| a.split('=').next() == Some(name)).then(|| name.to_string()),
        None => (!args.is_empty()).then(|| words.chars().filter(|c| !c.is_control()).take(200).collect()),
    }
}

/// The browsers yt-dlp can take cookies from that a church may have.
const BROWSERS: &[&str] = &["firefox", "chrome", "edge", "brave", "opera", "vivaldi", "safari"];
/// Megabytes a second.
const MAX_RATE: u32 = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    pub format: Format,
    /// The picture's lines at most.
    pub lines: u64,
    /// Megabytes a second at most; 0: as fast as it goes.
    pub rate: u32,
    /// The browser whose cookies are used, or none.
    pub cookies: String,
    /// Some networks have an IPv6 that leads nowhere.
    pub ipv4: bool,
    pub proxy: String,
    /// As they were typed.
    pub options: String,
}

impl Default for Chosen {
    fn default() -> Self {
        Self { format: Format::H264, lines: 1080, rate: 0, cookies: String::new(), ipv4: false, proxy: String::new(), options: String::new() }
    }
}

/// What is to change.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Change {
    format: Option<Format>,
    lines: Option<Lines>,
    rate: Option<u32>,
    cookies: Option<String>,
    ipv4: Option<bool>,
    proxy: Option<String>,
    options: Option<String>,
}

/// One of the qualities there are to choose from.
#[derive(Clone, Copy, Deserialize)]
#[serde(try_from = "u64")]
pub struct Lines(pub u64);

impl TryFrom<u64> for Lines {
    type Error = &'static str;
    fn try_from(n: u64) -> Result<Self, Self::Error> {
        if [2160, 1440, 1080, 720, 480, 360].contains(&n) { Ok(Self(n)) } else { Err("not one of the qualities") }
    }
}

/// An address of a proxy, as yt-dlp takes it: "http://10.0.0.1:8080", "socks5://…" or without the kind.
fn is_proxy(text: &str) -> bool {
    let (kind, rest) = text.split_once("://").unwrap_or(("http", text));
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    // [name:password@]computer[:port]; an IPv6 address stands in brackets.
    let (who, place) = rest.rsplit_once('@').map_or((None, rest), |(who, place)| (Some(who), place));
    let (computer, port) = match place.rsplit_once(':') {
        Some((computer, port)) if !place.ends_with(']') => (computer, Some(port)),
        _ => (place, None),
    };
    let named = !computer.is_empty() && !computer.starts_with('-') && computer.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
    let v6 = computer.strip_prefix('[').and_then(|c| c.strip_suffix(']')).is_some_and(|c| c.parse::<std::net::Ipv6Addr>().is_ok());
    ["http", "https", "socks4", "socks4a", "socks5", "socks5h"].contains(&&*kind.to_ascii_lowercase())
        && (named || v6)
        && port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p > 0))
        && !rest.starts_with('-')
        // (A path or a question ends the address: the computer would be what stands before it.)
        && who.is_none_or(|w| !w.is_empty() && !w.contains(['/', '\\', '?', '#']))
        && text.len() <= 300
        && !text.contains(|c: char| c.is_whitespace() || c.is_control())
}

impl Chosen {
    /// A file from another version, or changed by hand: what isn't known is as it was at first.
    pub fn load(file: &Path) -> Self {
        let kept: serde_json::Value = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut chosen = Self::default();
        for (key, value) in kept.as_object().into_iter().flatten() {
            // The options are taken as they are: a download then says what is wrong with them.
            if let ("options", Some(text)) = (key.as_str(), value.as_str()) {
                chosen.options = text.to_string();
            } else if let Ok(change) = serde_json::from_value(serde_json::json!({ key: value }))
                && let Ok(with) = chosen.with(change)
            {
                chosen = with;
            }
        }
        chosen
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        crate::atomic::write_private(file, &serde_json::to_vec_pretty(self)?)
    }

    pub fn with(&self, change: Change) -> Result<Self, Refused> {
        let mut new = self.clone();
        if let Some(text) = change.options {
            cookies_are_there(&parse(&text, cfg!(windows))?)?;
            new.options = text.trim().to_string();
        }
        if let Some(text) = change.proxy.map(|t| t.trim().to_string()) {
            if !text.is_empty() && !is_proxy(&text) {
                return refused("proxy", "--proxy");
            }
            new.proxy = text;
        }
        if let Some(browser) = change.cookies {
            if !browser.is_empty() && !BROWSERS.contains(&browser.as_str()) {
                return refused("not_here", "--cookies-from-browser");
            }
            new.cookies = browser;
        }
        new.format = change.format.unwrap_or(new.format);
        new.lines = change.lines.map_or(new.lines, |l| l.0);
        new.rate = change.rate.map_or(new.rate, |r| r.min(MAX_RATE));
        new.ipv4 = change.ipv4.unwrap_or(new.ipv4);
        Ok(new)
    }

    /// For yt-dlp's command line. The typed options come last: of two that are the same, yt-dlp takes that.
    pub fn args(&self) -> Result<Vec<String>, Refused> {
        let mut args = Vec::new();
        if self.rate > 0 {
            args.push(format!("--limit-rate={}M", self.rate));
        }
        if !self.cookies.is_empty() {
            args.push(format!("--cookies-from-browser={}", self.cookies));
        }
        if self.ipv4 {
            args.push("--force-ipv4".into());
        }
        if !self.proxy.is_empty() {
            args.push(format!("--proxy={}", self.proxy));
        }
        args.extend(parse(&self.options, cfg!(windows))?);
        Ok(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix(text: &str) -> Result<Vec<String>, Refused> {
        parse(text, false)
    }
    fn windows(text: &str) -> Result<Vec<String>, Refused> {
        parse(text, true)
    }
    fn no(code: &'static str, option: &str) -> Result<Vec<String>, Refused> {
        refused(code, option)
    }

    #[test]
    fn options_are_read_as_on_a_command_line() {
        assert_eq!(unix("  "), Ok(vec![]));
        for text in ["--limit-rate 2M -4 --retries 3", "--limit-rate=2M\t--force-ipv4 -R3", "-r2M  -4 -R 3", "'--limit-rate' \"2M\" -4 --retries '3'"] {
            assert_eq!(unix(text).unwrap(), ["--limit-rate=2M", "--force-ipv4", "--retries=3"], "{text}");
            assert_eq!(windows(text), unix(text));
        }
        assert_eq!(unix(r#"--user-agent "My TV" --add-headers 'X-A: "b" c'"#).unwrap(), ["--user-agent=My TV", r#"--add-headers=X-A: "b" c"#]);
        assert_eq!(unix(r#"--add-headers="X-A:b c" --proxy """#).unwrap(), ["--add-headers=X-A:b c", "--proxy="]);
        // A second "=" is the value's.
        let args = "--extractor-args=youtube:player_client=tv,web;lang=bg";
        assert_eq!(unix(&args.replacen('=', " '", 1).replace("bg", "bg'")).unwrap(), [args]);
        assert_eq!(unix(&format!("'{args}'")).unwrap(), [args]);
    }

    #[test]
    fn a_backslash_is_part_of_a_path_on_windows() {
        let path = r"C:\Users\Иван\my cookies.txt";
        assert_eq!(windows(&format!("--cookies \"{path}\" -v")).unwrap(), [&format!("--cookies={path}"), "--verbose"]);
        assert_eq!(windows(r#"--cookies-from-browser "firefox:C:\p\" -4"#).unwrap(), [r"--cookies-from-browser=firefox:C:\p\", "--force-ipv4"]);
        assert_eq!(unix(r"--cookies /home/my\ cookies.txt").unwrap(), ["--cookies=/home/my cookies.txt"]);
        assert_eq!(unix(r#"--user-agent "a\"b\c\\""#).unwrap(), [r#"--user-agent=a"b\c\"#]);
        assert_eq!(unix(r"--user-agent a\").unwrap(), [r"--user-agent=a\"]);
    }

    #[test]
    fn what_is_not_on_the_list_is_refused_by_name() {
        for option in [
            "--exec", "--exec-before-download", "--netrc-cmd", "--config-locations", "--config-location", "--plugin-dirs", "--use-postprocessor",
            "--downloader", "--external-downloader", "--downloader-args", "--ffmpeg-location", "--alias", "--preset-alias", "--js-runtimes",
            "--remote-components", "--enable-file-urls", "--update-to", "--output", "--paths", "--cache-dir", "--batch-file",
            "--load-info-json", "--print-to-file", "--write-pages", "--format", "--download-sections", "--sponsorblock-remove", "--remux-video",
            "--recode-video", "--extract-audio", "--postprocessor-args", "--username", "--password", "--netrc", "--netrc-location", "--video-password",
            "--ap-password", "--client-certificate-password", "--print-traffic", "--simulate",
        ] {
            assert_eq!(unix(&format!("--limit-rate 2M {option} x")), no("not_here", option));
            assert_eq!(unix(&format!("{option}=x")), no("not_here", option));
        }
        for word in ["-f", "-o", "-P", "-x", "-U", "-u", "-p", "-n", "-a", "-t", "-S", "-q", "-J", "-", "--", "https://youtu.be/dQw4w9WgXcQ", "word", "-4v", "–4", "--verbose=1"] {
            assert_eq!(unix(word), no("not_here", word));
        }
        // Only whole names: a shortened one could mean another option in the next version.
        for short in ["--limit", "--prox", "--no-check-certificate", "--Proxy"] {
            assert_eq!(unix(&format!("{short} 1")), no("not_here", short));
        }
        for text in ["--extractor-args youtube-ejs:repo=x/y", "--extractor-args=' YouTube-EJS:dev=true'"] {
            assert_eq!(unix(text), no("not_here", "--extractor-args"));
        }
        for text in ["--compat-options all", "--compat-options=no-certifi,allow-unsafe-ext", "--compat-options ''", "--compat-options=2021"] {
            assert_eq!(unix(text), no("not_here", "--compat-options"), "{text}");
        }
        assert!(unix("--compat-options no-certifi,prefer-legacy-http-handler").is_ok());
        let these = unix("--exec").unwrap_err().these;
        assert!(these.contains(&"--limit-rate") && !these.contains(&"--rate-limit"));
        assert!(OLDER.iter().all(|o| WITH_VALUE.contains(o) || ALONE.contains(o)));
        assert_eq!(unix("--proxy 'a\nb'"), no("not_here", "--proxy"));
        assert_eq!(unix(&format!("--proxy {}", "x".repeat(MAX))), no("not_here", "--proxy"));
    }

    #[test]
    fn a_value_that_is_missing_is_not_taken_from_the_next_option() {
        for (text, option) in [("--proxy", "--proxy"), ("-4 -r", "-r"), ("--proxy --exec", "--proxy"), ("--cookies -v", "--cookies")] {
            assert_eq!(unix(text), no("no_value", option), "{text}");
        }
        assert_eq!(unix("--proxy=--exec").unwrap(), ["--proxy=--exec"], "still one word, and no option");
        assert_eq!(unix("--user-agent 'My TV"), no("quote", ""));
    }

    #[test]
    fn a_cookies_file_has_to_be_there() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("my cookies.txt");
        let change = |path: &Path| Chosen::default().with(Change { options: Some(format!(" --cookies \"{}\" ", path.display())), ..Change::default() });
        assert_eq!(change(&file).unwrap_err().code, "no_file");
        std::fs::write(&file, "").unwrap();
        assert_eq!(change(&file).unwrap().options, format!("--cookies \"{}\"", file.display()));
        assert_eq!(change(Path::new("cookies.txt")).unwrap_err(), Refused { code: "no_file", option: "--cookies".into(), these: vec![] });
    }

    #[test]
    fn what_yt_dlp_has_against_an_option() {
        let mine = unix("--impersonate chrome --limit-rate x").unwrap();
        let says = |words: &str| rejected(&mine, &format!("Usage: yt-dlp [OPTIONS] URL\n\nyt-dlp.exe: error: {words}\n"));
        assert_eq!(says("no such option: --impersonate").as_deref(), Some("--impersonate"));
        assert_eq!(says("no such option: --no-js-runtimes"), None, "one of ours");
        assert_eq!(says("invalid rate limit \"x\" given").as_deref(), Some("invalid rate limit \"x\" given"));
        assert_eq!(rejected(&[], "yt-dlp: error: invalid x"), None);
        assert_eq!(rejected(&mine, "ERROR: [youtube] x: an error: yes"), None);
    }

    #[test]
    fn what_was_chosen_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("youtube/settings.json");
        assert_eq!(Chosen::load(&file), Chosen::default());
        let change = |json: &str| serde_json::from_str::<Change>(json).unwrap();
        let chosen = Chosen::default().with(change(r#"{"lines":720}"#)).unwrap().with(change(r#"{"options":"-4"}"#)).unwrap();
        assert_eq!(chosen, Chosen { lines: 720, options: "-4".into(), ..Chosen::default() });
        chosen.save(&file).unwrap();
        assert_eq!(Chosen::load(&file), chosen);
        assert!(serde_json::from_str::<Change>(r#"{"lines":4320}"#).is_err());
        for (bad, lines) in [("{", 1080), (r#"{"lines":7}"#, 1080), (r#"{"lines":480}"#, 480)] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(Chosen::load(&file), Chosen { lines, ..Chosen::default() });
        }
    }

    #[test]
    fn what_is_chosen_goes_on_the_command_line() {
        assert_eq!(Chosen::default().args(), Ok(vec![]));
        let change = |json: &str| serde_json::from_str::<Change>(json).unwrap();
        let all = change(r#"{"format":"av1","lines":2160,"rate":2,"cookies":"firefox","ipv4":true,"proxy":" socks5://me:word@10.0.0.7:1080 ","options":"-r 5M"}"#);
        let chosen = Chosen::default().with(all).unwrap();
        assert_eq!((chosen.format, chosen.lines), (Format::Av1, 2160));
        let args = ["--limit-rate=2M", "--cookies-from-browser=firefox", "--force-ipv4", "--proxy=socks5://me:word@10.0.0.7:1080", "--limit-rate=5M"];
        assert_eq!(chosen.args().unwrap(), args);
        for (bad, code) in [
            (r#"{"proxy":"ftp://x"}"#, "proxy"),
            (r#"{"proxy":"a b"}"#, "proxy"),
            (r#"{"proxy":"--exec"}"#, "proxy"),
            (r#"{"cookies":"firefox:/etc"}"#, "not_here"),
            (r#"{"cookies":"--exec"}"#, "not_here"),
        ] {
            assert_eq!(chosen.with(change(bad)).unwrap_err().code, code, "{bad}");
        }
        assert_eq!(chosen.with(change(r#"{"proxy":"","cookies":"","ipv4":false,"rate":0,"options":""}"#)).unwrap().args(), Ok(vec![]));
        // One thing in the file that isn't known doesn't take the others along.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"format":"h266","lines":720,"cookies":"lynx","proxy":"10.0.0.7:8080","new":1}"#).unwrap();
        assert_eq!(Chosen::load(&file), Chosen { lines: 720, proxy: "10.0.0.7:8080".into(), ..Chosen::default() });
    }

    #[test]
    fn what_can_be_a_proxy() {
        for yes in ["http://10.0.0.1:8080", "10.0.0.7:8080", "proxy", "HTTP://proxy.example.org:3128/", "socks5h://me:p%40ss@host:1080", "http://[::1]:8080", "https://[::1]"] {
            assert!(is_proxy(yes), "{yes}");
        }
        for no in ["file:/etc/passwd", "ftp://host", "http://", "http://host:port", "host:0", "host:99999", "http://a/b", "http://a b", "-x", "http://-x:1", "http://[::1:80", "http://@", "http://@host", "http://a/b@host:80", "http://a?b@host", "http://a#b@host"] {
            assert!(!is_proxy(no), "{no}");
        }
    }
}
