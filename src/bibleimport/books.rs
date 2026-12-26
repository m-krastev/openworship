//! Canonical 66-book Bible reference table matching OpenLP 3's `book_reference_id` (1..=66)
//! and `testament_reference_id` (1 = Old Testament, 2 = New Testament).

#[derive(Debug, Clone, Copy)]
pub struct CanonicalBook {
    pub ref_id: i64,
    pub testament_id: i64,
    pub name: &'static str,
    pub osis: &'static str,
    pub aliases: &'static [&'static str],
}

/// OpenLP's numbers for the books outside the 66 (its testament 3), with the names they go by.
const APOCRYPHA: &[(i64, &[&str])] = &[
    (67, &["judith", "jdt", "юдит"]),
    (68, &["wisdom", "wis", "wisdomofsolomon", "премъдростсоломонова"]),
    (69, &["tobit", "tob", "товит"]),
    (70, &["sirach", "sir", "ecclesiasticus", "сирах", "премъдростнаисусасинасирахов"]),
    (71, &["baruch", "bar", "варух"]),
    (72, &["1maccabees", "1macc", "1макавеи", "1макавейска"]),
    (73, &["2maccabees", "2macc", "2макавеи", "2макавейска"]),
    (74, &["3maccabees", "3macc", "3макавеи", "3макавейска"]),
    (75, &["4maccabees", "4macc", "4макавеи", "4макавейска"]),
    (76, &["restofdaniel", "adddan"]),
    (77, &["restofesther", "addesth"]),
    (78, &["prayerofmanasses", "prayerofmanasseh", "prman"]),
    (79, &["letterofjeremiah", "epjer", "посланиенаеремия", "посланиеремиево"]),
    (80, &["prayerofazariah", "prazar"]),
    (81, &["susanna", "sus"]),
    (82, &["bel", "belandthedragon"]),
    (83, &["1esdras", "1esd"]),
    (84, &["2esdras", "2esd"]),
];

/// More names the books go by in Bulgarian Bibles (1940, Верен, the revised ones and older spellings).
const BULGARIAN: &[(i64, &[&str])] = &[
    (6, &["исуснавиев"]),
    (9, &["1книганацарете", "1царства"]),
    (10, &["2книганацарете", "2царства"]),
    (11, &["3книганацарете", "3царства"]),
    (12, &["4книганацарете", "4царства"]),
    (13, &["1книганалетописите", "1паралипоменон"]),
    (14, &["2книганалетописите", "2паралипоменон"]),
    (21, &["еклесиаст", "еклисиаст"]),
    (24, &["йеремия"]),
    (25, &["плачътнаеремия", "плачътнайеремия", "плачнаеремия", "плачнайеремия", "плачеремиев"]),
    (26, &["езекил", "езекиил", "йезекиил"]),
    (27, &["данаил", "даниил"]),
    (29, &["иоил", "йоил"]),
    (32, &["йон", "иона"]),
    (36, &["софоний", "софония"]),
    (41, &["марко", "марка"]),
    (43, &["иоан"]),
    (44, &["деяниянаапостолите", "деяниянасветитеапостоли", "деянияапостолски"]),
    (52, &["1солуняни", "1солунци"]),
    (53, &["2солуняни", "2солунци"]),
    (60, &["1петрово", "1петър"]),
    (61, &["2петрово", "2петър"]),
    (62, &["1йоаново", "1йоан", "1иоаново"]),
    (63, &["2йоаново", "2йоан", "2иоаново"]),
    (64, &["3йоаново", "3йоан", "3иоаново"]),
    (65, &["юдово", "юда"]),
    (66, &["откровениенайоан", "откровениетонайоан", "откровениенаиоан"]),
];

/// Books OpenLP has no number for are counted from here.
pub const FIRST_UNKNOWN_REF_ID: i64 = 85;

pub const CANONICAL_BOOKS: &[CanonicalBook] = &[
    CanonicalBook { ref_id: 1, testament_id: 1, name: "Genesis", osis: "Gen", aliases: &["gen", "ge", "gn", "genesis", "битие", "бит"] },
    CanonicalBook { ref_id: 2, testament_id: 1, name: "Exodus", osis: "Exod", aliases: &["exod", "ex", "exo", "exodus", "изход", "изх"] },
    CanonicalBook { ref_id: 3, testament_id: 1, name: "Leviticus", osis: "Lev", aliases: &["lev", "le", "lv", "leviticus", "левит", "лев"] },
    CanonicalBook { ref_id: 4, testament_id: 1, name: "Numbers", osis: "Num", aliases: &["num", "nu", "nm", "nb", "numbers", "числа", "чис"] },
    CanonicalBook { ref_id: 5, testament_id: 1, name: "Deuteronomy", osis: "Deut", aliases: &["deut", "deu", "dt", "deuteronomy", "второзаконие", "вт", "втор"] },
    CanonicalBook { ref_id: 6, testament_id: 1, name: "Joshua", osis: "Josh", aliases: &["josh", "jos", "jsh", "joshua", "исуснавин", "исн"] },
    CanonicalBook { ref_id: 7, testament_id: 1, name: "Judges", osis: "Judg", aliases: &["judg", "jdg", "jg", "jdgs", "judges", "съдии", "съд"] },
    CanonicalBook { ref_id: 8, testament_id: 1, name: "Ruth", osis: "Ruth", aliases: &["ruth", "rth", "ru", "рут"] },
    CanonicalBook { ref_id: 9, testament_id: 1, name: "1 Samuel", osis: "1Sam", aliases: &["1sam", "1sa", "1s", "1samuel", "isamuel", "firstsamuel", "1царе", "1цар", "1сам"] },
    CanonicalBook { ref_id: 10, testament_id: 1, name: "2 Samuel", osis: "2Sam", aliases: &["2sam", "2sa", "2s", "2samuel", "iisamuel", "secondsamuel", "2царе", "2цар", "2сам"] },
    CanonicalBook { ref_id: 11, testament_id: 1, name: "1 Kings", osis: "1Kgs", aliases: &["1kgs", "1ki", "1k", "1kings", "ikings", "firstkings", "3царе", "3цар", "1кнц"] },
    CanonicalBook { ref_id: 12, testament_id: 1, name: "2 Kings", osis: "2Kgs", aliases: &["2kgs", "2ki", "2k", "2kings", "iikings", "secondkings", "4царе", "4цар", "2кнц"] },
    CanonicalBook { ref_id: 13, testament_id: 1, name: "1 Chronicles", osis: "1Chr", aliases: &["1chr", "1ch", "1chron", "1chronicles", "ichronicles", "1летописи", "1лет"] },
    CanonicalBook { ref_id: 14, testament_id: 1, name: "2 Chronicles", osis: "2Chr", aliases: &["2chr", "2ch", "2chron", "2chronicles", "iichronicles", "2летописи", "2лет"] },
    CanonicalBook { ref_id: 15, testament_id: 1, name: "Ezra", osis: "Ezra", aliases: &["ezra", "ezr", "ездра", "езд"] },
    CanonicalBook { ref_id: 16, testament_id: 1, name: "Nehemiah", osis: "Neh", aliases: &["neh", "ne", "nehemiah", "неемия", "неем"] },
    CanonicalBook { ref_id: 17, testament_id: 1, name: "Esther", osis: "Esth", aliases: &["esth", "est", "es", "esther", "естир", "ест"] },
    CanonicalBook { ref_id: 18, testament_id: 1, name: "Job", osis: "Job", aliases: &["job", "jb", "йов"] },
    CanonicalBook { ref_id: 19, testament_id: 1, name: "Psalms", osis: "Ps", aliases: &["ps", "psa", "psm", "pss", "psalm", "psalms", "псалми", "псалм", "пс"] },
    CanonicalBook { ref_id: 20, testament_id: 1, name: "Proverbs", osis: "Prov", aliases: &["prov", "pro", "prv", "pr", "proverbs", "притчи", "прит", "пр"] },
    CanonicalBook { ref_id: 21, testament_id: 1, name: "Ecclesiastes", osis: "Eccl", aliases: &["eccl", "ecc", "ec", "qoh", "ecclesiastes", "еклисиаст", "екл"] },
    CanonicalBook { ref_id: 22, testament_id: 1, name: "Song of Solomon", osis: "Song", aliases: &["song", "sos", "so", "cant", "canticles", "songofsolomon", "songofsongs", "песеннапесните", "песен", "пп"] },
    CanonicalBook { ref_id: 23, testament_id: 1, name: "Isaiah", osis: "Isa", aliases: &["isa", "is", "isaiah", "исая", "ис"] },
    CanonicalBook { ref_id: 24, testament_id: 1, name: "Jeremiah", osis: "Jer", aliases: &["jer", "je", "jr", "jeremiah", "еремия", "ер"] },
    CanonicalBook { ref_id: 25, testament_id: 1, name: "Lamentations", osis: "Lam", aliases: &["lam", "la", "lamentations", "плачеремиев", "плач", "пл"] },
    CanonicalBook { ref_id: 26, testament_id: 1, name: "Ezekiel", osis: "Ezek", aliases: &["ezek", "eze", "ezk", "ezekiel", "езекиил", "ез"] },
    CanonicalBook { ref_id: 27, testament_id: 1, name: "Daniel", osis: "Dan", aliases: &["dan", "da", "dn", "daniel", "даниил", "дан"] },
    CanonicalBook { ref_id: 28, testament_id: 1, name: "Hosea", osis: "Hos", aliases: &["hos", "ho", "hosea", "осия", "ос"] },
    CanonicalBook { ref_id: 29, testament_id: 1, name: "Joel", osis: "Joel", aliases: &["joel", "joe", "jl", "йоил"] },
    CanonicalBook { ref_id: 30, testament_id: 1, name: "Amos", osis: "Amos", aliases: &["amos", "am", "амос", "ам"] },
    CanonicalBook { ref_id: 31, testament_id: 1, name: "Obadiah", osis: "Obad", aliases: &["obad", "ob", "obadiah", "авдий", "авд"] },
    CanonicalBook { ref_id: 32, testament_id: 1, name: "Jonah", osis: "Jonah", aliases: &["jonah", "jon", "jnh", "йона", "йон"] },
    CanonicalBook { ref_id: 33, testament_id: 1, name: "Micah", osis: "Mic", aliases: &["mic", "mc", "micah", "михей", "мих"] },
    CanonicalBook { ref_id: 34, testament_id: 1, name: "Nahum", osis: "Nah", aliases: &["nah", "na", "nahum", "наум"] },
    CanonicalBook { ref_id: 35, testament_id: 1, name: "Habakkuk", osis: "Hab", aliases: &["hab", "hb", "habakkuk", "авакум", "авак"] },
    CanonicalBook { ref_id: 36, testament_id: 1, name: "Zephaniah", osis: "Zeph", aliases: &["zeph", "zep", "zp", "zephaniah", "софония", "соф"] },
    CanonicalBook { ref_id: 37, testament_id: 1, name: "Haggai", osis: "Hag", aliases: &["hag", "hg", "haggai", "агей", "аг"] },
    CanonicalBook { ref_id: 38, testament_id: 1, name: "Zechariah", osis: "Zech", aliases: &["zech", "zec", "zc", "zechariah", "захария", "зах"] },
    CanonicalBook { ref_id: 39, testament_id: 1, name: "Malachi", osis: "Mal", aliases: &["mal", "ml", "malachi", "малахия", "мал"] },
    CanonicalBook { ref_id: 40, testament_id: 2, name: "Matthew", osis: "Matt", aliases: &["matt", "mat", "mt", "matthew", "матей", "мат", "мт"] },
    CanonicalBook { ref_id: 41, testament_id: 2, name: "Mark", osis: "Mark", aliases: &["mark", "mar", "mrk", "mk", "mr", "марк", "мк"] },
    CanonicalBook { ref_id: 42, testament_id: 2, name: "Luke", osis: "Luke", aliases: &["luke", "luk", "lk", "лука", "лук", "лк"] },
    CanonicalBook { ref_id: 43, testament_id: 2, name: "John", osis: "John", aliases: &["john", "joh", "jhn", "jn", "йоан", "йн"] },
    CanonicalBook { ref_id: 44, testament_id: 2, name: "Acts", osis: "Acts", aliases: &["acts", "act", "ac", "actsoftheapostles", "деяния", "деян"] },
    CanonicalBook { ref_id: 45, testament_id: 2, name: "Romans", osis: "Rom", aliases: &["rom", "ro", "rm", "romans", "римляни", "рим"] },
    CanonicalBook { ref_id: 46, testament_id: 2, name: "1 Corinthians", osis: "1Cor", aliases: &["1cor", "1co", "1corinthians", "icorinthians", "1коринтяни", "1кор"] },
    CanonicalBook { ref_id: 47, testament_id: 2, name: "2 Corinthians", osis: "2Cor", aliases: &["2cor", "2co", "2corinthians", "iicorinthians", "2коринтяни", "2кор"] },
    CanonicalBook { ref_id: 48, testament_id: 2, name: "Galatians", osis: "Gal", aliases: &["gal", "ga", "galatians", "галатяни", "гал"] },
    CanonicalBook { ref_id: 49, testament_id: 2, name: "Ephesians", osis: "Eph", aliases: &["eph", "ephes", "ephesians", "ефесяни", "еф"] },
    CanonicalBook { ref_id: 50, testament_id: 2, name: "Philippians", osis: "Phil", aliases: &["phil", "php", "pp", "philippians", "филипяни", "фил"] },
    CanonicalBook { ref_id: 51, testament_id: 2, name: "Colossians", osis: "Col", aliases: &["col", "co", "colossians", "колосяни", "кол"] },
    CanonicalBook { ref_id: 52, testament_id: 2, name: "1 Thessalonians", osis: "1Thess", aliases: &["1thess", "1thes", "1th", "1thessalonians", "1солунци", "1сол"] },
    CanonicalBook { ref_id: 53, testament_id: 2, name: "2 Thessalonians", osis: "2Thess", aliases: &["2thess", "2thes", "2th", "2thessalonians", "2солунци", "2сол"] },
    CanonicalBook { ref_id: 54, testament_id: 2, name: "1 Timothy", osis: "1Tim", aliases: &["1tim", "1ti", "1timothy", "1тимотей", "1тим"] },
    CanonicalBook { ref_id: 55, testament_id: 2, name: "2 Timothy", osis: "2Tim", aliases: &["2tim", "2ti", "2timothy", "2тимотей", "2тим"] },
    CanonicalBook { ref_id: 56, testament_id: 2, name: "Titus", osis: "Titus", aliases: &["titus", "tit", "ti", "тит"] },
    CanonicalBook { ref_id: 57, testament_id: 2, name: "Philemon", osis: "Phlm", aliases: &["phlm", "phm", "philemon", "филимон", "филм"] },
    CanonicalBook { ref_id: 58, testament_id: 2, name: "Hebrews", osis: "Heb", aliases: &["heb", "he", "hebrews", "евреи", "евр"] },
    CanonicalBook { ref_id: 59, testament_id: 2, name: "James", osis: "Jas", aliases: &["jas", "jam", "jm", "james", "яков", "як"] },
    CanonicalBook { ref_id: 60, testament_id: 2, name: "1 Peter", osis: "1Pet", aliases: &["1pet", "1pe", "1pt", "1p", "1peter", "1петър", "1пет"] },
    CanonicalBook { ref_id: 61, testament_id: 2, name: "2 Peter", osis: "2Pet", aliases: &["2pet", "2pe", "2pt", "2p", "2peter", "2петър", "2пет"] },
    CanonicalBook { ref_id: 62, testament_id: 2, name: "1 John", osis: "1John", aliases: &["1john", "1jn", "1jo", "1jhn", "1j", "1йоан", "1йн"] },
    CanonicalBook { ref_id: 63, testament_id: 2, name: "2 John", osis: "2John", aliases: &["2john", "2jn", "2jo", "2jhn", "2j", "2йоан", "2йн"] },
    CanonicalBook { ref_id: 64, testament_id: 2, name: "3 John", osis: "3John", aliases: &["3john", "3jn", "3jo", "3jhn", "3j", "3йоан", "3йн"] },
    CanonicalBook { ref_id: 65, testament_id: 2, name: "Jude", osis: "Jude", aliases: &["jude", "jud", "jd", "юда"] },
    CanonicalBook { ref_id: 66, testament_id: 2, name: "Revelation", osis: "Rev", aliases: &["rev", "re", "rv", "revelation", "revelationofjohn", "apocalypse", "откровение", "откр"] },
];

pub fn canonical_by_ref_id(ref_id: i64) -> Option<&'static CanonicalBook> {
    if (1..=66).contains(&ref_id) {
        Some(&CANONICAL_BOOKS[(ref_id - 1) as usize])
    } else {
        None
    }
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Resolve a book number (`"1"`..`"66"`), OSIS ID (`"Gen"`, `"1Cor"`), a name or abbreviation (English,
/// Bulgarian, or one of the languages of db/book_names.rs) to OpenLP's canonical `book_reference_id` (1..=66).
pub fn resolve_book_ref_id(input: &str) -> Option<i64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(n) = trimmed.parse::<i64>() {
        if (1..=66).contains(&n) {
            return Some(n);
        }
    }
    let norm = normalize(trimmed);
    if norm.is_empty() {
        return None;
    }
    // 1. Exact OSIS ID or alias match
    for b in CANONICAL_BOOKS {
        if b.osis.eq_ignore_ascii_case(&norm) || b.aliases.contains(&norm.as_str()) {
            return Some(b.ref_id);
        }
    }
    if let Some((id, _)) = BULGARIAN.iter().chain(APOCRYPHA).find(|(_, names)| names.contains(&norm.as_str())) {
        return Some(*id);
    }
    // 2. Prefix match on canonical English name or alias (at least 3 chars to avoid ambiguity)
    if norm.chars().count() >= 3 {
        for b in CANONICAL_BOOKS {
            if normalize(b.name).starts_with(&norm)
                || b.aliases.iter().any(|a| a.starts_with(&norm))
            {
                return Some(b.ref_id);
            }
        }
    }
    crate::db::book_names::in_any(&norm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_book_names_of_other_languages() {
        for (id, name) in [(1, "1. Mose"), (7, "Juízes"), (18, "Jó"), (43, "Иоанна"), (43, "João"), (46, "I List do Koryntian"), (11, "1 Împăraţi"), (66, "Apocalypse")] {
            assert_eq!(resolve_book_ref_id(name), Some(id), "{name}");
        }
        let all: std::collections::BTreeMap<String, std::collections::BTreeMap<i64, String>> =
            serde_json::from_str(include_str!("../db/book_names.json")).unwrap();
        for (lang, books) in &all {
            for (id, names) in books {
                // (Shorter ones are other books in English: "Jn" and "Is" and the like.)
                for name in names.split(' ').filter(|n| n.chars().count() > 3) {
                    assert_eq!(resolve_book_ref_id(name), Some(*id), "{name} ({lang})");
                }
            }
        }
    }

    #[test]
    fn knows_the_book_names_of_bulgarian_bibles() {
        let wrong: Vec<_> = [
            (1, "Битие"), (6, "Исус Навин"), (6, "Исус Навиев"), (9, "1 Царе"), (9, "1 Книга на Царете"), (12, "4 Книга на Царете"),
            (13, "1 Летописи"), (14, "2 Книга на Летописите"), (15, "Ездра"), (16, "Неемия"), (17, "Естир"), (18, "Йов"),
            (21, "Еклесиаст"), (21, "Еклисиаст"), (22, "Песен на песните"), (23, "Исая"), (24, "Еремия"), (24, "Йеремия"),
            (25, "Плач Еремиев"), (25, "Плачът на Еремия"), (25, "Плачът на Йеремия"), (25, "Плач на Еремия"),
            (26, "Езекиил"), (26, "Езекил"), (26, "Йезекиил"), (27, "Даниил"), (27, "Данаил"), (29, "Йоил"), (29, "Иоил"),
            (31, "Авдий"), (32, "Йона"), (32, "Йон"), (36, "Софония"), (36, "Софоний"), (40, "Матей"), (41, "Марк"), (41, "Марко"),
            (43, "Йоан"), (44, "Деяния"), (44, "Деяния на апостолите"), (45, "Римляни"), (46, "1 Коринтяни"), (52, "1 Солунци"),
            (53, "2 Солуняни"), (54, "1 Тимотей"), (57, "Филимон"), (50, "Филипяни"), (58, "Евреи"), (59, "Яков"),
            (60, "1 Петрово"), (61, "2 Петър"), (62, "1 Йоаново"), (63, "2 Йоан"), (64, "3 Йоаново"), (65, "Юда"),
            (66, "Откровение"), (66, "Откровение на Йоан"), (66, "Откровението на Йоан"),
            (69, "Tobit"), (72, "1 Macc"), (67, "Judith"), (7, "Judges"), (65, "Jude"),
        ]
        .into_iter()
        .filter(|(id, name)| resolve_book_ref_id(name) != Some(*id))
        .map(|(id, name)| (id, name, resolve_book_ref_id(name)))
        .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
