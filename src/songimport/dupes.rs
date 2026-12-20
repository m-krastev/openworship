//! Duplicate check for the import wizard: same title and (nearly) the same lyrics as a song in
//! the library or earlier in the same import. OpenLP's own duplicate finder (Tools > Find
//! Duplicate Songs, songcompare.py) uses difflib; this is a lighter word-trigram comparison with
//! the same "two thirds of the shorter song" idea.

use std::collections::{HashMap, HashSet};

use crate::xml::openlp_clean_string;

pub struct Candidate {
    pub id: Option<i64>,
    pub title: String,
    title_key: String,
    alt_key: String,
    words: Vec<String>,
    lyrics: String,
}

impl Candidate {
    pub fn new(id: Option<i64>, title: &str, alternate: &str, search_lyrics: &str) -> Self {
        Self {
            id,
            title: title.to_string(),
            title_key: openlp_clean_string(title).trim().to_string(),
            alt_key: openlp_clean_string(alternate).trim().to_string(),
            words: search_lyrics.split_whitespace().map(String::from).collect(),
            lyrics: search_lyrics.split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }

    fn titles(&self) -> impl Iterator<Item = &str> {
        [self.title_key.as_str(), self.alt_key.as_str()].into_iter().filter(|t| !t.is_empty())
    }
}

fn trigrams(words: &[String]) -> HashSet<String> {
    if words.len() < 3 {
        return [words.join(" ")].into_iter().collect();
    }
    words.windows(3).map(|w| w.join(" ")).collect()
}

/// Whether two songs' lyrics are probably the same song.
pub fn lyrics_similar(a: &Candidate, b: &Candidate) -> bool {
    if a.lyrics == b.lyrics {
        return true;
    }
    if a.words.is_empty() || b.words.is_empty() {
        return false;
    }
    let (ta, tb) = (trigrams(&a.words), trigrams(&b.words));
    let common = ta.intersection(&tb).count();
    let smaller = ta.len().min(tb.len()).max(1);
    common * 3 >= smaller * 2
}

/// Probably the same song: a shared title (or alternate title) and similar lyrics, or identical
/// non-empty lyrics.
pub fn is_duplicate(new: &Candidate, old: &Candidate) -> bool {
    if !new.lyrics.is_empty() && new.lyrics == old.lyrics {
        return true;
    }
    let titles_match = new.titles().any(|t| old.titles().any(|o| o == t));
    titles_match && lyrics_similar(new, old)
}

/// Songs to check against, indexed by title and by lyrics.
#[derive(Default)]
pub struct Index {
    songs: Vec<Candidate>,
    by_title: HashMap<String, Vec<usize>>,
    by_lyrics: HashMap<String, usize>,
}

impl Index {
    pub fn add(&mut self, c: Candidate) {
        let i = self.songs.len();
        for t in c.titles() {
            self.by_title.entry(t.to_string()).or_default().push(i);
        }
        if !c.lyrics.is_empty() {
            self.by_lyrics.entry(c.lyrics.clone()).or_insert(i);
        }
        self.songs.push(c);
    }

    /// The first song `new` probably duplicates.
    pub fn find(&self, new: &Candidate) -> Option<&Candidate> {
        if let Some(&i) = self.by_lyrics.get(&new.lyrics) {
            return Some(&self.songs[i]);
        }
        new.titles()
            .filter_map(|t| self.by_title.get(t))
            .flatten()
            .map(|&i| &self.songs[i])
            .find(|old| is_duplicate(new, old))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_duplicates_by_title_and_lyrics() {
        let lib = Candidate::new(Some(7), "Велик е Господ", "", "велик е господ и славен е той в града на нашия бог алилуя ");
        let same_typo = Candidate::new(None, "ВЕЛИК Е ГОСПОД!", "", "велик е господ и славен е той в града на нашия бог алилуя амин");
        let other_song = Candidate::new(None, "Велик е Господ", "", "съвсем друг текст на песента тук");
        let renamed_same_lyrics = Candidate::new(None, "Друго име", "", "велик е господ и славен е той в града на нашия бог алилуя");
        assert!(is_duplicate(&same_typo, &lib));
        assert!(!is_duplicate(&other_song, &lib));
        assert!(is_duplicate(&renamed_same_lyrics, &lib));
        let mut idx = Index::default();
        idx.add(lib);
        assert_eq!(idx.find(&same_typo).and_then(|c| c.id), Some(7));
        assert!(idx.find(&other_song).is_none());
        assert!(idx.find(&renamed_same_lyrics).is_some());
    }
}
