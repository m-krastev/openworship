//! What the books of the Bible are called in other languages than English and Bulgarian (whose names
//! are in bibles.rs): full names and the usual abbreviations, from book_names.json, which
//! scripts/book-names.py makes.

use crate::model::BookInfo;
use std::collections::HashMap;
use std::sync::OnceLock;

/// `name -> OpenLP's book number` in one language.
struct Names {
    /// As they are written.
    written: HashMap<String, i64>,
    /// Typed without the accents too, where that is no other book ("jo" is João, "jó" Job).
    plain: HashMap<String, i64>,
}

impl Names {
    fn get(&self, name: &str) -> Option<i64> {
        self.written.get(name).or_else(|| self.plain.get(name)).copied()
    }
}

fn all() -> &'static HashMap<String, Names> {
    static ALL: OnceLock<HashMap<String, Names>> = OnceLock::new();
    ALL.get_or_init(|| {
        let file: HashMap<String, HashMap<i64, String>> =
            serde_json::from_str(include_str!("book_names.json")).expect("src/db/book_names.json");
        file.into_iter()
            .map(|(lang, books)| {
                let mut written = HashMap::new();
                for (book, list) in &books {
                    written.extend(list.split(' ').map(|n| (n.to_string(), *book)));
                }
                let mut plain: HashMap<String, Option<i64>> = HashMap::new();
                for (name, book) in &written {
                    let p = fold(name);
                    if !written.contains_key(&p) {
                        plain.entry(p).and_modify(|b| *b = b.filter(|b| b == book)).or_insert(Some(*book));
                    }
                }
                let plain = plain.into_iter().filter_map(|(n, b)| Some((n, b?))).collect();
                (lang, Names { written, plain })
            })
            .collect()
    })
}

/// Without accents: "génesis" -> "genesis".
pub fn fold(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        out.push(match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'ď' => 'd',
            'é' | 'è' | 'ê' | 'ë' | 'ę' | 'ě' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ł' | 'ľ' => 'l',
            'ñ' | 'ń' | 'ň' => 'n',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ő' | 'ø' => 'o',
            'ř' => 'r',
            'ś' | 'š' | 'ş' | 'ș' => 's',
            'ť' | 'ţ' | 'ț' => 't',
            'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' => 'u',
            'ý' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            'ё' => 'е',
            c => c,
        });
    }
    out
}

/// The book a name or abbreviation means in one language. `name` is a key of `normalize_book_key`.
pub fn in_language(language: &str, name: &str) -> Option<i64> {
    let names = all().get(language)?;
    names.get(name).or_else(|| names.get(&fold(name)))
}

/// The book this means in every language that writes it so; if none does, in every language that knows
/// it without its accents ("jó" is Job, though "jo" is another book in French).
pub fn in_any(name: &str) -> Option<i64> {
    let agreed = |found: Vec<i64>| found.iter().all(|b| *b == found[0]).then(|| found.first().copied()).flatten();
    let written: Vec<i64> = all().values().filter_map(|n| n.written.get(name).copied()).collect();
    if !written.is_empty() {
        return agreed(written);
    }
    agreed(all().keys().filter_map(|l| in_language(l, name)).collect())
}

/// The language most of a Bible's books are named in (None for English, Bulgarian and unknown ones).
pub fn language_of(books: &[BookInfo], key: fn(&str) -> String) -> Option<&'static str> {
    let names: Vec<(String, i64)> = books.iter().map(|b| (key(&b.name), b.book_reference_id)).collect();
    let known = |names_in: &Names| names.iter().filter(|(n, id)| names_in.get(n) == Some(*id)).count();
    let (count, lang) = all().iter().map(|(l, n)| (known(n), l.as_str())).max()?;
    (count * 2 > books.len()).then_some(lang)
}
