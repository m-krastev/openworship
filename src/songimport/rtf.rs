//! RTF to plain text, ported from OpenLP's `strip_rtf` (songs/lib/__init__.py), which EasyWorship
//! and ProPresenter imports use. Like OpenLP it understands `\uN` escapes, `\'xx` bytes in the
//! font's or document's code page, and skips "destinations" (font tables, pictures, ...).

use super::text::decode_codepage;

const DESTINATIONS: &[&str] = &[
    "aftncn", "aftnsep", "aftnsepc", "annotation", "atnauthor", "atndate", "atnicn", "atnid", "atnparent",
    "atnref", "atntime", "atrfend", "atrfstart", "author", "background", "bkmkend", "bkmkstart", "blipuid",
    "buptim", "category", "colorschememapping", "colortbl", "comment", "company", "creatim", "datafield",
    "datastore", "defchp", "defpap", "do", "doccomm", "docvar", "dptxbxtext", "ebcend", "ebcstart",
    "factoidname", "falt", "fchars", "ffdeftext", "ffentrymcr", "ffexitmcr", "ffformat", "ffhelptext", "ffl",
    "ffname", "ffstattext", "file", "filetbl", "fldinst", "fldtype", "fname", "fontemb", "fontfile", "footer",
    "footerf", "footerl", "footerr", "footnote", "formfield", "ftncn", "ftnsep", "ftnsepc", "g", "generator",
    "gridtbl", "header", "headerf", "headerl", "headerr", "hl", "hlfr", "hlinkbase", "hlloc", "hlsrc", "hsv",
    "htmltag", "info", "keycode", "keywords", "latentstyles", "lchars", "levelnumbers", "leveltext",
    "lfolevel", "linkval", "list", "listlevel", "listname", "listoverride", "listoverridetable", "listpicture",
    "liststylename", "listtable", "listtext", "lsdlockedexcept", "macc", "maccPr", "mailmerge", "maln",
    "malnScr", "manager", "margPr", "mbar", "mbarPr", "mbaseJc", "mbegChr", "mborderBox", "mborderBoxPr",
    "mbox", "mboxPr", "mchr", "mcount", "mctrlPr", "md", "mdeg", "mdegHide", "mden", "mdiff", "mdPr", "me",
    "mendChr", "meqArr", "meqArrPr", "mf", "mfName", "mfPr", "mfunc", "mfuncPr", "mgroupChr", "mgroupChrPr",
    "mgrow", "mhideBot", "mhideLeft", "mhideRight", "mhideTop", "mhtmltag", "mlim", "mlimloc", "mlimlow",
    "mlimlowPr", "mlimupp", "mlimuppPr", "mm", "mmaddfieldname", "mmath", "mmathPict", "mmathPr", "mmaxdist",
    "mmc", "mmcJc", "mmconnectstr", "mmconnectstrdata", "mmcPr", "mmcs", "mmdatasource", "mmheadersource",
    "mmmailsubject", "mmodso", "mmodsofilter", "mmodsofldmpdata", "mmodsomappedname", "mmodsoname",
    "mmodsorecipdata", "mmodsosort", "mmodsosrc", "mmodsotable", "mmodsoudl", "mmodsoudldata",
    "mmodsouniquetag", "mmPr", "mmquery", "mmr", "mnary", "mnaryPr", "mnoBreak", "mnum", "mobjDist", "moMath",
    "moMathPara", "moMathParaPr", "mopEmu", "mphant", "mphantPr", "mplcHide", "mpos", "mr", "mrad", "mradPr",
    "mrPr", "msepChr", "mshow", "mshp", "msPre", "msPrePr", "msSub", "msSubPr", "msSubSup", "msSubSupPr",
    "msSup", "msSupPr", "mstrikeBLTR", "mstrikeH", "mstrikeTLBR", "mstrikeV", "msub", "msubHide", "msup",
    "msupHide", "mtransp", "mtype", "mvertJc", "mvfmf", "mvfml", "mvtof", "mvtol", "mzeroAsc", "mzFrodesc",
    "mzeroWid", "nesttableprops", "nextfile", "nonesttables", "objalias", "objclass", "objdata", "object",
    "objname", "objsect", "objtime", "oldcprops", "oldpprops", "oldsprops", "oldtprops", "oleclsid",
    "operator", "panose", "password", "passwordhash", "pgp", "pgptbl", "picprop", "pict", "pn", "pnseclvl",
    "pntext", "pntxta", "pntxtb", "printim", "private", "propname", "protend", "protstart", "protusertbl",
    "pxe", "result", "revtbl", "revtim", "rsidtbl", "rxe", "shp", "shpgrp", "shpinst", "shppict", "shprslt",
    "shptxt", "sn", "sp", "staticval", "stylesheet", "subject", "sv", "svb", "tc", "template", "themedata",
    "title", "txe", "ud", "upr", "userprops", "wgrffmtfilter", "windowcaption", "writereservation",
    "writereservhash", "xe", "xform", "xmlattrname", "xmlattrvalue", "xmlclose", "xmlname", "xmlnstbl",
    "xmlopen",
];

fn special(word: &str) -> Option<&'static str> {
    Some(match word {
        "\n" | "\r" => "\n",
        "~" => "\u{00A0}",
        "-" => "\u{00AD}",
        "_" => "\u{2011}",
        "par" => "\n",
        "sect" => "\n\n",
        "page" => "\n\n",
        "column" => "\n\n",
        "softpage" => "[---]",
        "softcol" => "[---]",
        "line" => "\n",
        "tab" => "\t",
        "emdash" => "\u{2014}",
        "endash" => "\u{2013}",
        "emspace" => "\u{2003}",
        "enspace" => "\u{2002}",
        "qmspace" => "\u{2005}",
        "bullet" => "\u{2022}",
        "lquote" => "\u{2018}",
        "rquote" => "\u{2019}",
        "ldblquote" => "\u{201C}",
        "rdblquote" => "\u{201D}",
        "ltrmark" => "\u{200E}",
        "rtlmark" => "\u{200F}",
        "zwj" => "\u{200D}",
        "zwnj" => "\u{200C}",
        _ => return None,
    })
}

fn charset_codepage(arg: &str) -> Option<&'static str> {
    Some(match arg {
        "0" => "cp1252",
        "128" => "cp932",
        "129" => "cp949",
        "134" => "cp936",
        "161" => "cp1253",
        "162" => "cp1254",
        "163" => "cp1258",
        "177" => "cp1255",
        "178" => "cp1256",
        "186" => "cp1257",
        "204" => "cp1251",
        "222" => "cp874",
        "238" => "cp1250",
        _ => return None,
    })
}

enum Tok<'a> {
    Word { star: bool, word: String, arg: Option<String> },
    Hex(u8),
    Brace(char),
    Newline,
    Text(&'a str),
}

fn tokenize(text: &str) -> Vec<Tok<'_>> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                // (\\\*)?\\([a-z]{1,32})(-?\d{1,10})?[ ]?
                let mut j = i + 1;
                let mut star = false;
                if b.get(j) == Some(&b'*') && b.get(j + 1) == Some(&b'\\') && b.get(j + 2).is_some_and(|c| c.is_ascii_alphabetic()) {
                    star = true;
                    j += 2;
                }
                if b.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                    let ws = j;
                    while j < b.len() && j - ws < 32 && b[j].is_ascii_alphabetic() {
                        j += 1;
                    }
                    let word = text[ws..j].to_string();
                    let as_ = j;
                    if b.get(j) == Some(&b'-') && b.get(j + 1).is_some_and(|c| c.is_ascii_digit()) {
                        j += 1;
                    }
                    let ds = j;
                    while j < b.len() && j - ds < 10 && b[j].is_ascii_digit() {
                        j += 1;
                    }
                    let arg = if j > ds { Some(text[as_..j].to_string()) } else {
                        j = as_;
                        None
                    };
                    if b.get(j) == Some(&b' ') {
                        j += 1;
                    }
                    out.push(Tok::Word { star, word, arg });
                    i = j;
                    continue;
                }
                // \'xx
                if b.get(i + 1) == Some(&b'\'') && b.get(i + 2).is_some_and(|c| c.is_ascii_hexdigit()) && b.get(i + 3).is_some_and(|c| c.is_ascii_hexdigit()) {
                    out.push(Tok::Hex(u8::from_str_radix(&text[i + 2..i + 4], 16).unwrap_or(b'?')));
                    i += 4;
                    continue;
                }
                // \x (non-letter, not '*')
                match text[i + 1..].chars().next() {
                    Some(c) if c != '*' => {
                        if matches!(c, '\\' | '{' | '}') {
                            out.push(Tok::Text(&text[i + 1..i + 2]));
                        } else {
                            out.push(Tok::Word { star: false, word: c.to_string(), arg: None });
                        }
                        i += 1 + c.len_utf8();
                    }
                    _ => i += 1,
                }
            }
            b'{' | b'}' => {
                out.push(Tok::Brace(b[i] as char));
                i += 1;
            }
            b'\r' | b'\n' => {
                while i < b.len() && (b[i] == b'\r' || b[i] == b'\n') {
                    i += 1;
                }
                out.push(Tok::Newline);
            }
            _ => {
                let s = i;
                while i < b.len() && !matches!(b[i], b'\\' | b'{' | b'}' | b'\r' | b'\n') {
                    i += 1;
                }
                out.push(Tok::Text(&text[s..i]));
            }
        }
    }
    out
}

/// Strip RTF control structures. `default_cp` is used for `\'xx` bytes when neither the current
/// font nor the document names a code page (OpenLP asks the operator in that case).
pub fn strip_rtf(text: &str, default_cp: &str) -> String {
    let mut font = String::new();
    let mut font_table: Vec<(String, String)> = Vec::new();
    let mut stack: Vec<(usize, bool, String)> = Vec::new();
    let mut ignorable = false;
    let mut ucskip: usize = 1;
    let mut curskip: usize = 0;
    let mut out = String::new();
    let mut ebytes: Vec<u8> = Vec::new();
    let mut high_surrogate: Option<u32> = None;

    let encoding_for = |font: &str, table: &[(String, String)]| -> String {
        table
            .iter()
            .find(|(f, _)| f == font)
            .map(|(_, e)| e.clone())
            .unwrap_or_else(|| default_cp.to_string())
    };

    for tok in tokenize(text) {
        let is_hex = matches!(tok, Tok::Hex(_));
        let is_text = matches!(tok, Tok::Text(_));
        if !ebytes.is_empty() && !is_hex && !is_text {
            let enc = encoding_for(&font, &font_table);
            out.push_str(&decode_codepage(&ebytes, &enc));
            ebytes.clear();
        }
        match tok {
            Tok::Brace(c) => {
                curskip = 0;
                if c == '{' {
                    stack.push((ucskip, ignorable, font.clone()));
                } else if let Some((u, ig, f)) = stack.pop() {
                    ucskip = u;
                    ignorable = ig;
                    font = f;
                }
            }
            Tok::Word { star, word, arg } => {
                curskip = 0;
                if DESTINATIONS.contains(&word.as_str()) {
                    ignorable = true;
                } else if let Some(s) = special(&word) {
                    if !ignorable {
                        out.push_str(s);
                    }
                } else if word == "uc" {
                    ucskip = arg.as_deref().and_then(|a| a.parse().ok()).unwrap_or(1);
                } else if word == "u" {
                    let mut c: i64 = arg.as_deref().and_then(|a| a.parse().ok()).unwrap_or(0);
                    if c < 0 {
                        c += 0x10000;
                    }
                    let c = c as u32;
                    if !ignorable {
                        if (0xD800..0xDC00).contains(&c) {
                            high_surrogate = Some(c);
                        } else if (0xDC00..0xE000).contains(&c) {
                            if let Some(h) = high_surrogate.take() {
                                let cp = 0x10000 + ((h - 0xD800) << 10) + (c - 0xDC00);
                                out.extend(char::from_u32(cp));
                            }
                        } else {
                            out.extend(char::from_u32(c));
                        }
                    }
                    curskip = ucskip;
                } else if word == "fonttbl" {
                    ignorable = true;
                } else if word == "f" {
                    font = arg.unwrap_or_default();
                } else if word == "ansicpg" {
                    let enc = format!("cp{}", arg.unwrap_or_default());
                    font_table.retain(|(f, _)| *f != font);
                    font_table.push((font.clone(), enc));
                } else if word == "fcharset" {
                    if !font_table.iter().any(|(f, _)| *f == font) {
                        if let Some(enc) = arg.as_deref().and_then(charset_codepage) {
                            font_table.push((font.clone(), enc.to_string()));
                        }
                    }
                } else if star {
                    ignorable = true;
                }
            }
            Tok::Hex(h) => {
                if curskip > 0 {
                    curskip -= 1;
                } else if !ignorable {
                    ebytes.push(h);
                }
            }
            Tok::Text(t) => {
                if !ignorable {
                    let skip = curskip.min(t.chars().count());
                    curskip -= skip;
                    let rest: String = t.chars().skip(skip).collect();
                    if rest.is_ascii() {
                        ebytes.extend_from_slice(rest.as_bytes());
                    } else {
                        // Raw non-ASCII text (not valid RTF, but some programs write it): keep it.
                        if !ebytes.is_empty() {
                            let enc = encoding_for(&font, &font_table);
                            out.push_str(&decode_codepage(&ebytes, &enc));
                            ebytes.clear();
                        }
                        out.push_str(&rest);
                    }
                }
            }
            Tok::Newline => {}
        }
    }
    if !ebytes.is_empty() {
        let enc = encoding_for(&font, &font_table);
        out.push_str(&decode_codepage(&ebytes, &enc));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_easyworship_style_unicode_rtf() {
        let rtf = r"{\rtf1\ansi\deff0\sdeasyworship2
{\fonttbl{\f0 Tahoma;}}
{\colortbl ;}
{\pard\sdlistlevel0\ltrpar\sdparawordwrap\sa0\sb0\sdewparatemplatestyle101{\*\sdasfactor 1}{\*\sdasbaseline 59.5}{\sdewtemplatestyle101 Verse 1}\par}
{\pard\ltrpar\sa0\sb0{\sdewtemplatestyle101 \u1057?\u1083?\u1072?\u1074?\u1072? \u1085?\u1072? \u1041?\u1086?\u1075?\u1072?}\par}
{\pard\ltrpar\sa0\sb0{\sdewtemplatestyle101 Glory\line to God}\par}
}";
        let text = strip_rtf(rtf, "cp1252");
        assert!(text.contains("Verse 1\n"), "{text:?}");
        assert!(text.contains("Слава на Бога\n"), "{text:?}");
        assert!(text.contains("Glory\nto God"), "{text:?}");
        assert!(!text.contains("Tahoma"));
        assert!(!text.contains("59.5"));
    }

    #[test]
    fn decodes_codepage_bytes_by_font_charset() {
        let rtf = r"{\rtf1\ansi\ansicpg1252{\fonttbl{\f0\fcharset204 Arial;}}\f0 \'d1\'eb\'e0\'e2\'e0\par caf\'e9}";
        // The font says CP-1251, so the bytes are Cyrillic.
        assert_eq!(strip_rtf(rtf, "cp1252"), "Слава\ncafй");
        let rtf2 = r"{\rtf1\ansi\ansicpg1252 caf\'e9}";
        assert_eq!(strip_rtf(rtf2, "cp1251"), "café");
    }
}
