use crate::state::AppState;
use crate::texts::{LANGUAGES, wanted};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;
use std::net::SocketAddr;
use std::sync::Arc;

#[derive(Embed)]
#[folder = "web/dist"]
struct Assets;

/// index.html, with the console's language in it: the page has its texts before it draws anything.
fn index_page(html: &str, language: &str) -> String {
    let language = LANGUAGES.into_iter().find(|l| *l == language).unwrap_or("en");
    let page = html.replacen(r#"name="ow-language" content="""#, &format!(r#"name="ow-language" content="{language}""#), 1);
    // In English it stays "bg" (pageLanguage in web/src/lib/locales.js says why).
    if language == "en" { page } else { page.replacen(r#"<html lang="bg""#, &format!(r#"<html lang="{language}""#), 1) }
}

pub async fn serve_spa(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let path = uri.path().trim_start_matches('/');
    // Anything that is not a file is a page of the app; it finds out itself which one.
    if path.contains('.') && path != "index.html" {
        if let Some(file) = Assets::get(path) {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            return (StatusCode::OK, [(header::CONTENT_TYPE, mime.as_ref())], file.data).into_response();
        }
    }
    let Some(index) = Assets::get("index.html") else {
        return (StatusCode::NOT_FOUND, "Frontend not built yet. Run `npm run build` in `web/`.").into_response();
    };
    // The first page opened after a fresh install, on this computer, tells its language.
    if crate::auth::is_local(peer.ip()) {
        if let Some(l) = headers.get(header::ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok()).and_then(wanted) {
            state.set_first_language(l);
        }
    }
    let page = index_page(&String::from_utf8_lossy(&index.data), &state.get_settings().language);
    (StatusCode::OK, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response()
}

/// No page of ours inside another one: not in some website, nor, by a redirect, in the projector
/// page's own frame for web pages (src/webpage.rs), which could then reach everything here.
pub async fn never_in_a_frame(mut resp: Response) -> Response {
    let h = resp.headers_mut();
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    // (Beside a policy that a page has already: both count.)
    h.append(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("frame-ancestors 'none'"));
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_says_its_language() {
        let html = include_str!("../web/index.html");
        let de = index_page(html, "de");
        assert!(de.contains(r#"<html lang="de""#) && de.contains(r#"name="ow-language" content="de""#));
        let en = index_page(html, "en");
        assert!(en.contains(r#"<html lang="bg""#) && en.contains(r#"name="ow-language" content="en""#));
        assert_eq!(index_page(html, r#""><script>"#), en, "only a language we have is written into the page");
    }
}
