//! Backup file names and which backups to keep.
//!
//! A backup is one file, `OpenWorship backup 2026-12-21 0930.zip` (a second one in the same
//! minute: `… 0930-2.zip`). While it is being written it is called
//! `~$OpenWorship backup 2026-12-21 0930.zip.tmp`: sync clients leave such names alone
//! (MEGA's default exclusions include `~*` and `*.tmp`, Dropbox skips `~$…` temporary files,
//! OneDrive does not sync `.tmp` files or names starting with `~$`), and it is renamed to its
//! final name in one step once it is complete and on disk.
//!
//! Only names that match this pattern exactly are ever listed, kept or deleted: nothing else
//! in the folder (the user's own files in a MEGA folder, say) is touched.

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use std::collections::BTreeSet;

pub const PREFIX: &str = "OpenWorship backup ";
const TEMP_PREFIX: &str = "~$";
const TEMP_SUFFIX: &str = ".tmp";

/// A backup file name, read back.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct BackupName {
    /// When it was made (local time, to the minute).
    pub at: NaiveDateTime,
    /// 1 for the first backup in that minute, 2 for `-2`, …
    pub seq: u32,
}

impl BackupName {
    pub fn file_name(&self) -> String {
        let stamp = self.at.format("%Y-%m-%d %H%M");
        if self.seq <= 1 { format!("{PREFIX}{stamp}.zip") } else { format!("{PREFIX}{stamp}-{}.zip", self.seq) }
    }

    pub fn date(&self) -> NaiveDate {
        self.at.date()
    }
}

/// The name a backup has while it is being written.
pub fn temp_name(final_name: &str) -> String {
    format!("{TEMP_PREFIX}{final_name}{TEMP_SUFFIX}")
}

/// Is this one of our own unfinished backups (left behind by a crash or a power cut)?
pub fn is_own_temp(name: &str) -> bool {
    name.strip_prefix(TEMP_PREFIX).and_then(|n| n.strip_suffix(TEMP_SUFFIX)).is_some_and(|n| parse(n).is_some())
}

fn digits(s: &str, n: usize) -> Option<u32> {
    (s.len() == n && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

/// Read a backup file name; `None` for anything that is not exactly one of ours.
pub fn parse(name: &str) -> Option<BackupName> {
    let rest = name.strip_prefix(PREFIX)?.strip_suffix(".zip")?;
    // "2026-12-21 0930" or "2026-12-21 0930-2"
    let (date, rest) = (rest.get(..10)?, rest.get(10..)?);
    let rest = rest.strip_prefix(' ')?;
    let (hm, seq) = match rest.split_once('-') {
        Some((hm, seq)) => {
            if seq.is_empty() || seq.len() > 4 || seq.starts_with('0') || !seq.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let seq: u32 = seq.parse().ok()?;
            if seq < 2 {
                return None;
            }
            (hm, seq)
        }
        None => (rest, 1),
    };
    let b = date.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (y, m, d) = (digits(&date[..4], 4)?, digits(&date[5..7], 2)?, digits(&date[8..10], 2)?);
    let (h, mi) = (digits(hm.get(..2)?, 2)?, digits(hm.get(2..)?, 2)?);
    let day = NaiveDate::from_ymd_opt(y as i32, m, d)?;
    let time = NaiveTime::from_hms_opt(h, mi, 0)?;
    Some(BackupName { at: NaiveDateTime::new(day, time), seq })
}

/// The name for a backup made at `now` that is not taken yet (`taken`: names in the folder).
pub fn next_name(now: NaiveDateTime, taken: &dyn Fn(&str) -> bool) -> BackupName {
    let at = now.date().and_hms_opt(now.hour(), now.minute(), 0).unwrap_or(now);
    let mut n = BackupName { at, seq: 1 };
    while taken(&n.file_name()) || taken(&temp_name(&n.file_name())) {
        n.seq += 1;
    }
    n
}

/// How many backups to keep.
#[derive(Debug, Clone, Copy)]
pub struct Retention {
    /// The newest `keep` backups.
    pub keep: usize,
    /// And the newest backup of each of the last 12 months before those.
    pub monthly: bool,
}

/// Months a monthly backup is kept for.
pub const MONTHS_KEPT: i32 = 12;

/// Which of `backups` (oldest first or in any order) to delete. `protected`: backups that
/// others depend on (they hold the Bibles or theme pictures a kept backup points to).
pub fn to_prune(backups: &[BackupName], rule: Retention, today: NaiveDate, protected: &BTreeSet<String>) -> Vec<BackupName> {
    let mut sorted: Vec<&BackupName> = backups.iter().collect();
    sorted.sort();
    sorted.reverse(); // newest first
    let keep = rule.keep.max(1);
    let mut kept: BTreeSet<&BackupName> = sorted.iter().take(keep).copied().collect();
    if rule.monthly {
        let month_index = |d: NaiveDate| d.year() * 12 + d.month0() as i32;
        let oldest_month = month_index(today) - MONTHS_KEPT;
        let mut months_seen = BTreeSet::new();
        for b in &sorted {
            let m = month_index(b.date());
            if m >= oldest_month && months_seen.insert(m) {
                // The newest backup of that month (sorted newest first).
                kept.insert(b);
            }
        }
    }
    sorted
        .into_iter()
        .filter(|b| !kept.contains(b) && !protected.contains(&b.file_name()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn names_round_trip() {
        let n = BackupName { at: at("2026-12-21 09:30"), seq: 1 };
        assert_eq!(n.file_name(), "OpenWorship backup 2026-12-21 0930.zip");
        assert_eq!(parse(&n.file_name()), Some(n.clone()));
        let n2 = BackupName { seq: 2, ..n };
        assert_eq!(n2.file_name(), "OpenWorship backup 2026-12-21 0930-2.zip");
        assert_eq!(parse(&n2.file_name()), Some(n2));
        assert_eq!(temp_name("OpenWorship backup 2026-12-21 0930.zip"), "~$OpenWorship backup 2026-12-21 0930.zip.tmp");
        assert!(is_own_temp("~$OpenWorship backup 2026-12-21 0930.zip.tmp"));
    }

    #[test]
    fn only_our_own_names_match() {
        for other in [
            "OpenWorship backup 2026-12-21 0930.zip.tmp",
            "~$OpenWorship backup 2026-12-21 0930.zip",
            "OpenWorship backup 2026-12-21 0930 (1).zip",
            "OpenWorship backup 2026-12-21 0930-1.zip",
            "OpenWorship backup 2026-12-21 0930-02.zip",
            "OpenWorship backup 2026-12-21 0930-.zip",
            "OpenWorship backup 2026-13-21 0930.zip",
            "OpenWorship backup 2026-12-21 2530.zip",
            "OpenWorship backup 2026-12-21 093.zip",
            "OpenWorship backup 2026-12-21  0930.zip",
            "OpenWorship backup 2026-12-21 0930.ZIP",
            "openworship backup 2026-12-21 0930.zip",
            "My OpenWorship backup 2026-12-21 0930.zip",
            "OpenWorship backup 2026-12-21 0930.zip.part",
            "OpenWorship backup 2026-12-21 0930/../x.zip",
            "OpenWorship backup ２０２６-12-21 0930.zip",
            "songs.sqlite",
            "Vacation photos.zip",
            "",
        ] {
            assert_eq!(parse(other), None, "{other:?}");
            assert!(!is_own_temp(other), "{other:?}");
        }
    }

    #[test]
    fn next_name_skips_taken_names() {
        let now = at("2026-12-21 09:30") + chrono::Duration::seconds(42);
        let taken = |n: &str| n == "OpenWorship backup 2026-12-21 0930.zip" || n == "~$OpenWorship backup 2026-12-21 0930-2.zip.tmp";
        assert_eq!(next_name(now, &taken).file_name(), "OpenWorship backup 2026-12-21 0930-3.zip");
        assert_eq!(next_name(now, &|_| false).file_name(), "OpenWorship backup 2026-12-21 0930.zip");
    }

    #[test]
    fn keeps_the_newest_and_one_a_month() {
        // One a day from 2025-10-01 to 2026-12-21.
        let mut all = Vec::new();
        let mut d = NaiveDate::from_ymd_opt(2025, 10, 1).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        while d <= today {
            all.push(BackupName { at: d.and_hms_opt(9, 30, 0).unwrap(), seq: 1 });
            d = d.succ_opt().unwrap();
        }
        let gone = to_prune(&all, Retention { keep: 30, monthly: false }, today, &BTreeSet::new());
        assert_eq!(all.len() - gone.len(), 30);
        assert!(gone.iter().all(|g| g.date() < NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()));

        let gone = to_prune(&all, Retention { keep: 30, monthly: true }, today, &BTreeSet::new());
        let kept: Vec<_> = all.iter().filter(|b| !gone.contains(b)).collect();
        // 30 newest (2026-11-22 .. 2026-12-21) + the last day of each month 2025-12 .. 2026-10
        // (2026-11's newest is already among the 30; 12 months back from 2026-12 is 2025-12).
        let monthly: Vec<String> = kept.iter().filter(|b| b.date() < NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()).map(|b| b.date().to_string()).collect();
        assert_eq!(monthly.first().unwrap(), "2025-12-31");
        assert_eq!(monthly.last().unwrap(), "2026-10-31");
        assert_eq!(monthly.len(), 11);
        assert!(monthly.contains(&"2026-02-28".to_string()));

        // A protected (holder) backup is never deleted.
        let holder = BackupName { at: at("2025-10-01 09:30"), seq: 1 };
        let protected: BTreeSet<String> = [holder.file_name()].into();
        let gone = to_prune(&all, Retention { keep: 30, monthly: true }, today, &protected);
        assert!(!gone.contains(&holder));

        // keep 0 is read as 1: the newest backup is never deleted.
        let gone = to_prune(&all, Retention { keep: 0, monthly: false }, today, &BTreeSet::new());
        assert_eq!(all.len() - gone.len(), 1);
    }
}
