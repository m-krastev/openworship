//! Downloading chapters of OpenLP web Bibles (BibleGateway, BibleServer, Crosswalk).
//!
//! OpenLP's HTTPBible fetches a chapter from the website the first time it is needed and stores
//! it in the Bible's own database; later lookups read the database. This module does the same,
//! following OpenLP's extractors in `plugins/bibles/lib/importers/http.py`.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use scraper::{ElementRef, Html, Node, Selector};

use crate::db::bibles::ChapterFetch;
use crate::model::WebBibleMode;
use crate::state::AppState;

/// One download at a time: the console fires a search and a lookup for the same reference
/// together, and the second one must find the chapter already stored.
static DOWNLOAD_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            // The sites serve their normal pages to browsers; OpenLP also sends a browser user agent.
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
            .timeout(Duration::from_secs(15))
            .build()
            .expect("http client")
    })
}

/// Make sure the web Bible chapters a request needs are in the database (download what's missing).
/// Failures are logged and ignored: the lookup then answers from what is stored.
pub async fn ensure(state: &Arc<AppState>, fetches: Vec<ChapterFetch>) {
    if fetches.is_empty() {
        return;
    }
    let _guard = DOWNLOAD_LOCK.lock().await;
    for f in fetches {
        if state.db.bibles.web_chapter_tried(&f) {
            continue;
        }
        let result = fetch_chapter(&f).await;
        state.db.bibles.mark_web_chapter_tried(&f);
        match result {
            Ok(verses) => match state.db.bibles.store_web_chapter(&f, &verses) {
                Ok(true) => tracing::info!("Saved {} {} from {} ({} verses)", f.book_name, f.chapter, f.source, verses.len()),
                Ok(false) => {}
                Err(e) => tracing::warn!("Could not save {} {} into {}: {e:#}", f.book_name, f.chapter, f.bible_id),
            },
            Err(e) => tracing::warn!("Could not download {} {} from {}: {e:#}", f.book_name, f.chapter, f.source),
        }
    }
}

/// The current web Bible setting.
pub fn mode(state: &AppState) -> WebBibleMode {
    state.get_settings().web_bible_mode
}

async fn fetch_chapter(f: &ChapterFetch) -> Result<Vec<(i64, String)>> {
    let source = f.source.to_ascii_lowercase();
    let url = match source.as_str() {
        "bibleserver" => format!(
            "https://www.bibleserver.com/{}/{}{}",
            urlencoding::encode(&f.download_name),
            urlencoding::encode(&f.book_name),
            f.chapter
        ),
        "biblegateway" => format!(
            "https://www.biblegateway.com/passage/?search={}+{}&version={}",
            urlencoding::encode(&f.book_name),
            f.chapter,
            urlencoding::encode(&f.download_name)
        ),
        "crosswalk" => format!(
            "https://www.biblestudytools.com/{}/{}/{}.html",
            urlencoding::encode(&f.download_name),
            urlencoding::encode(&f.book_name.replace(' ', "-").to_lowercase()),
            f.chapter
        ),
        other => return Err(anyhow!("unknown web Bible source {other}")),
    };
    let resp = client().get(&url).send().await.with_context(|| format!("GET {url}"))?;
    if !resp.status().is_success() {
        return Err(anyhow!("{url} answered {}", resp.status()));
    }
    let html = resp.text().await?;
    let verses = match source.as_str() {
        "bibleserver" => parse_bibleserver(&html, f.book_reference_id, f.chapter),
        "biblegateway" => parse_biblegateway(&html, f.chapter),
        _ => parse_crosswalk(&html),
    };
    if verses.is_empty() {
        return Err(anyhow!("no verses found at {url}"));
    }
    Ok(verses)
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn has_class(el: &ElementRef, class: &str) -> bool {
    el.value().classes().any(|c| c == class)
}

/// Text of `el`, leaving out child elements for which `skip` is true.
fn text_without(el: ElementRef, skip: &dyn Fn(&ElementRef) -> bool, out: &mut String) {
    for child in el.children() {
        match child.value() {
            Node::Text(t) => out.push_str(t),
            Node::Element(_) => {
                if let Some(c) = ElementRef::wrap(child) {
                    if !skip(&c) {
                        text_without(c, skip, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn clean(text: &str) -> String {
    text.replace('\u{a0}', " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// First number of a verse label like "16" or "16-17" (some translations join verses).
fn verse_number(label: &str) -> Option<i64> {
    label.trim().trim_matches(|c| c == '[' || c == ']').split('-').next()?.trim().parse().ok()
}

/// BibleServer: `<span class="verse v43003016">` with the number in `.verse-number__group`
/// and the text in `.verse-content--hover`. The class encodes book, chapter and verse, which is
/// checked so a redirect to another chapter is never stored under the wrong one.
fn parse_bibleserver(html: &str, book_reference_id: i64, chapter: i64) -> Vec<(i64, String)> {
    let doc = Html::parse_document(html);
    let Some(article) = doc.select(&sel("article.chapter")).next() else { return Vec::new() };
    let expect = format!("v{:02}{:03}", book_reference_id, chapter);
    let number_sel = sel(".verse-number__group");
    let content_sel = sel(".verse-content--hover");
    let skip = |e: &ElementRef| has_class(e, "footnote-tooltip") || e.value().name() == "noscript";
    let mut out: Vec<(i64, String)> = Vec::new();
    for verse in article.select(&sel("span.verse")) {
        let code = verse.value().classes().find(|c| c.len() == 9 && c.starts_with('v') && c[1..].chars().all(|d| d.is_ascii_digit()));
        if let Some(code) = code {
            if !code.starts_with(&expect) {
                continue;
            }
        }
        let Some(num) = verse.select(&number_sel).next().and_then(|n| verse_number(&n.text().collect::<String>())) else { continue };
        let Some(content) = verse.select(&content_sel).next() else { continue };
        let mut text = String::new();
        text_without(content, &skip, &mut text);
        let text = clean(&text);
        if !text.is_empty() && !out.iter().any(|(v, _)| *v == num) {
            out.push((num, text));
        }
    }
    out
}

/// BibleGateway: verse text sits in `<span class="text John-3-16">` (one or more per verse, one
/// per poetry line), inside `div.result-text-style-normal`. Verse and chapter numbers, cross
/// references, footnotes and section headings are left out, as OpenLP's BGExtract does.
fn parse_biblegateway(html: &str, chapter: i64) -> Vec<(i64, String)> {
    let doc = Html::parse_document(html);
    let Some(div) = doc.select(&sel("div.result-text-style-normal")).next() else { return Vec::new() };
    let skip = |e: &ElementRef| {
        let n = e.value().name();
        (n == "sup" && (has_class(e, "crossreference") || has_class(e, "footnote") || has_class(e, "versenum")))
            || (n == "span" && has_class(e, "chapternum"))
            || (n == "div" && (has_class(e, "footnotes") || has_class(e, "crossrefs")))
    };
    let mut out: Vec<(i64, String)> = Vec::new();
    for span in div.select(&sel("span.text")) {
        // Section headings (h3/h4/h5) also carry "text Book-C-V" spans.
        let in_heading = span.ancestors().filter_map(ElementRef::wrap).any(|a| {
            matches!(a.value().name(), "h2" | "h3" | "h4" | "h5" | "h6")
                || (a.value().name() == "div" && (has_class(&a, "footnotes") || has_class(&a, "crossrefs")))
        });
        let nested = span.ancestors().filter_map(ElementRef::wrap).any(|a| a.value().name() == "span" && has_class(&a, "text"));
        if in_heading || nested {
            continue;
        }
        // "John-3-16": the last two numbers are chapter and verse.
        let Some(code) = span.value().classes().find(|c| *c != "text") else { continue };
        let mut parts = code.rsplitn(3, '-');
        let (Some(v), Some(c)) = (parts.next(), parts.next()) else { continue };
        let (Ok(v), Ok(c)) = (v.parse::<i64>(), c.parse::<i64>()) else { continue };
        if c != chapter {
            continue;
        }
        let mut text = String::new();
        text_without(span, &skip, &mut text);
        let text = clean(&text);
        if text.is_empty() {
            continue;
        }
        match out.iter_mut().find(|(n, _)| *n == v) {
            Some((_, t)) => {
                t.push(' ');
                t.push_str(&text);
            }
            None => out.push((v, text)),
        }
    }
    out.sort_by_key(|(v, _)| *v);
    out
}

/// Crosswalk / BibleStudyTools: `<div data-verse-id="16">`, without links, sups and headings.
fn parse_crosswalk(html: &str) -> Vec<(i64, String)> {
    let doc = Html::parse_document(html);
    let skip = |e: &ElementRef| matches!(e.value().name(), "a" | "sup" | "h3");
    let mut out: Vec<(i64, String)> = Vec::new();
    for div in doc.select(&sel("div[data-verse-id]")) {
        let Some(num) = div.value().attr("data-verse-id").and_then(verse_number) else { continue };
        let mut text = String::new();
        text_without(div, &skip, &mut text);
        let text = clean(&text).replace(" ,", ",").replace(" .", ".").replace(" ;", ";");
        if !text.is_empty() && !out.iter().any(|(v, _)| *v == num) {
            out.push((num, text));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bibleserver_verses() {
        let html = r#"<html><body><article class="chapter">
            <h3><span>Беседата с Никодим</span></h3>
            <span class="verse scroll-elem v43003001 v1"><span class="verse-number"><span class="verse-number__group"><span>1</span></span><span> </span></span><span class="verse-content"><span class="verse-content--hover">Между фарисеите имаше един човек<span class="footnote-tooltip">бел.</span> на име Никодим.</span><span class="verse-references"> (Йн 7:50)</span><noscript>(x)</noscript></span></span>
            <span class="verse scroll-elem v43003002 v2"><span class="verse-number"><span class="verse-number__group"><span>2-3</span></span></span><span class="verse-content"><span class="verse-content--hover">Той дойде&nbsp;нощем.</span></span></span>
            <span class="verse scroll-elem v43004001 v1"><span class="verse-number"><span class="verse-number__group"><span>1</span></span></span><span class="verse-content"><span class="verse-content--hover">Wrong chapter</span></span></span>
            </article></body></html>"#;
        let v = parse_bibleserver(html, 43, 3);
        assert_eq!(
            v,
            vec![
                (1, "Между фарисеите имаше един човек на име Никодим.".to_string()),
                (2, "Той дойде нощем.".to_string()),
            ]
        );
    }

    #[test]
    fn parses_biblegateway_verses() {
        let html = r#"<html><body><div class="version-BPB result-text-style-normal text-html">
            <h3><span id="h1" class="text John-3-1">Беседата с Никодим</span></h3>
            <p class="verse chapter-1"><span class="text John-3-1"><span class="chapternum">3 </span><sup class='crossreference'>(A)</sup>Между фарисеите имаше един човек.</span></p>
            <p class="verse"><span class="text John-3-2"><sup class="versenum">2 </sup>Той дойде<sup class="footnote">[a]</sup> нощем</span></p>
            <p class="line"><span class="text John-3-2">и каза.</span></p>
            <div class="footnotes"><span class="text John-3-9">footnote text</span></div>
            </div></body></html>"#;
        let v = parse_biblegateway(html, 3);
        assert_eq!(
            v,
            vec![
                (1, "Между фарисеите имаше един човек.".to_string()),
                (2, "Той дойде нощем и каза.".to_string()),
            ]
        );
    }
}
