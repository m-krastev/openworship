//! Limits for zip files that come from outside (theme files, service files): a small zip can
//! claim, or really unpack to, gigabytes (a "zip bomb") and fill the disk or the memory of a
//! 4 GB church laptop. The archive's own directory is checked before anything is unpacked, and
//! each entry is then unpacked only up to the size it claimed.

use anyhow::{Result, bail};
use std::io::{Read, Seek, Write};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_entries: usize,
    /// Unpacked size of one entry.
    pub max_entry: u64,
    /// Unpacked size of all entries together.
    pub max_total: u64,
}

pub const MB: u64 = 1024 * 1024;

/// OpenLP service files (.osz): the service JSON plus pictures, presentations, audio, videos and
/// thumbnails. Videos are why these are big; what a small file may unpack to is `check_growth`'s.
pub const SERVICE_FILE: Limits = Limits { max_entries: 20_000, max_entry: 4096 * MB, max_total: 8192 * MB };
/// The biggest service file that can be opened.
pub const SERVICE_UPLOAD_MAX: u64 = 4096 * MB;
/// `service_data.osj`, read into memory.
pub const SERVICE_INDEX_MAX: u64 = 64 * MB;

/// Show a size the way an operator reads it.
pub fn size_text(bytes: u64) -> String {
    if bytes >= 1024 * MB { format!("{:.1} GB", bytes as f64 / (1024 * MB) as f64) } else { format!("{} MB", bytes.div_ceil(MB)) }
}

impl Limits {
    /// Check the entry count and the unpacked sizes the archive declares.
    pub fn check<R: Read + Seek>(&self, zip: &mut zip::ZipArchive<R>) -> Result<()> {
        if zip.len() > self.max_entries {
            bail!("The file holds too many files ({}, at most {})", zip.len(), self.max_entries);
        }
        let mut total: u64 = 0;
        for i in 0..zip.len() {
            let f = zip.by_index_raw(i)?;
            if f.size() > self.max_entry {
                bail!("{} is too big when unpacked ({}, at most {})", f.name(), size_text(f.size()), size_text(self.max_entry));
            }
            total = total.saturating_add(f.size());
        }
        if total > self.max_total {
            bail!("The file is too big when unpacked ({}, at most {})", size_text(total), size_text(self.max_total));
        }
        Ok(())
    }
}

/// More than 2 GB may only come out of an archive that is itself big: videos hardly get smaller in
/// a zip, so a small file that claims gigabytes is a zip bomb. `packed` is the archive's own size.
pub fn check_growth<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, packed: u64) -> Result<()> {
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        total = total.saturating_add(zip.by_index_raw(i)?.size());
    }
    if total > (2048 * MB).max(packed.saturating_mul(4)) {
        bail!("The file is too big when unpacked ({} from {})", size_text(total), size_text(packed));
    }
    Ok(())
}

/// Unpack one entry into `out`, refusing to write more than `declared` bytes (what the archive
/// said it holds, already checked against the limits). Returns the bytes written.
pub fn copy_entry(entry: &mut dyn Read, declared: u64, out: &mut dyn Write) -> Result<u64> {
    let n = std::io::copy(&mut entry.take(declared.saturating_add(1)), out)?;
    if n > declared {
        bail!("A file in the archive unpacks to more than it says (damaged or malicious file)");
    }
    Ok(n)
}

/// Read one (small) entry into memory, at most `max` bytes.
pub fn read_entry(entry: &mut dyn Read, declared: u64, max: u64) -> Result<Vec<u8>> {
    if declared > max {
        bail!("The file's index is too big ({}, at most {})", size_text(declared), size_text(max));
    }
    // What the archive says is only a claim: memory grows as the bytes really come.
    let mut buf = Vec::with_capacity(declared.min(64 * 1024) as usize);
    copy_entry(entry, declared, &mut buf)?;
    Ok(buf)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A deflated entry of `size` zero bytes: tiny on disk, big when unpacked.
    pub fn zeros_zip(name: &str, size: u64) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(size >= 0xFFFF_FFFF);
        z.start_file(name, opts).unwrap();
        let chunk = vec![0u8; MB as usize];
        let mut left = size;
        while left > 0 {
            let n = left.min(MB);
            z.write_all(&chunk[..n as usize]).unwrap();
            left -= n;
        }
        z.finish().unwrap().into_inner()
    }

    /// Change the unpacked size the first entry claims (local header and central directory),
    /// to make an entry that lies about its size.
    pub fn fake_size(zip: &mut [u8], claimed: u32) {
        assert_eq!(&zip[..4], b"PK\x03\x04");
        zip[22..26].copy_from_slice(&claimed.to_le_bytes());
        let cd = zip.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        zip[cd + 24..cd + 28].copy_from_slice(&claimed.to_le_bytes());
    }

    #[test]
    fn checks_declared_and_real_sizes() {
        let limits = Limits { max_entries: 3, max_entry: 2 * MB, max_total: 3 * MB };
        let big = zeros_zip("big.bin", 3 * MB);
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(big)).unwrap();
        let e = limits.check(&mut z).unwrap_err().to_string();
        assert!(e.contains("big.bin is too big"), "{e}");

        // Claims 1 MB, holds 3 MB.
        let mut lying = zeros_zip("lie.bin", 3 * MB);
        fake_size(&mut lying, MB as u32);
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(lying)).unwrap();
        limits.check(&mut z).unwrap();
        let mut f = z.by_index(0).unwrap();
        let declared = f.size();
        assert_eq!(declared, MB);
        let e = copy_entry(&mut f, declared, &mut std::io::sink()).unwrap_err().to_string();
        assert!(e.contains("more than it says"), "{e}");

        let ok = zeros_zip("ok.bin", MB);
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(ok)).unwrap();
        limits.check(&mut z).unwrap();
        let mut f = z.by_index(0).unwrap();
        let d = f.size();
        assert_eq!(copy_entry(&mut f, d, &mut std::io::sink()).unwrap(), MB);
    }

    #[test]
    fn only_a_big_archive_may_unpack_to_gigabytes() {
        let mut z = zeros_zip("a.mp4", 1024);
        fake_size(&mut z, 3_000_000_000);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        assert!(SERVICE_FILE.check(&mut zip).is_ok());
        assert!(check_growth(&mut zip, 200).is_err(), "a small file that claims 3 GB");
        assert!(check_growth(&mut zip, 2_900_000_000).is_ok(), "a service with long videos");
    }
}
