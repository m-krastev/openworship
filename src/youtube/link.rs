//! What the operator pasted: only the video's id is taken from it.

use reqwest::Url;

const HOSTS: [&str; 6] =
    ["youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com", "youtube-nocookie.com", "www.youtube-nocookie.com"];

fn is_id(s: &str) -> bool {
    s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The id of the video a YouTube link is about. Err: what is wrong with it, as a code.
pub fn video_id(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() || text.len() > 2000 {
        return Err("bad_link");
    }
    // Copied without its beginning, as some browsers show it.
    let full = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
    let url = Url::parse(&full).map_err(|_| "bad_link")?;
    let plain = matches!(url.scheme(), "http" | "https") && url.username().is_empty() && url.password().is_none() && url.port().is_none();
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let mut path = url.path_segments().into_iter().flatten();
    let id = match (plain, host.as_str()) {
        (true, "youtu.be" | "www.youtu.be") => path.next().map(str::to_string),
        (true, h) if HOSTS.contains(&h) => match path.next() {
            Some("watch") => url.query_pairs().find(|(k, _)| k == "v").map(|(_, v)| v.into_owned()),
            Some("shorts" | "live" | "embed" | "v") => path.next().map(str::to_string),
            _ => None,
        },
        _ => return Err("bad_link"),
    };
    // A channel, a playlist or the front page.
    id.filter(|id| is_id(id)).ok_or("no_video")
}

pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_video_is_found_in_every_kind_of_link() {
        for link in [
            "https://www.youtube.com/watch?v=dQw4w9WgX-_",
            "  http://youtube.com/watch?app=desktop&v=dQw4w9WgX-_&list=PL123&index=4&t=30s \n",
            "https://m.youtube.com/watch?v=dQw4w9WgX-_#comments",
            "https://music.youtube.com/watch?v=dQw4w9WgX-_&si=abc",
            "https://youtu.be/dQw4w9WgX-_?si=abc&t=5",
            "youtu.be/dQw4w9WgX-_",
            "www.youtube.com/watch?v=dQw4w9WgX-_",
            "https://YouTube.com/shorts/dQw4w9WgX-_",
            "https://www.youtube.com/live/dQw4w9WgX-_?feature=share",
            "https://www.youtube-nocookie.com/embed/dQw4w9WgX-_?rel=0",
        ] {
            assert_eq!(video_id(link).as_deref(), Ok("dQw4w9WgX-_"), "{link}");
        }
        assert_eq!(watch_url("dQw4w9WgX-_"), "https://www.youtube.com/watch?v=dQw4w9WgX-_");
    }

    #[test]
    fn nothing_but_a_youtube_link_is_taken() {
        for link in [
            "",
            "--exec=calc",
            "-J",
            "dQw4w9WgXcQ",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ftp://youtube.com/watch?v=dQw4w9WgXcQ",
            "https://vimeo.com/123",
            "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "https://evil.example/youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com@evil.example/watch?v=dQw4w9WgXcQ",
            "https://user:pw@youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com:8443/watch?v=dQw4w9WgXcQ",
            "https://notyoutu.be/dQw4w9WgXcQ",
        ] {
            assert_eq!(video_id(link), Err("bad_link"), "{link}");
        }
        assert_eq!(video_id(&format!("https://youtu.be/dQw4w9WgXcQ?{}", "a".repeat(3000))), Err("bad_link"));
        for link in [
            "https://www.youtube.com/",
            "https://www.youtube.com/@church/videos",
            "https://www.youtube.com/playlist?list=PL123",
            "https://www.youtube.com/watch?v=../../etc/x",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQQ",
            "https://youtu.be/%2D%2Dexec%20rm",
        ] {
            assert_eq!(video_id(link), Err("no_video"), "{link}");
        }
    }
}
