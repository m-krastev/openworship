//! Big files without big memory: uploads go to a temporary file as they arrive, and files are
//! sent back in pieces (with HTTP Range, which video seeking needs). The church laptop has
//! 4 GB of RAM; a theme with a video background can be hundreds of megabytes.

use axum::{
    RequestExt,
    body::{Body, Bytes},
    extract::Request,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

type ApiError = (StatusCode, String);

/// Pieces a file is sent in.
const CHUNK: usize = 256 * 1024;

/// A new temporary file, open for reading and writing, that the system deletes when it is
/// closed (also when OpenWorship is killed): unlinked at once on macOS/Linux, opened with
/// FILE_FLAG_DELETE_ON_CLOSE on Windows.
pub fn anonymous_temp_file() -> std::io::Result<std::fs::File> {
    let path = std::env::temp_dir().join(format!("openworship-{}.tmp", uuid::Uuid::new_v4()));
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0400_0000); // FILE_FLAG_DELETE_ON_CLOSE
    }
    let file = opts.open(&path)?;
    #[cfg(not(windows))]
    std::fs::remove_file(&path)?;
    Ok(file)
}

/// The request body written to an anonymous temporary file, rewound to the start. The route's
/// `DefaultBodyLimit` still applies (413 when the body is bigger), but the body is never held
/// in memory.
pub async fn body_to_temp_file(req: Request) -> Result<std::fs::File, ApiError> {
    let file = tokio::task::spawn_blocking(anonymous_temp_file)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Cannot make a temporary file: {e}")))?;
    let mut file = write_body(req, tokio::fs::File::from_std(file)).await?.into_std().await;
    file.seek(SeekFrom::Start(0)).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(file)
}

/// The request body written to `path` (created or truncated).
pub async fn body_to_path(req: Request, path: &Path) -> Result<(), ApiError> {
    let file = tokio::fs::File::create(path).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    write_body(req, file).await.map(|_| ())
}

async fn write_body(req: Request, mut out: tokio::fs::File) -> Result<tokio::fs::File, ApiError> {
    let mut stream = req.into_limited_body().into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(body_error)?;
        out.write_all(&chunk).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Cannot save the upload: {e}")))?;
    }
    out.flush().await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Cannot save the upload: {e}")))?;
    Ok(out)
}

/// What axum's own `Bytes` extractor answers: 413 over the limit, 400 for a broken upload.
fn body_error(e: axum::Error) -> ApiError {
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(&e);
    while let Some(s) = source {
        if s.is::<http_body_util::LengthLimitError>() {
            return (StatusCode::PAYLOAD_TOO_LARGE, "The file is too big".into());
        }
        source = s.source();
    }
    (StatusCode::BAD_REQUEST, format!("The upload was interrupted: {e}"))
}

/// Send a file (an anonymous temporary file, typically) from its current position to the end.
pub fn file_response(file: std::fs::File, headers: Vec<(header::HeaderName, String)>) -> Response {
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let pos = {
        let mut f = &file;
        f.stream_position().unwrap_or(0)
    };
    let left = len.saturating_sub(pos);
    let mut resp = file_body(tokio::fs::File::from_std(file), left).into_response();
    for (k, v) in headers {
        if let Ok(v) = HeaderValue::from_str(&v) {
            resp.headers_mut().insert(k, v);
        }
    }
    resp.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(left));
    resp
}

/// `len` bytes of `file` from where it stands, read as the client takes them.
fn file_body(file: tokio::fs::File, len: u64) -> Body {
    let stream = futures_util::stream::unfold((file, len), |(mut f, left)| async move {
        if left == 0 {
            return None;
        }
        let mut buf = vec![0u8; left.min(CHUNK as u64) as usize];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(Bytes::from(buf)), (f, left - n as u64)))
            }
            Err(e) => Some((Err(e), (f, 0))),
        }
    });
    Body::from_stream(stream)
}

/// A file from disk, sent in pieces. Honours a single `Range: bytes=…` request (206), which
/// `<video>` uses to seek and to start playing before the whole file has arrived.
pub async fn serve_file(path: Option<PathBuf>, headers: &HeaderMap) -> Response {
    let Some(p) = path else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(mut file) = tokio::fs::File::open(&p).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(meta) = file.metadata().await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !meta.is_file() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let size = meta.len();
    let mime = mime_guess::from_path(&p).first_or_octet_stream();
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(|v| parse_range(v, size));
    let (status, start, end) = match range {
        None | Some(RangeAsk::Ignore) => (StatusCode::OK, 0, size),
        Some(RangeAsk::Bytes(s, e)) => (StatusCode::PARTIAL_CONTENT, s, e),
        Some(RangeAsk::Unsatisfiable) => {
            return (StatusCode::RANGE_NOT_SATISFIABLE, [(header::CONTENT_RANGE, format!("bytes */{size}"))]).into_response();
        }
    };
    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut resp = file_body(file, end - start).into_response();
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(mime.as_ref()) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(end - start));
    if status == StatusCode::PARTIAL_CONTENT {
        if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{}/{size}", end - 1)) {
            h.insert(header::CONTENT_RANGE, v);
        }
    }
    resp
}

#[derive(Debug, PartialEq)]
enum RangeAsk {
    /// Send the whole file (a range form we don't serve, e.g. several ranges).
    Ignore,
    /// Bytes `start..end` (end exclusive).
    Bytes(u64, u64),
    Unsatisfiable,
}

/// One `bytes=a-b`, `bytes=a-` or `bytes=-n` range (RFC 9110 14.1.2) of a file of `size` bytes.
fn parse_range(v: &str, size: u64) -> RangeAsk {
    let Some(spec) = v.trim().strip_prefix("bytes=") else { return RangeAsk::Ignore };
    if spec.contains(',') {
        return RangeAsk::Ignore;
    }
    let Some((a, b)) = spec.trim().split_once('-') else { return RangeAsk::Ignore };
    let (a, b) = (a.trim(), b.trim());
    let parse = |s: &str| s.parse::<u64>().ok();
    match (a.is_empty(), b.is_empty()) {
        // Last n bytes.
        (true, false) => match parse(b) {
            Some(0) => RangeAsk::Unsatisfiable,
            Some(n) if size > 0 => RangeAsk::Bytes(size.saturating_sub(n), size),
            Some(_) => RangeAsk::Unsatisfiable,
            None => RangeAsk::Ignore,
        },
        (false, _) => {
            let Some(start) = parse(a) else { return RangeAsk::Ignore };
            let end = if b.is_empty() {
                size
            } else {
                match parse(b) {
                    Some(e) if e >= start => e.saturating_add(1).min(size),
                    _ => return RangeAsk::Ignore,
                }
            };
            if start >= size { RangeAsk::Unsatisfiable } else { RangeAsk::Bytes(start, end) }
        }
        (true, true) => RangeAsk::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), RangeAsk::Bytes(0, 100));
        assert_eq!(parse_range("bytes=900-", 1000), RangeAsk::Bytes(900, 1000));
        assert_eq!(parse_range("bytes=900-5000", 1000), RangeAsk::Bytes(900, 1000));
        assert_eq!(parse_range("bytes=-100", 1000), RangeAsk::Bytes(900, 1000));
        assert_eq!(parse_range("bytes=-5000", 1000), RangeAsk::Bytes(0, 1000));
        assert_eq!(parse_range("bytes=1000-", 1000), RangeAsk::Unsatisfiable);
        assert_eq!(parse_range("bytes=-0", 1000), RangeAsk::Unsatisfiable);
        assert_eq!(parse_range("bytes=0-1,5-9", 1000), RangeAsk::Ignore);
        assert_eq!(parse_range("bytes=9-1", 1000), RangeAsk::Ignore);
        assert_eq!(parse_range("items=0-1", 1000), RangeAsk::Ignore);
        assert_eq!(parse_range("bytes=0-18446744073709551615", 1000), RangeAsk::Bytes(0, 1000));
        assert_eq!(parse_range("bytes=1-18446744073709551615", 1000), RangeAsk::Bytes(1, 1000));
        assert_eq!(parse_range("bytes=x-1", 1000), RangeAsk::Ignore);
    }

    #[test]
    fn temp_files_vanish() {
        use std::io::{Read, Write};
        let mut f = anonymous_temp_file().unwrap();
        f.write_all(b"hello").unwrap();
        f.seek(SeekFrom::Start(0)).unwrap();
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        assert_eq!(s, "hello");
    }

    #[tokio::test]
    async fn serves_ranges_and_uploads() {
        use axum::{Router, routing::post};
        use tower::ServiceExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.mp4");
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();

        let mut h = HeaderMap::new();
        h.insert(header::RANGE, HeaderValue::from_static("bytes=1000-1999"));
        let resp = serve_file(Some(path.clone()), &h).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(resp.headers()[header::CONTENT_RANGE], "bytes 1000-1999/300000");
        assert_eq!(resp.headers()[header::CONTENT_TYPE], "video/mp4");
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], &data[1000..2000]);

        let resp = serve_file(Some(path.clone()), &HeaderMap::new()).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers()[header::ACCEPT_RANGES], "bytes");
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], &data[..]);

        h.insert(header::RANGE, HeaderValue::from_static("bytes=400000-"));
        assert_eq!(serve_file(Some(path.clone()), &h).await.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(serve_file(Some(dir.path().join("nope")), &h).await.status(), StatusCode::NOT_FOUND);

        // An upload lands in a temporary file; the route's limit still holds.
        async fn up(req: Request) -> Result<String, ApiError> {
            use std::io::Read;
            let mut f = body_to_temp_file(req).await?;
            let mut v = Vec::new();
            f.read_to_end(&mut v).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
            Ok(v.len().to_string())
        }
        let app = Router::new().route("/up", post(up).layer(axum::extract::DefaultBodyLimit::max(200_000)));
        let req = |n: usize| axum::http::Request::post("/up").body(Body::from(vec![7u8; n])).unwrap();
        let resp = app.clone().oneshot(req(150_000)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(&axum::body::to_bytes(resp.into_body(), 100).await.unwrap()[..], b"150000");
        let resp = app.oneshot(req(250_000)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}
