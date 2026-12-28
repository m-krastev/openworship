//! Puts YouTube's H.264 or AV1 video and its AAC sound together in one ordinary MP4 file.
//!
//! YouTube has everything above 360p as two files. yt-dlp would call ffmpeg to put them together,
//! 70 MB or more to download for copying samples from two files into one, which is all this does.
//! Nothing is decoded. YouTube's files are usually "fragmented" (small index parts all through the
//! file), ordinary ones are taken too; the result has one index at its start, so every player can
//! jump about in it.
//!
//! Strict on purpose: anything in the files that isn't fully understood is refused (the caller then
//! tries ffmpeg, if there is one) rather than written into a doubtful video. The files come from
//! outside: every size and place in them is checked before it is used, only their indexes are held
//! in memory, and the finished file is read back before it counts.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// The index of a file, or of one fragment, is far smaller.
const MAX_INDEX: u64 = 32 * 1024 * 1024;
/// 12 hours of 60 frames a second.
const MAX_SAMPLES: usize = 2_600_000;
/// Times of the whole film are in milliseconds.
const MOVIE_SCALE: u32 = 1000;

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("cannot be put together: {what}"))
}

fn name(kind: &[u8; 4]) -> String {
    kind.escape_ascii().to_string()
}

// --- Boxes ---

/// The bytes of a box, read from the front.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or_else(|| bad("a part is cut short"))?;
        self.0 = b;
        Ok(a)
    }
    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    /// Version (0 or 1) and flags.
    fn full(&mut self) -> io::Result<(u8, u32)> {
        let v = self.u32()?;
        if v >> 24 > 1 {
            return Err(bad("a part in a version not known here"));
        }
        Ok(((v >> 24) as u8, v & 0xff_ffff))
    }
    /// A number that is 8 bytes long in version 1 of a box and 4 in version 0.
    fn long(&mut self, version: u8) -> io::Result<u64> {
        if version == 1 { self.u64() } else { Ok(self.u32()?.into()) }
    }
    fn end(&self) -> io::Result<()> {
        if self.0.is_empty() { Ok(()) } else { Err(bad("a part is longer than it should be")) }
    }
}

type Boxes<'a> = Vec<([u8; 4], &'a [u8])>;

/// The boxes `body` is made of, which must all be of a known kind.
fn boxes<'a>(body: &'a [u8], known: &[&[u8; 4]]) -> io::Result<Boxes<'a>> {
    let mut b = Bytes(body);
    let mut out = Vec::new();
    while !b.0.is_empty() {
        let size = b.u32()? as usize;
        let kind: [u8; 4] = b.take(4)?.try_into().unwrap();
        // Long and open-ended sizes are for the big parts of a file, not for what is inside them.
        let inner = b.take(size.checked_sub(8).ok_or_else(|| bad("a part's size"))?)?;
        if !known.contains(&&kind) {
            return Err(bad(&format!("it has a part of a kind not known here ({})", name(&kind))));
        }
        out.push((kind, inner));
    }
    Ok(out)
}

fn maybe<'a>(list: &Boxes<'a>, kind: &[u8; 4]) -> io::Result<Option<&'a [u8]>> {
    let mut found = list.iter().filter(|(k, _)| k == kind).map(|(_, body)| *body);
    let first = found.next();
    if found.next().is_some() { Err(bad(&format!("more than one {}", name(kind)))) } else { Ok(first) }
}

fn one<'a>(list: &Boxes<'a>, kind: &[u8; 4]) -> io::Result<&'a [u8]> {
    maybe(list, kind)?.ok_or_else(|| bad(&format!("no {}", name(kind))))
}

/// A box that lies in the file itself: its kind, where its content starts and where it ends.
struct Part {
    kind: [u8; 4],
    at: u64,
    start: u64,
    end: u64,
}

fn part_at(r: &mut (impl Read + Seek), at: u64, len: u64) -> io::Result<Part> {
    let cut = || bad("it is cut short");
    if len - at < 8 {
        return Err(cut());
    }
    r.seek(SeekFrom::Start(at))?;
    let mut head = [0u8; 16];
    r.read_exact(&mut head[..8])?;
    let kind = head[4..8].try_into().unwrap();
    let (size, start) = match u32::from_be_bytes(head[..4].try_into().unwrap()) {
        0 => return Err(bad("a part of unknown length")),
        1 if len - at < 16 => return Err(cut()),
        1 => {
            r.read_exact(&mut head[8..])?;
            (u64::from_be_bytes(head[8..].try_into().unwrap()), 16)
        }
        n => (n.into(), 8),
    };
    let end = at.checked_add(size).filter(|e| size >= start && *e <= len).ok_or_else(cut)?;
    Ok(Part { kind, at, start: at + start, end })
}

fn content(r: &mut (impl Read + Seek), p: &Part, max: u64) -> io::Result<Vec<u8>> {
    if p.end - p.start > max {
        return Err(bad("its index is too big"));
    }
    r.seek(SeekFrom::Start(p.start))?;
    let mut body = vec![0; (p.end - p.start) as usize];
    r.read_exact(&mut body)?;
    Ok(body)
}

// --- Reading a source ---

#[derive(Debug, Clone, Copy, PartialEq)]
struct Sample {
    offset: u64,
    size: u32,
    duration: u32,
    /// Shown this much later than its turn (frames that depend on later ones). Read as signed also
    /// from version 0 of the tables, as ffmpeg and Chrome do: some programs write negative ones there.
    shift: i32,
    /// A picture of its own: a player can start here.
    key: bool,
}

/// What a fragment's samples are like where it doesn't say.
#[derive(Default, Clone, Copy)]
struct Defaults {
    duration: u32,
    size: u32,
    flags: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Picture,
    Sound,
}

impl Kind {
    fn handler(self) -> &'static [u8; 4] {
        if self == Kind::Picture { b"vide" } else { b"soun" }
    }
    fn media_header(self) -> &'static [u8; 4] {
        if self == Kind::Picture { b"vmhd" } else { b"smhd" }
    }
}

struct Track {
    kind: Kind,
    id: u32,
    scale: u32,
    language: u16,
    /// tkhd from its second reserved field on: layer, volume, matrix, width, height.
    place: [u8; 60],
    handler: Vec<u8>,
    media_header: Vec<u8>,
    description: Vec<u8>,
    /// How many bytes tell the length of a piece of a picture (H.264's NAL units).
    prefix: usize,
    /// Where in the track the showing starts, and how much later than the film's start.
    media_start: Option<u64>,
    delay_ms: u64,
    /// How long it is shown, where the file says.
    shown_ms: Option<u64>,
    samples: Vec<Sample>,
    /// Where the track is in its own time, and where its first sample was: the new file starts there.
    clock: u64,
    first: u64,
}

/// The one sample description, H.264, AV1 or AAC: the length of what tells a picture's pieces apart
/// (0: it has none).
fn description(stsd: &[u8], kind: Kind) -> io::Result<usize> {
    let mut b = Bytes(stsd);
    b.full()?;
    if b.u32()? != 1 {
        return Err(bad("more than one description of its samples"));
    }
    let av1 = b.0.get(4..8) == Some(b"av01");
    let (codec, fixed): (&[u8; 4], _) = if kind == Kind::Sound { (b"mp4a", 28) } else { (if av1 { b"av01" } else { b"avc1" }, 78) };
    let entry = boxes(b.0, &[codec]).map_err(|_| bad("neither H.264, AV1 nor AAC, or protected"))?;
    let mut entry = Bytes(one(&entry, codec)?);
    let head = entry.take(fixed)?;
    if head.get(6..8) != Some(&[0, 1]) || (kind == Kind::Sound && head[8..10] != [0, 0]) {
        return Err(bad("the description of its samples"));
    }
    if kind == Kind::Sound {
        one(&boxes(entry.0, &[b"esds", b"btrt"])?, b"esds")?;
        return Ok(0);
    }
    if av1 {
        let config = boxes(entry.0, &[b"av1C", b"btrt", b"colr", b"pasp", b"clap", b"fiel", b"mdcv", b"clli"])?;
        // Marker and version; AV1's pieces say their own length.
        return if one(&config, b"av1C")?.first() == Some(&0x81) { Ok(0) } else { Err(bad("the description of its samples")) };
    }
    let parts = boxes(entry.0, &[b"avcC", b"btrt", b"colr", b"pasp", b"clap", b"fiel", b"mdcv", b"clli"])?;
    let config = one(&parts, b"avcC")?;
    match config.get(4).map(|b| (b & 3) + 1) {
        Some(n) if config[0] == 1 && n != 3 => Ok(n.into()),
        _ => Err(bad("the description of its samples")),
    }
}

/// What the film shows of the track: from where in it (if the file says), after a pause of how many
/// ms, for how many.
fn edits(elst: &[u8], movie_scale: u32) -> io::Result<(Option<u64>, u64, Option<u64>)> {
    let ms = |n: u64| ((u128::from(n) * 1000 + u128::from(movie_scale) / 2) / u128::from(movie_scale)).min(u64::MAX.into()) as u64;
    let mut b = Bytes(elst);
    let (version, _) = b.full()?;
    let count = b.u32()?;
    let mut delay = 0;
    let mut shown = None;
    for i in 0..count {
        let long = b.long(version)?;
        let from = b.long(version)?;
        if b.u32()? != 0x1_0000 {
            return Err(bad("it is shown at another speed"));
        }
        let pause = from == if version == 1 { u64::MAX } else { u32::MAX.into() };
        match (pause, i, shown) {
            (true, 0, None) if count == 2 => delay = ms(long),
            (false, _, None) if from <= i32::MAX as u64 => shown = Some((from, long)),
            _ => return Err(bad("it is put together from pieces")),
        }
    }
    b.end()?;
    // 0: all there is, however long that gets.
    Ok(shown.map_or((None, delay, None), |(from, long)| (Some(from), delay, Some(ms(long)).filter(|l| *l > 0))))
}

/// The samples of an ordinary file, by the tables in its index.
fn listed_samples(stbl: &Boxes) -> io::Result<Vec<Sample>> {
    let wrong = || bad("its tables of samples don't agree");
    // The rows of a table, which must be there in full.
    let rows = |body: &'_ [u8], width: usize| -> io::Result<Vec<u32>> {
        let mut b = Bytes(body);
        b.full()?;
        let count = b.u32()? as usize;
        if count > 2 * MAX_SAMPLES || b.0.len() != count * width * 4 {
            return Err(wrong());
        }
        Ok(b.0.chunks_exact(4).map(|n| u32::from_be_bytes(n.try_into().unwrap())).collect())
    };
    let mut b = Bytes(one(stbl, b"stsz")?);
    b.full()?;
    let (same_size, count) = (b.u32()?, b.u32()? as usize);
    if count > MAX_SAMPLES || b.0.len() != if same_size == 0 { count * 4 } else { 0 } {
        return Err(wrong());
    }
    let mut samples = vec![Sample { offset: 0, size: same_size, duration: 0, shift: 0, key: true }; count];
    for (s, n) in samples.iter_mut().zip(b.0.chunks_exact(4)) {
        s.size = u32::from_be_bytes(n.try_into().unwrap());
    }
    if samples.iter().any(|s| s.size == 0) {
        return Err(wrong());
    }

    // (how many in a row, value), for all samples exactly.
    let mut spread = |table: &[u8], set: fn(&mut Sample, u32)| -> io::Result<()> {
        let mut rest = &mut samples[..];
        for row in rows(table, 2)?.chunks_exact(2) {
            let (here, after) = rest.split_at_mut_checked(row[0] as usize).ok_or_else(wrong)?;
            here.iter_mut().for_each(|s| set(s, row[1]));
            rest = after;
        }
        if rest.is_empty() { Ok(()) } else { Err(wrong()) }
    };
    spread(one(stbl, b"stts")?, |s, v| s.duration = v)?;
    if let Some(ctts) = maybe(stbl, b"ctts")? {
        spread(ctts, |s, v| s.shift = v as i32)?;
    }
    if let Some(stss) = maybe(stbl, b"stss")? {
        samples.iter_mut().for_each(|s| s.key = false);
        for n in rows(stss, 1)? {
            samples.get_mut((n as usize).wrapping_sub(1)).ok_or_else(wrong)?.key = true;
        }
    }

    let places: Vec<u64> = match (maybe(stbl, b"stco")?, maybe(stbl, b"co64")?) {
        (Some(short), None) => rows(short, 1)?.into_iter().map(u64::from).collect(),
        (None, Some(long)) => rows(long, 2)?.chunks_exact(2).map(|n| u64::from(n[0]) << 32 | u64::from(n[1])).collect(),
        _ => return Err(wrong()),
    };
    let to_chunk = rows(one(stbl, b"stsc")?, 3)?;
    let to_chunk: Vec<&[u32]> = to_chunk.chunks_exact(3).collect();
    let good = to_chunk.first().is_none_or(|r| r[0] == 1) && to_chunk.is_sorted_by(|a, b| a[0] < b[0]) && to_chunk.iter().all(|r| r[2] == 1);
    let mut rest = &mut samples[..];
    let mut row = 0;
    for (i, place) in places.into_iter().enumerate() {
        while to_chunk.get(row + 1).is_some_and(|r| r[0] as usize <= i + 1) {
            row += 1;
        }
        let n = to_chunk.get(row).ok_or_else(wrong)?[1] as usize;
        let (here, after) = rest.split_at_mut_checked(n).ok_or_else(wrong)?;
        let mut at = place;
        for s in here {
            s.offset = at;
            at = at.checked_add(s.size.into()).ok_or_else(wrong)?;
        }
        rest = after;
    }
    if good && rest.is_empty() { Ok(samples) } else { Err(wrong()) }
}

impl Track {
    fn length(&self) -> u64 {
        self.samples.iter().map(|s| u64::from(s.duration)).sum()
    }

    /// From its first picture where the file doesn't say, as ffmpeg does it: with B-frames that one
    /// comes some frames after the track's zero, and would be that much behind the sound.
    fn starts(&self) -> u64 {
        let first = self.samples.first().map_or(0, |s| s.shift.max(0) as u64);
        self.media_start.unwrap_or(first).min(i32::MAX as u64)
    }

    /// How long the film shows it, in ms.
    fn shown(&self) -> u64 {
        // To the end of the picture shown last, which needn't be the last in the file.
        let mut clock = 0u64;
        let ends = self.samples.iter().map(|s| {
            clock += u64::from(s.duration);
            clock.saturating_add_signed(s.shift.into())
        });
        let all = ends.max().unwrap_or(0).saturating_sub(self.starts());
        let ms = (u128::from(all) * 1000).div_ceil(self.scale.into()).min(u32::MAX.into()) as u64;
        self.shown_ms.unwrap_or(ms).min(ms)
    }

    /// Everything about the track but its samples' content.
    fn read(path: &Path, kind: Kind) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut r = BufReader::with_capacity(16 * 1024, file);
        let mut track: Option<(Track, Option<Defaults>)> = None;
        // The parts that hold samples, in order, and how long the file says it is.
        let mut data: Vec<(u64, u64)> = Vec::new();
        let mut said: Vec<u128> = Vec::new();
        let mut at = 0u64;
        while at < len {
            let p = part_at(&mut r, at, len)?;
            match (&p.kind, &mut track) {
                (b"ftyp" | b"styp" | b"free" | b"skip" | b"mfra" | b"prft" | b"emsg", _) => {}
                (b"mdat", _) => data.push((p.start, p.end)),
                (b"moov", None) => track = Some(Self::from_index(&content(&mut r, &p, MAX_INDEX)?, kind)?),
                (b"sidx", _) => said.push(sidx_ms(&content(&mut r, &p, MAX_INDEX)?)?),
                (b"moof", Some((t, Some(d)))) => t.add_fragment(&content(&mut r, &p, MAX_INDEX)?, p.at, len, *d)?,
                (b"moov" | b"moof", _) => return Err(bad("its parts are out of order")),
                (other, _) => return Err(bad(&format!("it has a part of a kind not known here ({})", name(other)))),
            }
            at = p.end;
        }
        let (mut track, _) = track.ok_or_else(|| bad("no index"))?;
        track.is_whole(&data, if said.len() == 1 { Some(said[0]) } else { None })?;
        track.from_first()?;
        Ok(track)
    }

    /// All samples lie in the parts for them, and there are as many as the file says.
    fn is_whole(&self, data: &[(u64, u64)], said_ms: Option<u128>) -> io::Result<()> {
        if self.samples.is_empty() {
            return Err(bad("it is empty"));
        }
        let inside = |s: &Sample| {
            let i = data.partition_point(|(start, _)| *start <= s.offset);
            i > 0 && s.offset.checked_add(s.size.into()).is_some_and(|end| end <= data[i - 1].1)
        };
        if !self.samples.iter().all(inside) {
            return Err(bad("a sample lies outside the file's data"));
        }
        // Forward only, so no bytes are taken twice and the result is no bigger than the source.
        if self.samples.windows(2).any(|w| w[1].offset < w[0].offset + u64::from(w[0].size)) {
            return Err(bad("its samples overlap"));
        }
        let ms = u128::from(self.length()) * 1000 / u128::from(self.scale);
        if said_ms.is_some_and(|said| said.abs_diff(ms) > 1000) {
            return Err(bad("it is not as long as it says"));
        }
        Ok(())
    }

    fn from_index(moov: &[u8], kind: Kind) -> io::Result<(Self, Option<Defaults>)> {
        let moov = boxes(moov, &[b"mvhd", b"trak", b"mvex", b"udta", b"meta", b"iods", b"free"])?;
        let mut mvhd = Bytes(one(&moov, b"mvhd")?);
        let (version, _) = mvhd.full()?;
        mvhd.take(if version == 1 { 16 } else { 8 })?;
        let movie_scale = mvhd.u32()?;

        let trak = boxes(one(&moov, b"trak")?, &[b"tkhd", b"edts", b"mdia", b"udta", b"meta", b"free"])?;
        let tkhd = one(&trak, b"tkhd")?;
        let mut b = Bytes(tkhd);
        let (version, _) = b.full()?;
        b.take(if version == 1 { 16 } else { 8 })?;
        let id = b.u32()?;
        b.take(4)?;
        b.long(version)?;
        let place: [u8; 60] = b.0.try_into().map_err(|_| bad("tkhd"))?;

        let mdia = boxes(one(&trak, b"mdia")?, &[b"mdhd", b"hdlr", b"minf", b"elng"])?;
        let handler = one(&mdia, b"hdlr")?;
        if handler.get(8..12) != Some(kind.handler()) {
            return Err(bad("not the kind of track that was asked for"));
        }
        let mut mdhd = Bytes(one(&mdia, b"mdhd")?);
        let (version, _) = mdhd.full()?;
        mdhd.take(if version == 1 { 16 } else { 8 })?;
        let scale = mdhd.u32()?;
        mdhd.long(version)?;
        let language = mdhd.u16()?;
        if scale == 0 || movie_scale == 0 {
            return Err(bad("its clock stands still"));
        }

        let minf = boxes(one(&mdia, b"minf")?, &[kind.media_header(), b"dinf", b"stbl"])?;
        let stbl = boxes(one(&minf, b"stbl")?, &[b"stsd", b"stts", b"stsc", b"stsz", b"stco", b"co64", b"stss", b"ctts", b"sdtp", b"sgpd", b"sbgp"])?;
        let stsd = one(&stbl, b"stsd")?;
        let prefix = description(stsd, kind)?;
        let elst = match maybe(&trak, b"edts")? {
            Some(e) => maybe(&boxes(e, &[b"elst"])?, b"elst")?,
            None => None,
        };
        let (media_start, delay_ms, shown_ms) = elst.map_or(Ok((None, 0, None)), |e| edits(e, movie_scale))?;

        // In fragments, or all listed here; not some of both.
        let samples = listed_samples(&stbl)?;
        let defaults = match maybe(&moov, b"mvex")? {
            None => None,
            Some(_) if !samples.is_empty() => return Err(bad("only part of it is in fragments")),
            Some(mvex) => {
                let mvex = boxes(mvex, &[b"mehd", b"trex", b"trep"])?;
                let mut trex = Bytes(one(&mvex, b"trex")?);
                trex.full()?;
                if trex.u32()? != id || trex.u32()? != 1 {
                    return Err(bad("its fragments are of another track"));
                }
                Some(Defaults { duration: trex.u32()?, size: trex.u32()?, flags: trex.u32()? })
            }
        };
        let track = Track {
            kind,
            id,
            scale,
            language,
            place,
            handler: handler.to_vec(),
            media_header: one(&minf, kind.media_header())?.to_vec(),
            description: stsd.to_vec(),
            prefix,
            media_start,
            delay_ms,
            shown_ms,
            samples,
            clock: 0,
            first: 0,
        };
        Ok((track, defaults))
    }

    /// The new track's time starts at the first sample, which in the source may be later (a piece of
    /// a longer stream). An edit list counts in the source's time, as the fragments do (ISO 14496-12,
    /// 8.6.6 and 8.8.12), and is moved along; what it shows before the first sample is a pause.
    fn from_first(&mut self) -> io::Result<()> {
        let ms = |n: u64| u64::try_from(u128::from(n) * 1000 / u128::from(self.scale)).unwrap_or(u64::MAX);
        let pause = match self.media_start {
            Some(from) if from >= self.first => {
                self.media_start = Some(from - self.first);
                0
            }
            Some(from) => {
                self.media_start = Some(0);
                ms(self.first - from)
            }
            None => ms(self.first),
        };
        self.delay_ms = self.delay_ms.saturating_add(pause);
        self.shown_ms = self.shown_ms.map(|shown| shown.saturating_sub(pause));
        if self.shown() == 0 { Err(bad("none of it is shown")) } else { Ok(()) }
    }

    /// `at`: where the fragment starts in the file.
    fn add_fragment(&mut self, moof: &[u8], at: u64, len: u64, mut d: Defaults) -> io::Result<()> {
        // Encryption would show here, as "senc", "saiz" or "saio".
        let moof = boxes(moof, &[b"mfhd", b"traf"])?;
        let traf = boxes(one(&moof, b"traf")?, &[b"tfhd", b"tfdt", b"trun", b"sdtp", b"sgpd", b"sbgp"])?;
        let mut b = Bytes(one(&traf, b"tfhd")?);
        let (_, flags) = b.full()?;
        if flags & !(0x3b | 0x2_0000) != 0 || b.u32()? != self.id {
            return Err(bad("a fragment of a kind not known here"));
        }
        let base = if flags & 1 != 0 { b.u64()? } else { at };
        if flags & 2 != 0 && b.u32()? != 1 {
            return Err(bad("more than one description of its samples"));
        }
        for (bit, field) in [(8, &mut d.duration), (0x10, &mut d.size), (0x20, &mut d.flags)] {
            if flags & bit != 0 {
                *field = b.u32()?;
            }
        }
        b.end()?;

        let mut b = Bytes(one(&traf, b"tfdt")?);
        let (version, _) = b.full()?;
        let start = b.long(version)?;
        match self.samples.last_mut() {
            None => self.first = start,
            Some(_) if start < self.clock => return Err(bad("its fragments overlap in time")),
            // A gap: the sample before it lasts longer.
            Some(last) => {
                let gap = u32::try_from(start - self.clock).ok().and_then(|g| last.duration.checked_add(g));
                last.duration = gap.ok_or_else(|| bad("a gap in time"))?;
            }
        }
        self.clock = start;

        let mut next = base;
        for (_, body) in traf.iter().filter(|(k, _)| k == b"trun") {
            let mut b = Bytes(body);
            let (_, flags) = b.full()?;
            if flags & !0xf05 != 0 {
                return Err(bad("a fragment of a kind not known here"));
            }
            let count = b.u32()? as usize;
            if self.samples.len().saturating_add(count) > MAX_SAMPLES {
                return Err(bad("it is too long"));
            }
            if flags & 1 != 0 {
                let from_base = b.u32()? as i32;
                next = base.checked_add_signed(from_base.into()).ok_or_else(|| bad("a place in the file"))?;
            }
            let first_flags = if flags & 4 != 0 { Some(b.u32()?) } else { None };
            for i in 0..count {
                let mut or = |bit: u32, default: u32| if flags & bit != 0 { b.u32() } else { Ok(default) };
                let duration = or(0x100, d.duration)?;
                let size = or(0x200, d.size)?;
                let own = or(0x400, d.flags)?;
                let shift = or(0x800, 0)? as i32;
                let end = next.checked_add(size.into()).filter(|e| size > 0 && *e <= len).ok_or_else(|| bad("it is cut short"))?;
                let sample_flags = if i == 0 { first_flags.unwrap_or(own) } else { own };
                self.samples.push(Sample { offset: next, size, duration, shift, key: sample_flags & 0x1_0000 == 0 });
                self.clock = self.clock.checked_add(duration.into()).ok_or_else(|| bad("a time in it"))?;
                next = end;
            }
            b.end()?;
        }
        Ok(())
    }
}

/// How long the file is, in ms, by its own table of contents.
fn sidx_ms(sidx: &[u8]) -> io::Result<u128> {
    let mut b = Bytes(sidx);
    let (version, _) = b.full()?;
    b.u32()?;
    let scale = b.u32()?;
    b.long(version)?;
    b.long(version)?;
    b.u16()?;
    let mut all = 0u128;
    for _ in 0..b.u16()? {
        b.u32()?;
        all += u128::from(b.u32()?);
        b.u32()?;
    }
    b.end()?;
    (all * 1000).checked_div(scale.into()).ok_or_else(|| bad("its clock stands still"))
}

// --- Writing ---

fn boxed(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let len = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(len);
    out.extend((len as u32).to_be_bytes());
    out.extend(kind);
    parts.iter().for_each(|p| out.extend(*p));
    out
}

fn numbers(list: &[u32]) -> Vec<u8> {
    list.iter().flat_map(|n| n.to_be_bytes()).collect()
}

/// A table of (how many in a row, value).
fn runs(kind: &[u8; 4], version: u32, values: impl Iterator<Item = u32>) -> Vec<u8> {
    let mut list: Vec<(u32, u32)> = Vec::new();
    for v in values {
        match list.last_mut() {
            Some((n, last)) if *last == v => *n += 1,
            _ => list.push((1, v)),
        }
    }
    let flat: Vec<u32> = list.iter().flat_map(|&(n, v)| [n, v]).collect();
    boxed(kind, &[&numbers(&[version << 24, list.len() as u32]), &numbers(&flat)])
}

/// Some samples of one track that follow each other in the new file.
struct Chunk {
    track: usize,
    first: usize,
    count: usize,
    offset: u64,
}

/// Half a second of each in turn, so a player finds the sound near its picture.
fn interleave(tracks: &[Track]) -> Vec<Chunk> {
    let mut out: Vec<(f64, Chunk)> = Vec::new();
    for (track, t) in tracks.iter().enumerate() {
        let (mut clock, mut first, mut from) = (0u64, 0, 0u64);
        for (i, s) in t.samples.iter().enumerate() {
            clock += u64::from(s.duration);
            if (clock - from) * 2 >= t.scale.into() || i + 1 == t.samples.len() {
                out.push((from as f64 / f64::from(t.scale), Chunk { track, first, count: i + 1 - first, offset: 0 }));
                (first, from) = (i + 1, clock);
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, c)| c).collect()
}

fn track_box(number: usize, t: &Track, chunks: &[Chunk], delay_ms: u64) -> Vec<u8> {
    let shown = t.shown() as u32;
    let delay = delay_ms.min(u32::MAX.into()) as u32;

    let mut edits = Vec::new();
    if delay > 0 {
        edits.extend([delay, u32::MAX, 0x1_0000]);
    }
    edits.extend([shown, t.starts() as u32, 0x1_0000]);
    let elst = boxed(b"elst", &[&numbers(&[0, edits.len() as u32 / 3]), &numbers(&edits)]);

    let mine = || chunks.iter().filter(|c| c.track == number);
    let mut to_chunk: Vec<u32> = Vec::new();
    for (i, c) in mine().enumerate() {
        if to_chunk.len() < 3 || to_chunk[to_chunk.len() - 2] != c.count as u32 {
            to_chunk.extend([i as u32 + 1, c.count as u32, 1]);
        }
    }
    let sizes: Vec<u32> = t.samples.iter().map(|s| s.size).collect();
    let offsets: Vec<u8> = mine().flat_map(|c| c.offset.to_be_bytes()).collect();
    let keys: Vec<u32> = (1..).zip(&t.samples).filter(|(_, s)| s.key).map(|(i, _)| i).collect();
    let mut tables = vec![
        boxed(b"stsd", &[&t.description]),
        runs(b"stts", 0, t.samples.iter().map(|s| s.duration)),
        boxed(b"stsc", &[&numbers(&[0, to_chunk.len() as u32 / 3]), &numbers(&to_chunk)]),
        boxed(b"stsz", &[&numbers(&[0, 0, sizes.len() as u32]), &numbers(&sizes)]),
        boxed(b"co64", &[&numbers(&[0, offsets.len() as u32 / 8]), &offsets]),
    ];
    if t.samples.iter().any(|s| s.shift != 0) {
        let version = t.samples.iter().any(|s| s.shift < 0).into();
        tables.push(runs(b"ctts", version, t.samples.iter().map(|s| s.shift as u32)));
    }
    if keys.len() < t.samples.len() {
        tables.push(boxed(b"stss", &[&numbers(&[0, keys.len() as u32]), &numbers(&keys)]));
    }
    let stbl = boxed(b"stbl", &[&tables.concat()]);

    let here = boxed(b"url ", &[&numbers(&[1])]);
    let dinf = boxed(b"dinf", &[&boxed(b"dref", &[&numbers(&[0, 1]), &here])]);
    let mdhd = boxed(b"mdhd", &[&numbers(&[1 << 24, 0, 0, 0, 0, t.scale]), &t.length().to_be_bytes(), &t.language.to_be_bytes(), &[0, 0]]);
    let minf = boxed(b"minf", &[&boxed(t.kind.media_header(), &[&t.media_header]), &dinf, &stbl]);
    let mdia = boxed(b"mdia", &[&mdhd, &boxed(b"hdlr", &[&t.handler]), &minf]);
    // Flags: switched on, and part of the film.
    let tkhd = boxed(b"tkhd", &[&numbers(&[3, 0, 0, number as u32 + 1, 0, delay.saturating_add(shown)]), &t.place]);
    boxed(b"trak", &[&tkhd, &boxed(b"edts", &[&elst]), &mdia])
}

fn index(tracks: &[Track], chunks: &[Chunk]) -> Vec<u8> {
    // Both may start late (a piece of a longer stream): only the difference between them matters.
    let early = tracks.iter().map(|t| t.delay_ms).min().unwrap_or(0);
    let long = tracks.iter().map(|t| (t.delay_ms - early).saturating_add(t.shown())).max().unwrap_or(0).min(u32::MAX.into()) as u32;
    let mut mvhd = numbers(&[0, 0, 0, MOVIE_SCALE, long, 0x1_0000, 0x100_0000, 0, 0]);
    mvhd.extend(numbers(&[0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000]));
    mvhd.extend(numbers(&[0, 0, 0, 0, 0, 0, tracks.len() as u32 + 1]));
    let mut parts = vec![boxed(b"mvhd", &[&mvhd])];
    parts.extend(tracks.iter().enumerate().map(|(i, t)| track_box(i, t, chunks, t.delay_ms - early)));
    boxed(b"moov", &[&parts.concat()])
}

/// The start of the new file, up to its first sample, with every chunk's place in it; and where the
/// file ends.
fn plan(tracks: &[Track], chunks: &mut [Chunk]) -> (Vec<u8>, u64) {
    let av1 = tracks.iter().any(|t| t.description.get(12..16) == Some(b"av01"));
    let ftyp = boxed(b"ftyp", &[b"isom", &numbers(&[0x200]), if av1 { b"isomiso2av01mp41" } else { b"isomiso2avc1mp41" }]);
    // The index comes first, and is as long whatever the places in it are.
    let start = (ftyp.len() + index(tracks, chunks).len() + 16) as u64;
    let mut at = start;
    for c in chunks.iter_mut() {
        c.offset = at;
        at += tracks[c.track].samples[c.first..c.first + c.count].iter().map(|s| u64::from(s.size)).sum::<u64>();
    }
    let mdat = [&numbers(&[1])[..], b"mdat", &(at - start + 16).to_be_bytes()].concat();
    ([ftyp, index(tracks, chunks), mdat].concat(), at)
}

/// Write `video` (H.264 or AV1) and `audio` (AAC), each in an MP4 file of its own, into `out`, and check it.
/// `go_on` is asked all along; false stops it (`ErrorKind::Interrupted`). `ErrorKind::InvalidData`:
/// these files are not for this, and `out` is not a video.
pub fn join(video: &Path, audio: &Path, out: &Path, go_on: &mut dyn FnMut() -> bool) -> io::Result<()> {
    let tracks = [Track::read(video, Kind::Picture)?, Track::read(audio, Kind::Sound)?];
    let mut files = [File::open(video)?, File::open(audio)?];
    let mut chunks = interleave(&tracks);
    let (head, _) = plan(&tracks, &mut chunks);
    let mut w = BufWriter::with_capacity(1 << 20, File::create(out)?);
    w.write_all(&head)?;
    for c in &chunks {
        if !go_on() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut left = &tracks[c.track].samples[c.first..c.first + c.count];
        while let Some(first) = left.first() {
            // Samples that lie together are copied together.
            let mut end = first.offset;
            let n = left.iter().take_while(|s| s.offset == end && { end += u64::from(s.size); true }).count();
            let file = &mut files[c.track];
            file.seek(SeekFrom::Start(first.offset))?;
            if io::copy(&mut file.take(end - first.offset), &mut w)? != end - first.offset {
                return Err(bad("it is cut short"));
            }
            left = &left[n..];
        }
    }
    if !go_on() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    check(out, &tracks, go_on)
}

// --- Checking the result ---

/// Read the finished file from its own tables, as a player would: the samples must be those of the
/// sources, fill the file without a gap, and every H.264 picture must be made of whole pieces.
fn check(out: &Path, tracks: &[Track], go_on: &mut dyn FnMut() -> bool) -> io::Result<()> {
    let wrong = |what: &str| bad(&format!("the result is wrong ({what})"));
    let file = File::open(out)?;
    let len = file.metadata()?.len();
    let mut r = BufReader::with_capacity(1 << 20, file);
    let ftyp = part_at(&mut r, 0, len)?;
    let moov = part_at(&mut r, ftyp.end, len)?;
    let mdat = part_at(&mut r, moov.end, len)?;
    if (&ftyp.kind, &moov.kind, &mdat.kind, mdat.end) != (b"ftyp", b"moov", b"mdat", len) {
        return Err(wrong("parts"));
    }
    let moov = content(&mut r, &moov, 8 * MAX_INDEX)?;
    let traks: Vec<&[u8]> = boxes(&moov, &[b"mvhd", b"trak"])?.into_iter().filter(|(k, _)| k == b"trak").map(|(_, b)| b).collect();
    if traks.len() != tracks.len() {
        return Err(wrong("tracks"));
    }
    // (place, size, how many bytes tell the length of a piece)
    let mut found: Vec<(u64, u32, usize)> = Vec::new();
    for (trak, t) in traks.iter().zip(tracks) {
        let trak = boxes(trak, &[b"tkhd", b"edts", b"mdia"])?;
        let mdia = boxes(one(&trak, b"mdia")?, &[b"mdhd", b"hdlr", b"minf"])?;
        let minf = boxes(one(&mdia, b"minf")?, &[t.kind.media_header(), b"dinf", b"stbl"])?;
        let stbl = boxes(one(&minf, b"stbl")?, &[b"stsd", b"stts", b"stsc", b"stsz", b"co64", b"ctts", b"stss"])?;
        let written = listed_samples(&stbl)?;
        let alike = |(a, b): (&Sample, &Sample)| Sample { offset: 0, ..*a } == Sample { offset: 0, ..*b };
        if written.len() != t.samples.len() || !written.iter().zip(&t.samples).all(alike) {
            return Err(wrong("samples"));
        }
        found.extend(written.iter().map(|s| (s.offset, s.size, t.prefix)));
    }

    found.sort_unstable_by_key(|(place, ..)| *place);
    let mut at = mdat.start;
    r.seek(SeekFrom::Start(at))?;
    for (i, (place, size, prefix)) in found.into_iter().enumerate() {
        if place != at {
            return Err(wrong("places"));
        }
        if i % 256 == 0 && !go_on() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        at += u64::from(size);
        let mut left = i64::from(size);
        if prefix == 0 {
            io::copy(&mut (&mut r).take(size.into()), &mut io::sink())?;
        }
        while prefix > 0 && left > 0 {
            let mut n = [0u8; 4];
            r.read_exact(&mut n[4 - prefix..])?;
            let piece = u32::from_be_bytes(n);
            left -= prefix as i64 + i64::from(piece);
            if left < 0 || piece == 0 {
                return Err(wrong("pictures"));
            }
            io::copy(&mut (&mut r).take(piece.into()), &mut io::sink())?;
        }
    }
    if at == len && r.stream_position()? == len { Ok(()) } else { Err(wrong("length")) }
}

#[cfg(test)]
#[path = "mp4_tests.rs"]
mod tests;
