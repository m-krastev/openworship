//! The few texts the program itself shows (the menu at the clock, the titles of the system's file
//! dialogs), in the console's languages. The console's own are in web/src/lib (i18n*.js, locales/).

use std::collections::HashMap;
use std::sync::OnceLock;

/// The console's languages, as in web/src/lib/locales.js.
pub const LANGUAGES: [&str; 9] = ["en", "bg", "de", "es", "fr", "pl", "pt-BR", "ro", "ru"];

/// `{ key: { language: text } }`
fn all() -> &'static HashMap<String, HashMap<String, String>> {
    static ALL: OnceLock<HashMap<String, HashMap<String, String>>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("texts.json")).expect("src/texts.json"))
}

/// A text in this language, else in English.
pub fn text(language: &str, key: &str) -> &'static str {
    let t = all().get(key).and_then(|t| t.get(language).or_else(|| t.get("en")));
    debug_assert!(t.is_some(), "no text {key}");
    t.map_or("", String::as_str)
}

/// The first language of an Accept-Language header ("ro-RO,ro;q=0.9,en;q=0.8") that we have. The
/// header comes from the browser, which has it from the system.
pub fn wanted(accept_language: &str) -> Option<&'static str> {
    accept_language.split(',').find_map(|part| {
        let base = |l: &str| l.split(['-', ';']).next().unwrap_or("").trim().to_ascii_lowercase();
        LANGUAGES.into_iter().find(|l| base(l) == base(part))
    })
}

/// The code page of old song files in this language. OpenLP always suggests CP-1252.
pub fn codepage(language: &str) -> &'static str {
    match language {
        "bg" | "ru" => "cp1251",
        "pl" | "ro" => "cp1250",
        _ => "cp1252",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_there_in_every_language() {
        for (key, t) in all() {
            for l in LANGUAGES {
                assert!(t.get(l).is_some_and(|s| !s.trim().is_empty()), "{key} in {l}");
            }
            assert_eq!(t.len(), LANGUAGES.len(), "{key}");
        }
        assert_eq!(text("bg", "add_media"), "Добавяне на медия");
        assert_eq!(text("xx", "add_media"), "Add media");
        let console = include_str!("../web/src/lib/locales.js");
        for l in LANGUAGES {
            assert!(console.contains(&format!("{{ id: '{l}',")), "{l} is in the console's list");
        }
    }

    #[test]
    fn the_systems_language_is_picked_when_we_have_it() {
        assert_eq!(wanted("ro-RO,ro;q=0.9,en-US;q=0.8,en;q=0.7"), Some("ro"));
        assert_eq!(wanted("pt-PT,pt;q=0.9"), Some("pt-BR"));
        assert_eq!(wanted("cs-CZ,cs;q=0.9,de;q=0.8,en;q=0.7"), Some("de"), "the next one wanted");
        assert_eq!(wanted("bg"), Some("bg"));
        assert_eq!(wanted("cs"), None);
        assert_eq!(wanted("*"), None);
        assert_eq!(wanted(""), None);
    }
}
