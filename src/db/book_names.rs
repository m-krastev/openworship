//! What the books of the Bible are called in other languages than English and Bulgarian (whose names
//! are in bibles.rs): full names and the usual abbreviations, from book_names.json, which
//! scripts/book-names.py makes.

use crate::model::BookInfo;
use std::collections::HashMap;
use std::sync::OnceLock;

/// `name -> OpenLP's book number`, per language.
type Names = HashMap<String, HashMap<String, i64>>;

fn all() -> &'static Names {
    static ALL: OnceLock<Names> = OnceLock::new();
    ALL.get_or_init(|| {
        let file: HashMap<String, HashMap<i64, String>> =
            serde_json::from_str(include_str!("book_names.json")).expect("src/db/book_names.json");
        file.into_iter()
            .map(|(lang, books)| {
                let mut names = HashMap::new();
                for (book, list) in &books {
                    names.extend(list.split(' ').map(|n| (n.to_string(), *book)));
                }
                // Typed without the accents too, where that is no other book ("jo" is João, "jó" Job).
                let mut plain: HashMap<String, Option<i64>> = HashMap::new();
                for (name, book) in &names {
                    let p = fold(name);
                    if !names.contains_key(&p) {
                        plain.entry(p).and_modify(|b| *b = b.filter(|b| b == book)).or_insert(Some(*book));
                    }
                }
                names.extend(plain.into_iter().filter_map(|(n, b)| Some((n, b?))));
                (lang, names)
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
    names.get(name).or_else(|| names.get(&fold(name))).copied()
}

/// The book this means in every language that knows the name.
pub fn in_any(name: &str) -> Option<i64> {
    let mut found = all().keys().filter_map(|l| in_language(l, name));
    let first = found.next()?;
    found.all(|b| b == first).then_some(first)
}

/// The language most of a Bible's books are named in (None for English, Bulgarian and unknown ones).
pub fn language_of(books: &[BookInfo], key: fn(&str) -> String) -> Option<&'static str> {
    let names: Vec<(String, i64)> = books.iter().map(|b| (key(&b.name), b.book_reference_id)).collect();
    let known = |names_in: &HashMap<String, i64>| names.iter().filter(|(n, id)| names_in.get(n) == Some(id)).count();
    let (count, lang) = all().iter().map(|(l, n)| (known(n), l.as_str())).max()?;
    (count * 2 > books.len()).then_some(lang)
}
