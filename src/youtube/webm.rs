//! Puts YouTube's VP9 video and its Opus sound together in one WebM file, as mp4.rs does with H.264
//! or AV1 and AAC: the blocks of both are copied in the order of their times, with a new index in
//! front. As strict as that one: the files come from outside, what isn't understood is refused (the
//! caller then tries ffmpeg), and the finished file is read back before it counts.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

const SEGMENT: u32 = 0x1853_8067;
const CLUSTER: u32 = 0x1F43_B675;
const TRACKS: u32 = 0x1654_AE6B;
const INFO: u32 = 0x1549_A966;
const CUES: u32 = 0x1C53_BB6B;
const EBML: u32 = 0x1A45_DFA3;

/// Descriptions; a film's are a few hundred bytes.
const MAX_HEAD: u64 = 1024 * 1024;
/// One picture.
const MAX_BLOCK: u64 = 32 * 1024 * 1024;
/// 12 hours of 60 frames a second.
const MAX_BLOCKS: usize = 2_600_000;
/// A block's time counts from its cluster's in 16 bits; the unit is a millisecond.
const MAX_CLUSTER: u64 = 30_000;
const SCALE: u64 = 1_000_000;
/// Opus begins a few milliseconds before its sound is heard, which some files count from there.
const MAX_EARLY: i64 = 100;

const PICTURE: &[u8] = b"V_VP9";
const SOUND: &[u8] = b"A_OPUS";

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("cannot be put together: {what}"))
}

// --- Reading ---

struct Element {
    id: u32,
    start: u64,
    end: u64,
}

struct Reader {
    r: BufReader<File>,
    at: u64,
}

impl Reader {
    fn open(file: &Path) -> io::Result<Self> {
        Ok(Self { r: BufReader::with_capacity(1 << 16, File::open(file)?), at: 0 })
    }

    fn go(&mut self, to: u64) -> io::Result<()> {
        self.r.seek_relative(to as i64 - self.at as i64)?;
        self.at = to;
        Ok(())
    }

    fn byte(&mut self) -> io::Result<u8> {
        let mut b = [0];
        self.r.read_exact(&mut b)?;
        self.at += 1;
        Ok(b[0])
    }

    /// EBML's numbers say their own length in their first bits, which are part of an id.
    fn number(&mut self, id: bool) -> io::Result<u64> {
        let first = self.byte()?;
        let len = first.leading_zeros() + 1;
        if len > if id { 4 } else { 8 } {
            return Err(bad("a number that is none"));
        }
        let mut n = u64::from(first) & if id { 0xff } else { (1 << (8 - len)) - 1 };
        for _ in 1..len {
            n = n << 8 | u64::from(self.byte()?);
        }
        if !id && n == (1 << (7 * len)) - 1 {
            return Err(bad("a part of unknown length"));
        }
        Ok(n)
    }

    /// The next part of one that ends at `end`.
    fn element(&mut self, end: u64) -> io::Result<Element> {
        let (id, size) = (self.number(true)? as u32, self.number(false)?);
        let start = self.at;
        let end = start.checked_add(size).filter(|e| *e <= end).ok_or_else(|| bad("a part is cut short"))?;
        Ok(Element { id, start, end })
    }

    fn content(&mut self, e: &Element, max: u64) -> io::Result<Vec<u8>> {
        if e.end - e.start > max {
            return Err(bad("a part is too big"));
        }
        self.go(e.start)?;
        let mut body = vec![0; (e.end - e.start) as usize];
        self.r.read_exact(&mut body)?;
        self.at = e.end;
        Ok(body)
    }

    fn uint(&mut self, e: &Element) -> io::Result<u64> {
        Ok(self.content(e, 8)?.iter().fold(0, |n, b| n << 8 | u64::from(*b)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Block {
    time: u64,
    /// The content of a SimpleBlock or a BlockGroup, and where in it the block's own head is.
    at: u64,
    size: u32,
    head: u32,
    group: bool,
    key: bool,
    track: u8,
}

struct Film {
    /// The tracks' descriptions, without their numbers.
    tracks: Vec<Vec<u8>>,
    blocks: Vec<Block>,
    /// In milliseconds.
    length: f64,
}

/// The film in `file`, which must have just these tracks, in this order.
fn read(file: &Path, codecs: &[&[u8]], go_on: &mut dyn FnMut() -> bool) -> io::Result<Film> {
    let mut r = Reader::open(file)?;
    let len = r.r.get_ref().metadata()?.len();
    let ebml = r.element(len)?;
    if ebml.id != EBML {
        return Err(bad("not a WebM file"));
    }
    r.go(ebml.end)?;
    let segment = r.element(len)?;
    if segment.id != SEGMENT {
        return Err(bad("not a WebM file"));
    }
    let mut film = Film { tracks: Vec::new(), blocks: Vec::new(), length: 0.0 };
    let mut numbers = Vec::new();
    while r.at < segment.end {
        let e = r.element(segment.end)?;
        match e.id {
            INFO => film.length = info(&mut r, &e)?.max(film.length),
            TRACKS if numbers.is_empty() => {
                while r.at < e.end {
                    let entry = r.element(e.end)?;
                    if entry.id == 0xAE {
                        if entry.end - entry.start > MAX_HEAD {
                            return Err(bad("a track says too much"));
                        }
                        let codec = codecs.get(numbers.len()).ok_or_else(|| bad("more tracks than one"))?;
                        let (number, description) = track(&mut r, &entry, codec)?;
                        numbers.push(number);
                        film.tracks.push(description);
                    }
                    r.go(entry.end)?;
                }
            }
            TRACKS => return Err(bad("described twice")),
            CLUSTER => {
                cluster(&mut r, &e, &numbers, &mut film.blocks)?;
                if !go_on() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
            }
            _ => {}
        }
        r.go(e.end)?;
    }
    if numbers.len() != codecs.len() || film.blocks.is_empty() {
        return Err(bad("a track is missing"));
    }
    Ok(film)
}

fn info(r: &mut Reader, all: &Element) -> io::Result<f64> {
    let mut length = 0.0;
    while r.at < all.end {
        let e = r.element(all.end)?;
        match e.id {
            0x2AD7B1 if r.uint(&e)? != SCALE => return Err(bad("its times are not in milliseconds")),
            0x4489 => {
                length = match r.content(&e, 8)?[..] {
                    [a, b, c, d] => f32::from_be_bytes([a, b, c, d]).into(),
                    [a, b, c, d, e, f, g, h] => f64::from_be_bytes([a, b, c, d, e, f, g, h]),
                    _ => return Err(bad("its length")),
                }
            }
            _ => {}
        }
        r.go(e.end)?;
    }
    Ok(if length.is_finite() && length > 0.0 { length } else { 0.0 })
}

/// Its number, and all else that is said about it.
fn track(r: &mut Reader, all: &Element, codec: &[u8]) -> io::Result<(u64, Vec<u8>)> {
    let (mut number, mut is, mut rest) = (0, Vec::new(), Vec::new());
    while r.at < all.end {
        let e = r.element(all.end)?;
        match e.id {
            0xD7 => number = r.uint(&e)?,
            // Its own id, and checksums, which would no longer be right.
            0x73C5 | 0xBF | 0xEC => {}
            0x6D80 => return Err(bad("it is protected")),
            _ => {
                let body = r.content(&e, MAX_HEAD)?;
                rest.extend(element(e.id, &body));
                if e.id == 0x86 {
                    is = body;
                }
            }
        }
        r.go(e.end)?;
    }
    if is != codec || !(1..127).contains(&number) {
        return Err(bad("neither VP9 nor Opus"));
    }
    Ok((number, rest))
}

fn cluster(r: &mut Reader, all: &Element, numbers: &[u64], blocks: &mut Vec<Block>) -> io::Result<()> {
    let mut start = None;
    while r.at < all.end {
        let e = r.element(all.end)?;
        match e.id {
            0xE7 => start = Some(r.uint(&e)?),
            0xA3 => {
                let (track, time, flags) = block(r, &e, start, numbers)?;
                blocks.push(Block { time, at: e.start, size: (e.end - e.start) as u32, head: 0, group: false, key: flags & 0x80 != 0, track });
            }
            0xA0 if e.end - e.start > MAX_BLOCK => return Err(bad("a block's size")),
            0xA0 => {
                let (mut found, mut key) = (None, true);
                while r.at < e.end {
                    let part = r.element(e.end)?;
                    match part.id {
                        0xA1 if found.is_none() => found = Some((block(r, &part, start, numbers)?, (part.start - e.start) as u32)),
                        0xA1 => return Err(bad("two blocks in one")),
                        0xFB => key = false,
                        // It would no longer be right: the block gets another head.
                        0xBF => return Err(bad("a checksum over a block")),
                        _ => {}
                    }
                    r.go(part.end)?;
                }
                let ((track, time, _), head) = found.ok_or_else(|| bad("a block without content"))?;
                blocks.push(Block { time, at: e.start, size: (e.end - e.start) as u32, head, group: true, key, track });
            }
            _ => {}
        }
        if blocks.len() > MAX_BLOCKS * numbers.len() {
            return Err(bad("it is too long"));
        }
        r.go(e.end)?;
    }
    Ok(())
}

/// The head of a block: (which track, when, its flags).
fn block(r: &mut Reader, e: &Element, start: Option<u64>, numbers: &[u64]) -> io::Result<(u8, u64, u8)> {
    if !(4..=MAX_BLOCK).contains(&(e.end - e.start)) {
        return Err(bad("a block's size"));
    }
    let mut head = [0; 4];
    r.r.read_exact(&mut head)?;
    r.at += 4;
    let track = numbers.iter().position(|n| head[0] == 0x80 | *n as u8).ok_or_else(|| bad("a block of another track"))?;
    let after = i64::from(i16::from_be_bytes([head[1], head[2]]));
    let time = start.filter(|t| *t < 1 << 40).map(|t| t as i64 + after).filter(|t| *t >= -MAX_EARLY).ok_or_else(|| bad("a block's time"))?;
    Ok((track as u8, time.max(0) as u64, head[3]))
}

// --- Writing ---

fn head(id: u32, size: u64) -> Vec<u8> {
    let id = id.to_be_bytes().into_iter().skip_while(|b| *b == 0);
    id.chain((size | 1 << 56).to_be_bytes()).collect()
}

fn element(id: u32, body: &[u8]) -> Vec<u8> {
    [&head(id, body.len() as u64), body].concat()
}

fn number(id: u32, n: u64) -> Vec<u8> {
    element(id, &n.to_be_bytes())
}

/// A cluster: its blocks, `size` with their heads.
struct Group {
    time: u64,
    first: usize,
    count: usize,
    size: u64,
    key: bool,
}

/// A cluster's own time, and what comes before a block's content.
const CLUSTER_TIME: u64 = 1 + 8 + 8;
const CLUSTER_HEAD: u64 = 4 + 8;
const BLOCK_HEAD: u64 = 1 + 8;

fn groups(blocks: &[Block]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let key = b.key && b.track == 0;
        if key || out.last().is_none_or(|g| b.time - g.time > MAX_CLUSTER) {
            out.push(Group { time: b.time, first: i, count: 0, size: CLUSTER_TIME, key });
        }
        let g = out.last_mut().unwrap();
        g.count += 1;
        g.size += BLOCK_HEAD + u64::from(b.size);
    }
    out
}

/// All before the first cluster. The places in it have a fixed length: written once without them, it
/// says how long it is.
fn front(tracks: &[Vec<u8>], length: f64, groups: &[Group]) -> Vec<u8> {
    let said = |id, n| number(id, n);
    let ebml = [said(0x4286, 1), said(0x42F7, 1), said(0x42F2, 4), said(0x42F3, 8), element(0x4282, b"webm"), said(0x4287, 4), said(0x4285, 2)].concat();
    let ebml = element(EBML, &ebml);
    let us = b"OpenWorship";
    let info = [said(0x2AD7B1, SCALE), element(0x4D80, us), element(0x5741, us), element(0x4489, &length.to_be_bytes())].concat();
    let info = element(INFO, &info);
    let tracks: Vec<u8> = tracks.iter().zip(1..).flat_map(|(t, n)| element(0xAE, &[&said(0xD7, n), &said(0x73C5, n), &t[..]].concat())).collect();
    let tracks = element(TRACKS, &tracks);
    let cues = |mut at: u64| {
        let mut points = Vec::new();
        for g in groups {
            if g.key {
                points.extend(element(0xBB, &[said(0xB3, g.time), element(0xB7, &[said(0xF7, 1), said(0xF1, at)].concat())].concat()));
            }
            at += CLUSTER_HEAD + g.size;
        }
        element(CUES, &points)
    };
    let contents = |places: [u64; 3]| {
        let seek = |(id, at): (u32, u64)| element(0x4DBB, &[element(0x53AB, &id.to_be_bytes()), said(0x53AC, at)].concat());
        element(0x114D_9B74, &[INFO, TRACKS, CUES].into_iter().zip(places).flat_map(seek).collect::<Vec<_>>())
    };
    // Counted from the start of the segment's content.
    let info_at = contents([0; 3]).len() as u64;
    let tracks_at = info_at + info.len() as u64;
    let cues_at = tracks_at + tracks.len() as u64;
    let clusters_at = cues_at + cues(0).len() as u64;
    let all = clusters_at + groups.iter().map(|g| CLUSTER_HEAD + g.size).sum::<u64>();
    [ebml, head(SEGMENT, all), contents([info_at, tracks_at, cues_at]), info, tracks, cues(clusters_at)].concat()
}

/// Write `video` (VP9) and `audio` (Opus), each in a WebM file of its own, into `out`, and check it.
/// `go_on` and the errors: as in mp4.rs.
pub fn join(video: &Path, audio: &Path, out: &Path, go_on: &mut dyn FnMut() -> bool) -> io::Result<()> {
    let mut films = [read(video, &[PICTURE], go_on)?, read(audio, &[SOUND], go_on)?];
    films[1].blocks.iter_mut().for_each(|b| b.track = 1);
    if films.iter().any(|f| !f.blocks.is_sorted_by_key(|b| b.time)) {
        return Err(bad("its times go back"));
    }
    let mut blocks: Vec<Block> = films.iter_mut().flat_map(|f| std::mem::take(&mut f.blocks)).collect();
    // A piece of a longer stream starts later: only the difference between the two matters.
    let first = blocks.iter().map(|b| b.time).min().unwrap_or(0);
    blocks.iter_mut().for_each(|b| b.time -= first);
    // The picture first where both are at the same time: a player can then start at a cluster.
    blocks.sort_by_key(|b| b.time);
    let groups = groups(&blocks);
    let [picture, sound] = films;
    let last = blocks.last().map_or(0, |b| b.time) as f64;
    let length = if first == 0 { picture.length.max(sound.length).max(last) } else { last };
    let tracks = [picture.tracks, sound.tracks].concat();

    let mut files = [Reader::open(video)?, Reader::open(audio)?];
    let mut w = BufWriter::with_capacity(1 << 20, File::create(out)?);
    w.write_all(&front(&tracks, length, &groups))?;
    for g in &groups {
        if !go_on() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        w.write_all(&head(CLUSTER, g.size))?;
        w.write_all(&number(0xE7, g.time))?;
        for b in &blocks[g.first..g.first + g.count] {
            let content = Element { id: 0, start: b.at, end: b.at + u64::from(b.size) };
            let mut body = files[usize::from(b.track)].content(&content, MAX_BLOCK)?;
            let time = ((b.time - g.time) as i16).to_be_bytes();
            body[b.head as usize..][..3].copy_from_slice(&[0x81 + b.track, time[0], time[1]]);
            w.write_all(&head(if b.group { 0xA0 } else { 0xA3 }, b.size.into()))?;
            w.write_all(&body)?;
        }
    }
    w.into_inner().map_err(|e| e.into_error())?.sync_all()?;

    let written = read(out, &[PICTURE, SOUND], go_on)?;
    let alike = |(a, b): (&Block, &Block)| Block { at: 0, ..*a } == Block { at: 0, ..*b };
    if written.blocks.len() != blocks.len() || !written.blocks.iter().zip(&blocks).all(alike) || written.tracks != tracks {
        return Err(bad("the result is wrong"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const VP9: &[u8] = include_bytes!("../../scripts/ytdlp_mock/248.webm");
    const OPUS: &[u8] = include_bytes!("../../scripts/ytdlp_mock/251.webm");

    /// OW_JOIN_VIDEO / OW_JOIN_AUDIO / OW_JOIN_OUT join any two files.
    #[test]
    #[ignore]
    fn join_these() {
        let file = |name: &str| std::path::PathBuf::from(std::env::var(name).unwrap());
        join(&file("OW_JOIN_VIDEO"), &file("OW_JOIN_AUDIO"), &file("OW_JOIN_OUT"), &mut || true).unwrap();
    }

    fn joined(picture: &[u8], sound: &[u8]) -> io::Result<Vec<u8>> {
        let dir = tempfile::tempdir().unwrap();
        let [p, s, o] = ["p", "s", "o"].map(|f| dir.path().join(f));
        std::fs::write(&p, picture).unwrap();
        std::fs::write(&s, sound).unwrap();
        join(&p, &s, &o, &mut || true)?;
        std::fs::read(&o)
    }

    fn film(bytes: &[u8], codecs: &[&[u8]]) -> Film {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), bytes).unwrap();
        read(file.path(), codecs, &mut || true).unwrap()
    }

    #[test]
    fn every_picture_and_sound_is_there_at_its_time() {
        let out = joined(VP9, OPUS).unwrap();
        let (all, sources) = (film(&out, &[PICTURE, SOUND]), [(VP9, film(VP9, &[PICTURE])), (OPUS, film(OPUS, &[SOUND]))]);
        assert!(all.blocks.is_sorted_by_key(|b| b.time));
        for (track, (bytes, was)) in sources.iter().enumerate() {
            let now: Vec<&Block> = all.blocks.iter().filter(|b| usize::from(b.track) == track).collect();
            assert_eq!(now.len(), was.blocks.len());
            for (a, b) in now.iter().zip(&was.blocks) {
                assert_eq!((a.time, a.key, a.size, a.group), (b.time, b.key, b.size, b.group));
                let content = |bytes: &[u8], b: &Block| bytes[(b.at + u64::from(b.head)) as usize + 4..(b.at + u64::from(b.size)) as usize].to_vec();
                assert!(content(&out, a) == content(bytes, b));
            }
        }
        assert_eq!(sources[0].1.blocks.len(), 150);
        assert!((6000.0..6200.0).contains(&all.length), "{}", all.length);
    }

    #[test]
    fn the_index_leads_to_clusters_that_start_with_a_whole_picture() {
        let out = joined(VP9, OPUS).unwrap();
        let blocks = film(&out, &[PICTURE, SOUND]).blocks;
        let segment = out.windows(4).position(|w| w == SEGMENT.to_be_bytes()).unwrap() + 12;
        let points: Vec<usize> = out.windows(9).enumerate().filter(|(_, w)| w[..2] == [0xF1, 0x01] && w[2..8] == [0; 6] && w[8] == 8).map(|(i, _)| i + 9).collect();
        assert_eq!(points.len(), blocks.iter().filter(|b| b.key && b.track == 0).count());
        for p in points {
            let place = segment + u64::from_be_bytes(out[p..p + 8].try_into().unwrap()) as usize;
            assert_eq!(out[place..place + 4], CLUSTER.to_be_bytes());
            let first = blocks.iter().find(|b| b.at as usize > place).unwrap();
            assert!(first.key && first.track == 0);
        }
    }

    /// `bytes` with every cluster's time changed, or without its length.
    fn changed(bytes: &[u8], later: u64) -> Vec<u8> {
        let mut out = Vec::new();
        let mut write = |id, body: &[u8]| out.extend(element(id, body));
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), bytes).unwrap();
        let mut r = Reader::open(file.path()).unwrap();
        let mut parts = |all: &Element| {
            let mut found = Vec::new();
            r.go(all.start).unwrap();
            while r.at < all.end {
                let e = r.element(all.end).unwrap();
                let body = r.content(&e, u64::MAX).unwrap();
                found.push((e, body));
            }
            found
        };
        let top = parts(&Element { id: 0, start: 0, end: bytes.len() as u64 });
        write(EBML, &top[0].1);
        let mut segment = Vec::new();
        for (e, body) in parts(&top[1].0) {
            let inner = |parts: &mut dyn FnMut(&Element) -> Vec<(Element, Vec<u8>)>| -> Vec<u8> {
                let one = |(p, b): (Element, Vec<u8>)| match p.id {
                    0xE7 => number(0xE7, b.iter().fold(0, |n, b| n << 8 | u64::from(*b)) + later),
                    0x4489 => Vec::new(),
                    id => element(id, &b),
                };
                parts(&e).into_iter().flat_map(one).collect()
            };
            segment.extend(match e.id {
                CLUSTER | INFO => element(e.id, &inner(&mut parts)),
                id => element(id, &body),
            });
        }
        write(SEGMENT, &segment);
        out
    }

    #[test]
    fn a_piece_of_a_longer_stream_starts_at_the_beginning() {
        let plain = film(&joined(VP9, OPUS).unwrap(), &[PICTURE, SOUND]);
        let out = film(&joined(&changed(VP9, 3_600_000), &changed(OPUS, 3_600_000)).unwrap(), &[PICTURE, SOUND]);
        assert!(out.blocks.iter().zip(&plain.blocks).all(|(a, b)| a.time == b.time && a.track == b.track));
        // The length isn't said in these: that of what there is.
        assert_eq!(out.length, plain.blocks.last().unwrap().time as f64);
        // One that is later than the other stays so.
        let out = film(&joined(&changed(VP9, 1000), &changed(OPUS, 1500)).unwrap(), &[PICTURE, SOUND]);
        let begins = |track| out.blocks.iter().find(|b| b.track == track).unwrap().time;
        assert_eq!((begins(0), begins(1)), (0, 500));
    }

    #[test]
    fn a_sound_that_begins_a_little_before_the_start_is_taken() {
        let first = film(OPUS, &[SOUND]).blocks[0];
        let early = |ms: i16| {
            let mut s = OPUS.to_vec();
            s[(first.at + u64::from(first.head)) as usize + 1..][..2].copy_from_slice(&ms.to_be_bytes());
            joined(VP9, &s)
        };
        let out = film(&early(-7).unwrap(), &[PICTURE, SOUND]);
        assert_eq!(out.blocks.iter().find(|b| b.track == 1).unwrap().time, 0);
        assert!(early(-3000).is_err());
    }

    #[test]
    fn a_long_sound_gets_clusters_of_its_own() {
        let block = |time| Block { time, at: 0, size: 10, head: 0, group: false, key: true, track: 1 };
        let blocks: Vec<Block> = (0..100).map(|i| block(i * 1000)).collect();
        let groups = groups(&blocks);
        assert_eq!(groups.iter().map(|g| g.count).sum::<usize>(), 100);
        assert!(groups.iter().all(|g| blocks[g.first + g.count - 1].time - g.time <= MAX_CLUSTER && !g.key));
    }

    #[test]
    fn what_is_not_understood_is_refused() {
        let kind = |p: &[u8], s: &[u8]| joined(p, s).unwrap_err().kind();
        assert_eq!(kind(OPUS, VP9), io::ErrorKind::InvalidData);
        assert_eq!(kind(include_bytes!("../../scripts/ytdlp_mock/137.mp4"), OPUS), io::ErrorKind::InvalidData);
        assert!(joined(&VP9[..VP9.len() - 100], OPUS).is_err() && joined(b"", OPUS).is_err());
        let dir = tempfile::tempdir().unwrap();
        let [p, s] = [("p", VP9), ("s", OPUS)].map(|(n, b)| (dir.path().join(n), b)).map(|(f, b)| std::fs::write(&f, b).map(|()| f).unwrap());
        assert_eq!(join(&p, &s, &dir.path().join("o"), &mut || false).unwrap_err().kind(), io::ErrorKind::Interrupted);
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn damaged_files_never_panic(at in 0..VP9.len(), sound_at in 0..OPUS.len(), b in any::<u8>(), cut in 0..VP9.len()) {
            let (mut p, mut s) = (VP9.to_vec(), OPUS.to_vec());
            // Mostly in the descriptions, which are in front.
            p[at % 600] = b;
            s[sound_at % 400] = b.rotate_left(3);
            let _ = joined(&p, OPUS);
            let _ = joined(VP9, &s);
            let _ = joined(&VP9[..cut], OPUS);
        }
    }
}
