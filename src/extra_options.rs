//! The "extra options" fields in Settings, for a program OpenWorship only drives: the words of a
//! command line, and why an option isn't taken. Which options are is each program's own list.

use serde::Serialize;

/// Why the options aren't taken, as a code the console has a sentence for, and which one it is about.
#[derive(Debug, PartialEq, Serialize)]
pub struct Refused {
    pub code: &'static str,
    pub option: String,
    /// For one that isn't taken at all: those that are.
    pub these: Vec<&'static str>,
}

pub fn refused<T>(code: &'static str, option: &str, these: Vec<&'static str>) -> Result<T, Refused> {
    Err(Refused { code, these, option: option.chars().filter(|c| !c.is_control()).take(60).collect() })
}

/// The words of a command line. On Windows a backslash is a letter of a path; elsewhere it takes
/// away the next one's meaning, as in a shell.
pub fn split(text: &str, windows: bool) -> Result<Vec<String>, Refused> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (None | Some('"'), '\\') if !windows => {
                let next = letters.next_if(|n| quote.is_none() || matches!(n, '"' | '\\'));
                word.get_or_insert_default().push(next.unwrap_or('\\'));
            }
            (_, c) => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return refused("quote", "", vec![]);
    }
    words.extend(word);
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_split_as_on_a_command_line() {
        for windows in [false, true] {
            let split = |text: &str| split(text, windows);
            assert_eq!(split(" \t "), Ok(vec![]));
            assert_eq!(split("--a  b\n'c d' \"e 'f'\" g'h i'\"\" ''").unwrap(), ["--a", "b", "c d", "e 'f'", "gh i", ""]);
            assert_eq!(split("--a \"b"), refused("quote", "", vec![]));
        }
        assert_eq!(split(r#""C:\Мои файлове\" \x"#, true).unwrap(), [r"C:\Мои файлове\", r"\x"]);
        assert_eq!(split(r#"a\ b "c\"d\e" '\' \"#, false).unwrap(), ["a b", r#"c"d\e"#, r"\", r"\"]);
    }
}
