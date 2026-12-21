//! A tiny in-memory XML tree on top of quick-xml, enough for the song formats (OpenLyrics,
//! OpenSong, ProPresenter, Word/ODT text). Element names are kept without their namespace prefix,
//! the way OpenLP's lxml code matches them with `{*}name` / `localname`.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// Child elements, in order.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    /// Child elements called `name`.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.elements().filter(move |e| e.name == name)
    }

    /// The first child element called `name`.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    /// All text inside this element (descendants included), like lxml's `itertext()`.
    pub fn text_content(&self) -> String {
        let mut out = String::new();
        fn walk(e: &Element, out: &mut String) {
            for n in &e.children {
                match n {
                    Node::Text(t) => out.push_str(t),
                    Node::Element(c) => walk(c, out),
                }
            }
        }
        walk(self, &mut out);
        out
    }
}

fn local(name: &[u8]) -> String {
    let s = String::from_utf8_lossy(name);
    match s.rsplit_once(':') {
        Some((_, l)) => l.to_string(),
        None => s.into_owned(),
    }
}

fn start_element(e: &BytesStart) -> Element {
    let mut el = Element { name: local(e.name().as_ref()), ..Default::default() };
    for a in e.attributes().with_checks(false).flatten() {
        let key = local(a.key.as_ref());
        if key == "xmlns" || a.key.as_ref().starts_with(b"xmlns:") {
            continue;
        }
        let val = a.unescape_value().map(|v| v.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned());
        el.attrs.push((key, val));
    }
    el
}

/// Add text to the element being built, the way libxml2 2.12 (lxml 5.3, what OpenLP 3.1.7
/// ships) with `remove_blank_text` (OpenLP's parser setting) keeps or drops whitespace-only
/// text between elements: it is kept when the element already had "real" text (`had_text`,
/// see [`marks_text`]), or holds text as its first or last child so far; otherwise dropped.
/// Returns false when the text was dropped.
fn push_text(parent: &mut Element, text: &str, drop_blanks: bool, had_text: bool) -> bool {
    if text.is_empty() {
        return true;
    }
    if drop_blanks && is_xml_blank(text) && !had_text {
        let mixed = matches!(parent.children.last(), Some(Node::Text(_)))
            || matches!(parent.children.first(), Some(Node::Text(_)));
        if !mixed {
            return false;
        }
    }
    push_kept(parent, text);
    true
}

fn is_xml_blank(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
}

/// Whether this text (as it is in the file) makes libxml2 2.12 keep later blank text in the
/// same element: its parser flags the element (`*ctxt->space = -2`) when it reports text that
/// holds non-ASCII characters, or that starts with a blank but isn't only blanks (each piece
/// between entity references counts on its own). OpenLyrics files by OpenLP have Cyrillic in
/// nearly every line, so the space between two chords is then kept, as OpenLP keeps it.
fn marks_text(raw: &[u8]) -> bool {
    if raw.iter().any(|b| *b >= 0x80) {
        return true;
    }
    let blank = |b: &u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r');
    let mut rest = raw;
    loop {
        let (piece, next) = match rest.iter().position(|b| *b == b'&') {
            Some(i) => {
                let end = rest[i..].iter().position(|b| *b == b';').map(|j| i + j + 1).unwrap_or(rest.len());
                (&rest[..i], Some(&rest[end..]))
            }
            None => (rest, None),
        };
        if piece.first().is_some_and(blank) && (!piece.iter().all(blank) || next.is_some()) {
            return true;
        }
        match next {
            Some(n) => rest = n,
            None => return false,
        }
    }
}

fn push_kept(parent: &mut Element, text: &str) {
    if let Some(Node::Text(t)) = parent.children.last_mut() {
        t.push_str(text);
    } else {
        parent.children.push(Node::Text(text.to_string()));
    }
}

impl Element {
    /// The element as XML the way lxml's `etree.tostring(el)` writes it (no encoding given:
    /// ASCII, everything else as character references). OpenLP's OpenLyrics import writes the
    /// file it cleaned up like this and parses it again, which decides what blank text survives
    /// (see `marks_text`).
    pub fn to_ascii_xml(&self) -> String {
        fn esc(s: &str, attr: bool, out: &mut String) {
            for c in s.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    '"' if attr => out.push_str("&quot;"),
                    '\r' => out.push_str("&#13;"),
                    '\t' | '\n' if attr => out.push_str(&format!("&#{};", c as u32)),
                    c if c.is_ascii() => out.push(c),
                    c => out.push_str(&format!("&#{};", c as u32)),
                }
            }
        }
        fn write(e: &Element, out: &mut String) {
            out.push('<');
            out.push_str(&e.name);
            for (k, v) in &e.attrs {
                out.push(' ');
                out.push_str(k);
                out.push_str("=\"");
                esc(v, true, out);
                out.push('"');
            }
            if e.children.is_empty() {
                out.push_str("/>");
                return;
            }
            out.push('>');
            for n in &e.children {
                match n {
                    Node::Text(t) => esc(t, false, out),
                    Node::Element(c) => write(c, out),
                }
            }
            out.push_str("</");
            out.push_str(&e.name);
            out.push('>');
        }
        let mut out = String::new();
        write(self, &mut out);
        out
    }
}

/// Deepest element nesting accepted. Code walking the tree (text_content, the Word/ODT readers,
/// and dropping the tree) recurses once per level, so a crafted file nested a million levels
/// deep would overflow the stack. Real song documents stay far below this.
pub const MAX_DEPTH: usize = 256;
/// Most elements accepted in one document, so a small file can't build a tree too big for the
/// memory of a 4 GB machine (a long Word songbook has a few hundred thousand).
pub const MAX_ELEMENTS: usize = 2_000_000;

/// Parse a whole XML document and return its root element. Documents nested deeper than
/// [`MAX_DEPTH`] or with more than [`MAX_ELEMENTS`] elements are refused with
/// `err:too_large`.
pub fn parse(xml: &str, drop_blanks: bool) -> Result<Element, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Element> = vec![Element { name: "#document".into(), ..Default::default() }];
    // Per open element: libxml2's "already had real text" flag (see `marks_text`), and blank
    // text dropped so far that is kept after all if the element ends with nothing else in it
    // (libxml2 keeps `<a> </a>`).
    let mut had_text: Vec<bool> = vec![false];
    let mut dropped_blank: Vec<Option<String>> = vec![None];
    let mut elements = 0usize;
    let count = |elements: &mut usize| -> Result<(), String> {
        *elements += 1;
        if *elements > MAX_ELEMENTS {
            return Err(super::err("too_large", format!("> {MAX_ELEMENTS} XML elements")));
        }
        Ok(())
    };
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                count(&mut elements)?;
                if stack.len() > MAX_DEPTH {
                    return Err(super::err("too_large", format!("XML nested > {MAX_DEPTH} levels")));
                }
                *dropped_blank.last_mut().unwrap() = None;
                stack.push(start_element(&e));
                had_text.push(false);
                dropped_blank.push(None);
            }
            Ok(Event::Empty(e)) => {
                count(&mut elements)?;
                let el = start_element(&e);
                *dropped_blank.last_mut().unwrap() = None;
                stack.last_mut().unwrap().children.push(Node::Element(el));
            }
            Ok(Event::End(_)) => {
                if stack.len() < 2 {
                    return Err("unexpected closing tag".into());
                }
                let mut el = stack.pop().unwrap();
                had_text.pop();
                if let Some(blank) = dropped_blank.pop().flatten() {
                    if el.children.is_empty() {
                        el.children.push(Node::Text(blank));
                    }
                }
                stack.last_mut().unwrap().children.push(Node::Element(el));
            }
            Ok(Event::Text(t)) => {
                let s = t.unescape().map(|c| c.into_owned()).map_err(|e| e.to_string())?;
                if stack.len() > 1 {
                    let flag = *had_text.last().unwrap();
                    if !push_text(stack.last_mut().unwrap(), &s, drop_blanks, flag) {
                        *dropped_blank.last_mut().unwrap() = Some(s);
                    } else if marks_text(t.as_ref()) {
                        *had_text.last_mut().unwrap() = true;
                    }
                }
            }
            Ok(Event::CData(t)) => {
                let s = String::from_utf8_lossy(t.as_ref()).into_owned();
                if stack.len() > 1 {
                    // CDATA is never "blank text" for libxml2.
                    push_kept(stack.last_mut().unwrap(), &s);
                    *dropped_blank.last_mut().unwrap() = None;
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("XML syntax error at position {}: {}", reader.error_position(), e)),
        }
    }
    if stack.len() != 1 {
        return Err("XML document ends before all tags are closed".into());
    }
    let doc = stack.pop().unwrap();
    doc.children
        .into_iter()
        .find_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
        .ok_or_else(|| "empty XML document".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_namespaced_mixed_content() {
        let root = parse(
            r#"<?xml version="1.0"?><song xmlns="http://openlyrics.info/namespace/2009/song" version="0.8">
  <lyrics>
    <verse name="v1"><lines>Слава <chord name="G"/>на Бог<br/>и &amp; мир</lines></verse>
  </lyrics>
</song>"#,
            true,
        )
        .unwrap();
        assert_eq!(root.name, "song");
        assert_eq!(root.attr("version"), Some("0.8"));
        let lines = root.child("lyrics").unwrap().child("verse").unwrap().child("lines").unwrap();
        assert_eq!(lines.text_content(), "Слава на Боги & мир");
        // whitespace between <song> and <lyrics> is dropped
        assert!(root.children.iter().all(|n| matches!(n, Node::Element(_))));
    }

    #[test]
    fn keeps_and_drops_blank_text_like_lxml_5_3() {
        // Each case checked with lxml 5.3.0 / libxml2 2.12.9 (what OpenLP 3.1.7 ships),
        // XMLParser(remove_blank_text=True): the tails of the root's children.
        fn tails(x: &str) -> Vec<Option<String>> {
            let root = parse(x, true).unwrap();
            let mut out = Vec::new();
            let mut it = root.children.iter().peekable();
            while let Some(n) = it.next() {
                if let Node::Element(_) = n {
                    out.push(match it.peek() {
                        Some(Node::Text(t)) => Some(t.clone()),
                        _ => None,
                    });
                }
            }
            out
        }
        let s = |v: &str| Some(v.to_string());
        for (x, want) in [
            ("<l><a/>x<a/> <a/></l>", vec![s("x"), None, None]),
            ("<l><a/><b/> <a/>x</l>", vec![None, None, s("x")]),
            ("<l><a/>Е<a/> <a/></l>", vec![s("Е"), s(" "), None]),
            ("<l><a/>Е<b/> <c/>y</l>", vec![s("Е"), s(" "), s("y")]),
            ("<l><a/>abc<b/> <c/></l>", vec![s("abc"), None, None]),
            ("<l><a/> x<b/> <c/></l>", vec![s(" x"), s(" "), None]),
            ("<l><a/>x <b/> <c/></l>", vec![s("x "), None, None]),
            ("<l><a/>x&amp;y<b/> <c/></l>", vec![s("x&y"), None, None]),
            ("<l><a/>&#1045;<b/> <c/></l>", vec![s("Е"), None, None]),
            ("<l><a/><![CDATA[Е]]><b/> <c/></l>", vec![s("Е"), None, None]),
            ("<l><a/>Е<b><i/>x</b> <c/></l>", vec![s("Е"), s(" "), None]),
            ("<l><a/>x<b/> <c/> x</l>", vec![s("x"), None, s(" x")]),
            ("<l>x<a/> <b/></l>", vec![s(" "), None]),
            ("<l><a>x</a><b/> <c/></l>", vec![None, None, None]),
        ] {
            assert_eq!(tails(x), want, "{x}");
        }
        // Blank text alone in an element is kept; before a child it isn't.
        assert_eq!(parse("<r><l> </l></r>", true).unwrap().child("l").unwrap().text_content(), " ");
        assert!(parse("<l> <a/></l>", true).unwrap().children.iter().all(|n| matches!(n, Node::Element(_))));
    }

    #[test]
    fn rejects_broken_xml() {
        assert!(parse("<song><lyrics></song>", true).is_err());
    }

    #[test]
    fn refuses_documents_too_deep_or_too_big() {
        // A million nested elements: parsing (and dropping the tree) must not overflow the
        // stack; the file is refused with a clear error instead.
        let deep = format!("{}{}", "<a>".repeat(1_000_000), "</a>".repeat(1_000_000));
        let e = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || parse(&deep, true)).unwrap().join().unwrap();
        assert!(e.unwrap_err().starts_with("err:too_large"));
        let ok = format!("{}{}", "<a>".repeat(MAX_DEPTH), "</a>".repeat(MAX_DEPTH));
        assert!(parse(&ok, true).is_ok());
        let wide = format!("<r>{}</r>", "<b/>".repeat(MAX_ELEMENTS + 1));
        assert!(parse(&wide, true).unwrap_err().starts_with("err:too_large"));
    }
}
