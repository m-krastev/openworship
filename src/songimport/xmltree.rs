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

/// Add text to the element being built, the way libxml2 with `remove_blank_text` (OpenLP's
/// parser setting) keeps or drops whitespace-only text: it is dropped between elements, unless
/// the element already holds text (mixed content).
fn push_text(parent: &mut Element, text: &str, drop_blanks: bool) {
    if text.is_empty() {
        return;
    }
    if drop_blanks && text.trim().is_empty() {
        let mixed = matches!(parent.children.last(), Some(Node::Text(_)))
            || matches!(parent.children.first(), Some(Node::Text(_)));
        if !mixed {
            return;
        }
    }
    if let Some(Node::Text(t)) = parent.children.last_mut() {
        t.push_str(text);
    } else {
        parent.children.push(Node::Text(text.to_string()));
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
                stack.push(start_element(&e))
            }
            Ok(Event::Empty(e)) => {
                count(&mut elements)?;
                let el = start_element(&e);
                stack.last_mut().unwrap().children.push(Node::Element(el));
            }
            Ok(Event::End(_)) => {
                if stack.len() < 2 {
                    return Err("unexpected closing tag".into());
                }
                let el = stack.pop().unwrap();
                stack.last_mut().unwrap().children.push(Node::Element(el));
            }
            Ok(Event::Text(t)) => {
                let s = t.unescape().map(|c| c.into_owned()).map_err(|e| e.to_string())?;
                if stack.len() > 1 {
                    push_text(stack.last_mut().unwrap(), &s, drop_blanks);
                }
            }
            Ok(Event::CData(t)) => {
                let s = String::from_utf8_lossy(t.as_ref()).into_owned();
                if stack.len() > 1 {
                    // CDATA is never "blank text" for libxml2.
                    push_text(stack.last_mut().unwrap(), &s, false);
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
