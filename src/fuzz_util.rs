//! Helpers for the property tests of the parsers that read outside input (song files, service
//! and theme files, Bible references, requests): inputs made by mutating a valid sample, so the
//! random cases reach deep into each parser instead of failing at its first check.

use proptest::prelude::*;

/// Pieces worth splicing into any text format: markup, separators, odd Unicode, control bytes.
pub const COMMON_TOKENS: &[&str] = &[
    "<", ">", "</", "/>", "&", "&amp;", "&#0;", "&#x110000;", "&#99999999;", "\"", "'", "<![CDATA[", "]]>", "<?xml ?>",
    "{", "}", "[", "]", "\\", "\\u", "\\'", "\\'zz", "\\u-1?", "\\u99999999?", ":", ",", ";", "-", "--", "|", "||", "/t", "/n",
    "\n", "\r\n", "\r", "\t", " ", "\u{0}", "\u{feff}", "\u{fffd}", "\u{1f600}", "\u{200b}", "\u{301}", "й", "Слава", "Ω",
    "0", "1", "99999999999999999999", "-1", "\u{c}", "\u{0b}", "\u{85}", "\u{2028}",
];

/// One edit at a relative position (0..=1000 per mille of the input length).
#[derive(Debug, Clone)]
pub enum Edit {
    Insert(u16, usize),
    Delete(u16, u16),
    Duplicate(u16, u16),
    Truncate(u16),
}

fn edits(n_tokens: usize) -> impl Strategy<Value = Vec<Edit>> {
    let edit = prop_oneof![
        4 => (0u16..=1000, 0..n_tokens).prop_map(|(p, t)| Edit::Insert(p, t)),
        2 => (0u16..=1000, 1u16..40).prop_map(|(p, l)| Edit::Delete(p, l)),
        1 => (0u16..=1000, 1u16..200).prop_map(|(p, l)| Edit::Duplicate(p, l)),
        1 => (0u16..=1000).prop_map(Edit::Truncate),
    ];
    proptest::collection::vec(edit, 0..12)
}

fn apply(seed: &str, tokens: &[&str], edits: &[Edit]) -> String {
    let mut chars: Vec<char> = seed.chars().collect();
    let at = |p: u16, len: usize| (p as usize * len) / 1000;
    for e in edits {
        let len = chars.len();
        match *e {
            Edit::Insert(p, t) => {
                let i = at(p, len);
                chars.splice(i..i, tokens[t].chars());
            }
            Edit::Delete(p, l) => {
                let i = at(p, len);
                let j = (i + l as usize).min(len);
                chars.drain(i..j);
            }
            Edit::Duplicate(p, l) => {
                let i = at(p, len);
                let j = (i + l as usize).min(len);
                let piece: Vec<char> = chars[i..j].to_vec();
                chars.splice(j..j, piece);
            }
            Edit::Truncate(p) => chars.truncate(at(p, len)),
        }
    }
    chars.into_iter().collect()
}

/// Text made from one of `seeds` with a few random edits using `tokens` and [`COMMON_TOKENS`].
pub fn mutated(seeds: &'static [&'static str], tokens: &'static [&'static str]) -> impl Strategy<Value = String> {
    let all: Vec<&'static str> = tokens.iter().chain(COMMON_TOKENS).copied().collect();
    let n = all.len();
    (0..seeds.len(), edits(n)).prop_map(move |(s, e)| apply(seeds[s], &all, &e))
}

/// Bytes: mutated text, raw random bytes, or mutated text re-encoded (UTF-16 with or without a
/// byte-order mark, CP-1251-ish high bytes, a stray UTF-8 BOM).
pub fn mutated_bytes(seeds: &'static [&'static str], tokens: &'static [&'static str]) -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => mutated(seeds, tokens).prop_map(String::into_bytes),
        1 => proptest::collection::vec(any::<u8>(), 0..400),
        1 => (mutated(seeds, tokens), any::<bool>(), any::<bool>()).prop_map(|(s, le, bom)| {
            let mut out = Vec::new();
            if bom {
                out.extend_from_slice(if le { &[0xFF, 0xFE] } else { &[0xFE, 0xFF] });
            }
            for u in s.encode_utf16() {
                out.extend_from_slice(&if le { u.to_le_bytes() } else { u.to_be_bytes() });
            }
            // An odd byte count, as a truncated UTF-16 file has.
            if s.len() % 3 == 0 {
                out.pop();
            }
            out
        }),
        1 => (mutated(seeds, tokens), proptest::collection::vec((any::<u16>(), 0x80u8..=0xFF), 0..8)).prop_map(|(s, highs)| {
            let mut b = s.into_bytes();
            for (p, v) in highs {
                if !b.is_empty() {
                    let i = p as usize % b.len();
                    b[i] = v;
                }
            }
            b
        }),
    ]
}

/// A zip archive in memory with the given (name, contents) entries, stored or deflated.
pub fn zip_of(entries: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let method = if deflate { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
        let opts = zip::write::SimpleFileOptions::default().compression_method(method);
        for (name, data) in entries {
            z.start_file(*name, opts).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }
    buf.into_inner()
}

/// Damage a zip: overwrite a few bytes and maybe cut it short.
pub fn damaged_zip(zip: Vec<u8>) -> impl Strategy<Value = Vec<u8>> {
    let len = zip.len().max(1);
    (proptest::collection::vec((0..len, any::<u8>()), 0..6), 0..=len + 1).prop_map(move |(pokes, cut)| {
        let mut z = zip.clone();
        for (i, v) in pokes {
            if i < z.len() {
                z[i] = v;
            }
        }
        z.truncate(cut);
        z
    })
}

/// Runs `f` on a thread with a small stack (like a tokio blocking thread under load) and fails
/// the test if it panics or takes longer than `secs`.
pub fn bounded<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    let start = std::time::Instant::now();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let _ = tx.send(f());
        })
        .unwrap();
    match rx.recv_timeout(std::time::Duration::from_secs(secs)) {
        Ok(v) => v,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("took longer than {secs} s"),
        Err(_) => panic!("panicked after {:?}", start.elapsed()),
    }
}
