//! Reading song files whose text encoding isn't known in advance: byte-order marks, UTF-8, and
//! the Windows code pages OpenLP offers when it has to ask (Cyrillic CP-1251 matters here).

const CP1250: [&str; 8] = [
    "\u{20AC}\u{FFFD}\u{201A}\u{FFFD}\u{201E}\u{2026}\u{2020}\u{2021}\u{FFFD}\u{2030}\u{0160}\u{2039}\u{015A}\u{0164}\u{017D}\u{0179}",
    "\u{FFFD}\u{2018}\u{2019}\u{201C}\u{201D}\u{2022}\u{2013}\u{2014}\u{FFFD}\u{2122}\u{0161}\u{203A}\u{015B}\u{0165}\u{017E}\u{017A}",
    "\u{00A0}\u{02C7}\u{02D8}\u{0141}\u{00A4}\u{0104}\u{00A6}\u{00A7}\u{00A8}\u{00A9}\u{015E}\u{00AB}\u{00AC}\u{00AD}\u{00AE}\u{017B}",
    "\u{00B0}\u{00B1}\u{02DB}\u{0142}\u{00B4}\u{00B5}\u{00B6}\u{00B7}\u{00B8}\u{0105}\u{015F}\u{00BB}\u{013D}\u{02DD}\u{013E}\u{017C}",
    "\u{0154}\u{00C1}\u{00C2}\u{0102}\u{00C4}\u{0139}\u{0106}\u{00C7}\u{010C}\u{00C9}\u{0118}\u{00CB}\u{011A}\u{00CD}\u{00CE}\u{010E}",
    "\u{0110}\u{0143}\u{0147}\u{00D3}\u{00D4}\u{0150}\u{00D6}\u{00D7}\u{0158}\u{016E}\u{00DA}\u{0170}\u{00DC}\u{00DD}\u{0162}\u{00DF}",
    "\u{0155}\u{00E1}\u{00E2}\u{0103}\u{00E4}\u{013A}\u{0107}\u{00E7}\u{010D}\u{00E9}\u{0119}\u{00EB}\u{011B}\u{00ED}\u{00EE}\u{010F}",
    "\u{0111}\u{0144}\u{0148}\u{00F3}\u{00F4}\u{0151}\u{00F6}\u{00F7}\u{0159}\u{016F}\u{00FA}\u{0171}\u{00FC}\u{00FD}\u{0163}\u{02D9}",
];
const CP1251: [&str; 8] = [
    "\u{0402}\u{0403}\u{201A}\u{0453}\u{201E}\u{2026}\u{2020}\u{2021}\u{20AC}\u{2030}\u{0409}\u{2039}\u{040A}\u{040C}\u{040B}\u{040F}",
    "\u{0452}\u{2018}\u{2019}\u{201C}\u{201D}\u{2022}\u{2013}\u{2014}\u{FFFD}\u{2122}\u{0459}\u{203A}\u{045A}\u{045C}\u{045B}\u{045F}",
    "\u{00A0}\u{040E}\u{045E}\u{0408}\u{00A4}\u{0490}\u{00A6}\u{00A7}\u{0401}\u{00A9}\u{0404}\u{00AB}\u{00AC}\u{00AD}\u{00AE}\u{0407}",
    "\u{00B0}\u{00B1}\u{0406}\u{0456}\u{0491}\u{00B5}\u{00B6}\u{00B7}\u{0451}\u{2116}\u{0454}\u{00BB}\u{0458}\u{0405}\u{0455}\u{0457}",
    "\u{0410}\u{0411}\u{0412}\u{0413}\u{0414}\u{0415}\u{0416}\u{0417}\u{0418}\u{0419}\u{041A}\u{041B}\u{041C}\u{041D}\u{041E}\u{041F}",
    "\u{0420}\u{0421}\u{0422}\u{0423}\u{0424}\u{0425}\u{0426}\u{0427}\u{0428}\u{0429}\u{042A}\u{042B}\u{042C}\u{042D}\u{042E}\u{042F}",
    "\u{0430}\u{0431}\u{0432}\u{0433}\u{0434}\u{0435}\u{0436}\u{0437}\u{0438}\u{0439}\u{043A}\u{043B}\u{043C}\u{043D}\u{043E}\u{043F}",
    "\u{0440}\u{0441}\u{0442}\u{0443}\u{0444}\u{0445}\u{0446}\u{0447}\u{0448}\u{0449}\u{044A}\u{044B}\u{044C}\u{044D}\u{044E}\u{044F}",
];
const CP1252: [&str; 8] = [
    "\u{20AC}\u{FFFD}\u{201A}\u{0192}\u{201E}\u{2026}\u{2020}\u{2021}\u{02C6}\u{2030}\u{0160}\u{2039}\u{0152}\u{FFFD}\u{017D}\u{FFFD}",
    "\u{FFFD}\u{2018}\u{2019}\u{201C}\u{201D}\u{2022}\u{2013}\u{2014}\u{02DC}\u{2122}\u{0161}\u{203A}\u{0153}\u{FFFD}\u{017E}\u{0178}",
    "\u{00A0}\u{00A1}\u{00A2}\u{00A3}\u{00A4}\u{00A5}\u{00A6}\u{00A7}\u{00A8}\u{00A9}\u{00AA}\u{00AB}\u{00AC}\u{00AD}\u{00AE}\u{00AF}",
    "\u{00B0}\u{00B1}\u{00B2}\u{00B3}\u{00B4}\u{00B5}\u{00B6}\u{00B7}\u{00B8}\u{00B9}\u{00BA}\u{00BB}\u{00BC}\u{00BD}\u{00BE}\u{00BF}",
    "\u{00C0}\u{00C1}\u{00C2}\u{00C3}\u{00C4}\u{00C5}\u{00C6}\u{00C7}\u{00C8}\u{00C9}\u{00CA}\u{00CB}\u{00CC}\u{00CD}\u{00CE}\u{00CF}",
    "\u{00D0}\u{00D1}\u{00D2}\u{00D3}\u{00D4}\u{00D5}\u{00D6}\u{00D7}\u{00D8}\u{00D9}\u{00DA}\u{00DB}\u{00DC}\u{00DD}\u{00DE}\u{00DF}",
    "\u{00E0}\u{00E1}\u{00E2}\u{00E3}\u{00E4}\u{00E5}\u{00E6}\u{00E7}\u{00E8}\u{00E9}\u{00EA}\u{00EB}\u{00EC}\u{00ED}\u{00EE}\u{00EF}",
    "\u{00F0}\u{00F1}\u{00F2}\u{00F3}\u{00F4}\u{00F5}\u{00F6}\u{00F7}\u{00F8}\u{00F9}\u{00FA}\u{00FB}\u{00FC}\u{00FD}\u{00FE}\u{00FF}",
];

fn table(cp: &str) -> Option<&'static [&'static str; 8]> {
    match cp.to_ascii_lowercase().replace(['-', '_'], "").as_str() {
        "cp1250" | "windows1250" => Some(&CP1250),
        "cp1251" | "windows1251" => Some(&CP1251),
        "cp1252" | "windows1252" | "latin1" | "iso88591" => Some(&CP1252),
        _ => None,
    }
}

/// Whether `cp` is a code page this module can decode.
pub fn is_supported(cp: &str) -> bool {
    table(cp).is_some()
}

/// Decode single-byte text in a Windows code page. Unknown code pages fall back to CP-1252.
pub fn decode_codepage(bytes: &[u8], cp: &str) -> String {
    let t = table(cp).unwrap_or(&CP1252);
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else {
            let i = (b - 0x80) as usize;
            out.push(t[i / 16].chars().nth(i % 16).unwrap_or('\u{FFFD}'));
        }
    }
    out
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| if little_endian { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decode a text file: honour a byte-order mark, take valid UTF-8 as UTF-8, and otherwise use
/// the code page the operator chose (OpenLP uses chardet and then asks).
pub fn decode_text(bytes: &[u8], fallback_cp: &str) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, false);
    }
    // UTF-16 without a BOM: lots of zero bytes in odd/even positions.
    if bytes.len() >= 4 {
        let zeros_odd = bytes.iter().skip(1).step_by(2).take(200).filter(|b| **b == 0).count();
        let zeros_even = bytes.iter().step_by(2).take(200).filter(|b| **b == 0).count();
        let n = (bytes.len() / 2).min(200);
        if zeros_odd * 2 > n {
            return decode_utf16(bytes, true);
        }
        if zeros_even * 2 > n {
            return decode_utf16(bytes, false);
        }
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => decode_codepage(bytes, fallback_cp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_cyrillic_codepage_and_boms() {
        // "Слава" in CP-1251
        assert_eq!(decode_codepage(&[0xD1, 0xEB, 0xE0, 0xE2, 0xE0], "cp1251"), "Слава");
        assert_eq!(decode_text(&[0xD1, 0xEB, 0xE0, 0xE2, 0xE0], "cp1251"), "Слава");
        assert_eq!(decode_text("Слава".as_bytes(), "cp1252"), "Слава");
        let mut le = vec![0xFF, 0xFE];
        for u in "Аз".encode_utf16() {
            le.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_text(&le, "cp1252"), "Аз");
        assert_eq!(decode_codepage(&[0x80, 0xE9], "cp1252"), "\u{20AC}\u{E9}");
    }
}
