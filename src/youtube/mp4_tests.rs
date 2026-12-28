//! Two kinds of files: the committed ones (scripts/ytdlp_mock/) hold a test picture with B-frames and a tone,
//! made with ffmpeg as fragmented MP4 like YouTube's; the others are made here, byte by byte.
//!
//! OW_JOIN_VIDEO / OW_JOIN_AUDIO / OW_JOIN_OUT join any other two files, to compare the result with
//! ffmpeg's: cargo test youtube::mp4::tests::join_these -- --ignored

use super::*;
use proptest::prelude::*;
use std::io::ErrorKind;
use std::path::PathBuf;

#[test]
#[ignore]
fn join_these() {
    let file = |name: &str| PathBuf::from(std::env::var(name).unwrap());
    join(&file("OW_JOIN_VIDEO"), &file("OW_JOIN_AUDIO"), &file("OW_JOIN_OUT"), &mut || true).unwrap();
}

const PICTURE: &[u8] = include_bytes!("../../scripts/ytdlp_mock/137.mp4");
const SOUND: &[u8] = include_bytes!("../../scripts/ytdlp_mock/140.m4a");

// --- Files made here ---

#[derive(Clone)]
struct Made {
    kind: Kind,
    scale: u32,
    movie_scale: u32,
    /// (pause, start, how long)
    edit: Option<(u32, u32, u32)>,
    /// (duration, shift, key)
    samples: Vec<(u32, i32, bool)>,
    /// When its first fragment starts.
    first: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Style {
    /// All in one index, after the samples.
    Plain,
    /// Every sample says everything about itself.
    Full,
    /// As little as possible: durations in trex, sizes in tfhd (sound), flags in tfhd and for the
    /// first sample; and a table of contents (sidx) in front.
    Short,
    /// Places counted from the start of the file, two runs in a fragment, the second right after
    /// the first without saying where.
    Based,
}

impl Made {
    /// 8 s: 25 fps with B-frames.
    fn picture() -> Self {
        let shifts = [2, 5, 2, 0, 1];
        let samples = (0..200).map(|i| (512, if i % 50 == 0 { 1024 } else { shifts[i % 5] * 512 }, i % 50 == 0)).collect();
        Self { kind: Kind::Picture, scale: 12800, movie_scale: 1000, edit: None, samples, first: 0 }
    }
    /// The same 8 s, at 44.1 kHz.
    fn sound() -> Self {
        Self { kind: Kind::Sound, scale: 44100, movie_scale: 1000, edit: None, samples: vec![(1024, 0, true); 345], first: 0 }
    }

    fn data(&self, i: usize) -> Vec<u8> {
        if self.kind == Kind::Sound {
            return vec![i as u8; 90];
        }
        // Two NAL units.
        let (a, b) = (3 + i % 7, 20 + i % 11);
        [&(a as u32).to_be_bytes()[..], &vec![9; a], &(b as u32).to_be_bytes(), &vec![i as u8; b]].concat()
    }

    fn description(&self) -> Vec<u8> {
        let mut head = vec![0u8; if self.kind == Kind::Picture { 78 } else { 28 }];
        head[7] = 1;
        let entry = match self.kind {
            Kind::Picture => boxed(b"avc1", &[&head, &boxed(b"avcC", &[&[1, 0x64, 0, 31, 0xff, 0xe0, 0]])]),
            Kind::Sound => boxed(b"mp4a", &[&head, &boxed(b"esds", &[&[0; 20]])]),
        };
        boxed(b"stsd", &[&numbers(&[0, 1]), &entry])
    }

    fn moov(&self, tables: &[Vec<u8>], more: &[u8]) -> Vec<u8> {
        let mut place = [0u8; 60];
        place[51] = 1; // a width of 256
        let stbl = boxed(b"stbl", &[&self.description(), &tables.concat()]);
        let header: &[u8] = if self.kind == Kind::Picture { &[0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0] } else { &[0; 8] };
        let minf = boxed(b"minf", &[&boxed(self.kind.media_header(), &[header]), &boxed(b"dinf", &[]), &stbl]);
        let hdlr = boxed(b"hdlr", &[&[0; 8], self.kind.handler(), &[0; 13]]);
        let mdhd = boxed(b"mdhd", &[&numbers(&[0, 0, 0, self.scale, 0]), &[0x55, 0xc4, 0, 0]]);
        let edts = self.edit.map_or(vec![], |(pause, start, long)| {
            let mut list = if pause > 0 { vec![pause, u32::MAX, 0x1_0000] } else { vec![] };
            list.extend([long, start, 0x1_0000]);
            boxed(b"edts", &[&boxed(b"elst", &[&numbers(&[0, list.len() as u32 / 3]), &numbers(&list)])])
        });
        let tkhd = boxed(b"tkhd", &[&numbers(&[3, 0, 0, 1, 0, 0]), &place]);
        let trak = boxed(b"trak", &[&tkhd, &edts, &boxed(b"mdia", &[&mdhd, &hdlr, &minf])]);
        boxed(b"moov", &[&boxed(b"mvhd", &[&numbers(&[0, 0, 0, self.movie_scale, 0]), &[0; 80]]), &trak, more])
    }

    fn file(&self, style: Style) -> Vec<u8> {
        let ftyp = boxed(b"ftyp", &[b"dash", &[0; 4], b"iso6mp41"]);
        let all: Vec<Vec<u8>> = (0..self.samples.len()).map(|i| self.data(i)).collect();
        if style == Style::Plain {
            let mut at = ftyp.len() as u32 + 8;
            // Chunks of 7, the last one shorter.
            let mut places = Vec::new();
            for chunk in all.chunks(7) {
                places.push(at);
                at += chunk.concat().len() as u32;
            }
            let (whole, rest) = (all.len() as u32 / 7, all.len() as u32 % 7);
            let to_chunk = if rest > 0 { vec![1, 7, 1, whole + 1, rest, 1] } else { vec![1, 7, 1] };
            let keys: Vec<u32> = (1..).zip(&self.samples).filter(|(_, s)| s.2).map(|(i, _)| i).collect();
            let sizes: Vec<u32> = all.iter().map(|s| s.len() as u32).collect();
            let table = |kind, list: &[u32], width: u32| boxed(kind, &[&numbers(&[0, list.len() as u32 / width]), &numbers(list)]);
            let moov = self.moov(
                &[
                    runs(b"stts", 0, self.samples.iter().map(|s| s.0)),
                    runs(b"ctts", 1, self.samples.iter().map(|s| s.1 as u32)),
                    table(b"stss", &keys, 1),
                    table(b"stsc", &to_chunk, 3),
                    boxed(b"stsz", &[&numbers(&[0, 0, sizes.len() as u32]), &numbers(&sizes)]),
                    table(b"stco", &places, 1),
                ],
                &[],
            );
            return [ftyp, boxed(b"mdat", &[&all.concat()]), moov].concat();
        }

        let none: Vec<Vec<u8>> = [b"stts", b"stsc", b"stco"].iter().map(|k| boxed(k, &[&numbers(&[0, 0])])).collect();
        let none = [none, vec![boxed(b"stsz", &[&numbers(&[0, 0, 0])])]].concat();
        let usual = self.samples[1].0;
        let trex = boxed(b"trex", &[&numbers(&[0, 1, 1, usual, 0, 0])]);
        let mut out = [ftyp, self.moov(&none, &boxed(b"mvex", &[&trex]))].concat();
        let length: u32 = self.samples.iter().map(|s| s.0).sum();
        if style == Style::Short {
            out.extend(boxed(b"sidx", &[&numbers(&[0, 1, self.scale, 0, 0]), &[0, 0, 0, 1], &numbers(&[0, length, 0])]));
        }
        let mut clock = self.first;
        for (first, part) in self.samples.chunks(50).enumerate().map(|(i, c)| (i * 50, c)) {
            let here = &all[first..first + part.len()];
            let not_key = |key: bool| if key { 0x200_0000 } else { 0x101_0000 };
            let row = |i: usize| match style {
                Style::Short if self.kind == Kind::Sound => vec![],
                Style::Short => vec![here[i].len() as u32, part[i].1 as u32],
                _ => vec![part[i].0, here[i].len() as u32, not_key(part[i].2), part[i].1 as u32],
            };
            let rows = |r: std::ops::Range<usize>| -> Vec<u32> { r.flat_map(row).collect() };
            let n = part.len();
            let tfdt = boxed(b"tfdt", &[&numbers(&[1 << 24, 0, clock])]);
            // The run says how far after the fragment's start its data is, so it is made twice.
            let moof = |data: u32| {
                let (tfhd, truns) = match style {
                    Style::Short if self.kind == Kind::Sound => {
                        (numbers(&[0x2_0030, 1, 90, 0x200_0000]), vec![boxed(b"trun", &[&numbers(&[1, n as u32, data])])])
                    }
                    Style::Short => (
                        numbers(&[0x2_0020, 1, 0x101_0000]),
                        vec![boxed(b"trun", &[&numbers(&[1 << 24 | 0xa05, n as u32, data, not_key(true)]), &numbers(&rows(0..n))])],
                    ),
                    Style::Based => (
                        numbers(&[1, 1, 0, out.len() as u32 + data]),
                        vec![
                            boxed(b"trun", &[&numbers(&[1 << 24 | 0xf00, n as u32 - 1]), &numbers(&rows(0..n - 1))]),
                            boxed(b"trun", &[&numbers(&[1 << 24 | 0xf00, 1]), &numbers(&rows(n - 1..n))]),
                        ],
                    ),
                    _ => (
                        numbers(&[0x2_0000, 1]),
                        vec![boxed(b"trun", &[&numbers(&[1 << 24 | 0xf01, n as u32, data]), &numbers(&rows(0..n))])],
                    ),
                };
                let traf = boxed(b"traf", &[&boxed(b"tfhd", &[&tfhd]), &tfdt, &truns.concat()]);
                boxed(b"moof", &[&boxed(b"mfhd", &[&numbers(&[0, first as u32 / 50 + 1])]), &traf])
            };
            let size = moof(0).len() as u32;
            let moof = moof(size + 8);
            out.extend(moof);
            out.extend(boxed(b"mdat", &[&here.concat()]));
            clock += part.iter().map(|s| s.0).sum::<u32>();
        }
        out
    }
}

// --- Joining them and reading the result ---

fn joined(picture: &[u8], sound: &[u8]) -> io::Result<Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    let [p, s, o] = ["p", "s", "o"].map(|n| dir.path().join(n));
    std::fs::write(&p, picture).unwrap();
    std::fs::write(&s, sound).unwrap();
    join(&p, &s, &o, &mut || true).map(|()| std::fs::read(&o).unwrap())
}

struct Heard {
    id: u32,
    /// tkhd's length and elst's rows, in the film's time.
    length: u32,
    edits: Vec<u32>,
    scale: u32,
    samples: Vec<Sample>,
    contents: Vec<Vec<u8>>,
}

fn u32s(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4).map(|n| u32::from_be_bytes(n.try_into().unwrap())).collect()
}

const ANY: &[&[u8; 4]] = &[
    b"mvhd", b"trak", b"tkhd", b"edts", b"elst", b"mdia", b"mdhd", b"hdlr", b"minf", b"vmhd", b"smhd", b"dinf", b"stbl", b"stsd", b"stts",
    b"stsc", b"stsz", b"co64", b"ctts", b"stss",
];

/// (the film's time scale, length and next free id; its tracks)
fn heard(file: &[u8]) -> ([u32; 3], Vec<Heard>) {
    let mut at = 0;
    let mut moov = None;
    while at < file.len() {
        let size = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        if &file[at + 4..at + 8] == b"moov" {
            moov = Some(&file[at + 8..at + size]);
            break;
        }
        at += size;
    }
    let moov = boxes(moov.unwrap(), ANY).unwrap();
    let mvhd = u32s(one(&moov, b"mvhd").unwrap());
    let tracks = moov.iter().filter(|(k, _)| k == b"trak").map(|(_, t)| {
        let trak = boxes(t, ANY).unwrap();
        let tkhd = u32s(one(&trak, b"tkhd").unwrap());
        let mdia = boxes(one(&trak, b"mdia").unwrap(), ANY).unwrap();
        let minf = boxes(one(&mdia, b"minf").unwrap(), ANY).unwrap();
        let samples = listed_samples(&boxes(one(&minf, b"stbl").unwrap(), ANY).unwrap()).unwrap();
        Heard {
            id: tkhd[3],
            length: tkhd[5],
            edits: u32s(&one(&boxes(one(&trak, b"edts").unwrap(), ANY).unwrap(), b"elst").unwrap()[8..]),
            scale: u32s(one(&mdia, b"mdhd").unwrap())[5],
            contents: samples.iter().map(|s| file[s.offset as usize..][..s.size as usize].to_vec()).collect(),
            samples,
        }
    });
    ([mvhd[3], mvhd[4], *mvhd.last().unwrap()], tracks.collect())
}

fn assert_like(got: &Heard, made: &Made) {
    let times: Vec<_> = got.samples.iter().map(|s| (s.duration, s.shift, s.key)).collect();
    assert_eq!(times, made.samples);
    assert_eq!(got.scale, made.scale);
    assert!(got.contents.iter().enumerate().all(|(i, c)| *c == made.data(i)), "every sample is where the tables say");
}

#[test]
fn every_way_a_file_can_be_written_gives_the_same() {
    use Style::*;
    let (picture, sound) = (Made::picture(), Made::sound());
    let first = joined(&picture.file(Full), &sound.file(Full)).unwrap();
    let ([scale, length, next], tracks) = heard(&first);
    assert_eq!((scale, length, next), (1000, 8011, 3));
    assert_eq!((tracks[0].id, tracks[1].id), (1, 2));
    assert_like(&tracks[0], &picture);
    assert_like(&tracks[1], &sound);
    // The first picture comes two frames after the track's zero, and is shown at the film's start.
    assert_eq!(tracks[0].edits, [8000, 1024, 0x1_0000]);
    assert_eq!(tracks[1].edits, [8011, 0, 0x1_0000]);
    for (p, s) in [(Short, Short), (Based, Based), (Plain, Plain), (Full, Plain), (Plain, Short)] {
        assert!(joined(&picture.file(p), &sound.file(s)).unwrap() == first, "{p:?} {s:?}");
    }
}

#[test]
fn av1_is_joined_too() {
    let av1 = include_bytes!("../../scripts/ytdlp_mock/399.mp4");
    let out = joined(av1, SOUND).unwrap();
    let (_, tracks) = heard(&out);
    assert_eq!(tracks[0].samples.len(), 150);
    assert!(out.windows(4).any(|w| w == b"av1C"));
    // Not with a description that isn't AV1's.
    assert_eq!(joined(&swap(av1, b"av1C", b"avcC"), SOUND).unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn files_from_ffmpeg_keep_every_picture_and_sound() {
    let out = joined(PICTURE, SOUND).unwrap();
    let (_, tracks) = heard(&out);
    let dir = tempfile::tempdir().unwrap();
    for (t, (source, kind)) in tracks.iter().zip([(PICTURE, Kind::Picture), (SOUND, Kind::Sound)]) {
        let file = dir.path().join("source");
        std::fs::write(&file, source).unwrap();
        let was = Track::read(&file, kind).unwrap();
        assert_eq!((t.scale, t.samples.len()), (was.scale, was.samples.len()));
        for ((a, b), content) in t.samples.iter().zip(&was.samples).zip(&t.contents) {
            assert_eq!((a.duration, a.shift, a.key), (b.duration, b.shift, b.key));
            assert!(source[b.offset as usize..][..b.size as usize] == content[..]);
        }
    }
    assert_eq!(tracks[0].samples.len(), 150);
    assert!(tracks[0].samples.iter().any(|s| s.shift != tracks[0].samples[0].shift), "there are B-frames");
    assert!((6000..6040).contains(&tracks[1].length));
}

#[test]
fn times_are_said_in_the_new_files_own_clock() {
    // 90000 and 44100 to the second in the sources; the start stays in the track's clock.
    let mut picture = Made { movie_scale: 90000, edit: Some((0, 1024, 720_000)), ..Made::picture() };
    let mut sound = Made { movie_scale: 44100, edit: Some((0, 1024, 7 * 44100)), ..Made::sound() };
    let check = |p: &Made, s: &Made| {
        let ([_, length, _], t) = heard(&joined(&p.file(Style::Full), &s.file(Style::Plain)).unwrap());
        (length, t[0].length, t[0].edits.clone(), t[1].length, t[1].edits.clone())
    };
    assert_eq!(check(&picture, &sound), (8000, 8000, vec![8000, 1024, 0x1_0000], 7000, vec![7000, 1024, 0x1_0000]));
    // The sound starts half a second late, the picture a quarter: only the difference is kept.
    picture.edit = Some((22500, 1024, 720_000));
    sound.edit = Some((22050, 1024, 7 * 44100));
    let later = vec![250, u32::MAX, 0x1_0000, 7000, 1024, 0x1_0000];
    assert_eq!(check(&picture, &sound), (8000, 8000, vec![8000, 1024, 0x1_0000], 7250, later));
}

/// When each sample is seen or heard, in seconds, and at the end of the list when that is over. By ISO
/// 14496-12: the edit list (8.6.6) says from which time of the track it is shown and how long, and a
/// fragment's tfdt (8.8.12) and the shifts (8.6.1.3) say where in that same time a sample is.
/// `edit`: (pause, from, how long), pause and length in ms.
fn seen(samples: impl Iterator<Item = (u32, i32)>, first: u32, scale: u32, (pause, from, long): (u32, u32, u32)) -> Vec<f64> {
    let mut clock = i64::from(first);
    let mut last = f64::MIN;
    let when = |at: i64| f64::from(pause) / 1000.0 + (at - i64::from(from)) as f64 / f64::from(scale);
    let mut times = Vec::new();
    for (duration, shift) in samples {
        let at = clock + i64::from(shift);
        clock += i64::from(duration);
        times.push(when(at));
        last = last.max(when(at + i64::from(duration)));
    }
    times.push(last.min(f64::from(pause + long) / 1000.0));
    times
}

#[test]
fn an_edit_list_counts_in_the_fragments_own_time() {
    let whole = 8000;
    // (the picture's first fragment, its edit), (the sound's); units of 1/12800 and 1/44100 s.
    for (picture, sound) in [
        // Both cut from a longer stream at 10 s, each shown from its first sample on.
        ((128_000, (0, 129_024, whole)), (441_000, (0, 441_000, whole))),
        // The picture is shown from a second into it.
        ((128_000, (0, 141_824, 7000)), (441_000, (0, 485_100, 7000))),
        // Shown from half a second before there is any sound: that long a silence.
        ((128_000, (0, 129_024, whole)), (463_050, (0, 441_000, whole + 500))),
        // With a pause of its own, too.
        ((128_000, (250, 129_024, whole)), (463_050, (100, 441_000, whole + 500))),
        // Only the sound comes from later.
        ((0, (0, 1024, whole)), (44_100, (0, 44_100, whole))),
    ] {
        for style in [Style::Full, Style::Short, Style::Based] {
            let p = Made { first: picture.0, edit: Some(picture.1), ..Made::picture() };
            let s = Made { first: sound.0, edit: Some(sound.1), ..Made::sound() };
            let (_, tracks) = heard(&joined(&p.file(style), &s.file(style)).unwrap());
            let times: Vec<[Vec<f64>; 2]> = [&p, &s]
                .into_iter()
                .zip(&tracks)
                .map(|(m, t)| {
                    assert_like(t, m);
                    let (pause, from, long) = m.edit.unwrap();
                    let was = seen(m.samples.iter().map(|s| (s.0, s.1)), m.first, m.scale, (pause, from, long));
                    let (pause, from, long) = match t.edits[..] {
                        [long, from, _] => (0, from, long),
                        [pause, u32::MAX, _, long, from, _] => (pause, from, long),
                        _ => panic!("{:?}", t.edits),
                    };
                    [was, seen(t.samples.iter().map(|s| (s.duration, s.shift)), 0, t.scale, (pause, from, long))]
                })
                .collect();
            // The film may start earlier or later as a whole, but in all of it the same.
            let moved = times[0][0][0] - times[0][1][0];
            let near = |a: f64, b: f64| (a - b - moved).abs() < 0.0021;
            for [was, is] in &times {
                assert!(was.iter().zip(is).all(|(a, b)| near(*a, *b)), "{picture:?} {sound:?} {style:?}: {moved} {} {}", was[0], is[0]);
            }
        }
    }
    // Shown is only what comes before the first sample.
    let none = Made { first: 128_000, edit: Some((0, 0, 5000)), ..Made::picture() };
    assert_eq!(joined(&none.file(Style::Full), &Made::sound().file(Style::Full)).unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn frames_that_are_shown_before_their_turn() {
    let mut picture = Made::picture();
    picture.samples.iter_mut().for_each(|s| s.1 -= 1024);
    let (_, tracks) = heard(&joined(&picture.file(Style::Short), &Made::sound().file(Style::Full)).unwrap());
    assert_like(&tracks[0], &picture);
    assert_eq!(tracks[0].edits[1], 0);
}

#[test]
fn a_gap_between_fragments_stays_a_gap() {
    let file = Made::sound().file(Style::Full);
    // The second fragment's tfdt: 50 samples of 1024.
    let at = file.windows(4).enumerate().filter(|(_, w)| *w == b"tfdt").nth(1).unwrap().0 + 12;
    let moved = |to: u32| {
        let mut f = file.clone();
        f[at..at + 4].copy_from_slice(&to.to_be_bytes());
        f
    };
    // Only the second one moved: the third starts before it ends.
    assert!(joined(&Made::picture().file(Style::Full), &moved(51200 + 4410)).is_err());
    assert!(joined(&Made::picture().file(Style::Full), &moved(51200 - 1)).is_err());
    let two = Made { samples: vec![(1024, 0, true); 100], ..Made::sound() }.file(Style::Full);
    let mut later = two.clone();
    later[at..at + 4].copy_from_slice(&(51200u32 + 4410).to_be_bytes());
    let (_, tracks) = heard(&joined(&Made::picture().file(Style::Full), &later).unwrap());
    assert_eq!((tracks[1].samples[49].duration, tracks[1].samples[50].duration), (1024 + 4410, 1024));
}

#[test]
fn places_past_4_gb() {
    let track = |kind, id| Track {
        kind,
        id,
        scale: 1,
        language: 0,
        place: [0; 60],
        handler: vec![0; 25],
        media_header: vec![0; 8],
        description: vec![0; 8],
        prefix: 0,
        media_start: None,
        delay_ms: 0,
        shown_ms: None,
        samples: (0..6).map(|i| Sample { offset: i << 30, size: 1 << 30, duration: 1, shift: 0, key: true }).collect(),
        clock: 0,
        first: 0,
    };
    let tracks = [track(Kind::Picture, 1), track(Kind::Sound, 1)];
    let mut chunks = interleave(&tracks);
    let (head, end) = plan(&tracks, &mut chunks);
    assert_eq!(end, head.len() as u64 + (12 << 30));
    assert_eq!(head[head.len() - 8..], ((12u64 << 30) + 16).to_be_bytes());
    let places: Vec<Vec<u64>> = {
        let moov = &head[32 + 8..head.len() - 16];
        let traks: Vec<_> = boxes(moov, ANY).unwrap().into_iter().filter(|(k, _)| k == b"trak").collect();
        let inside = |b, k: &[u8; 4]| one(&boxes(b, ANY).unwrap(), k).unwrap();
        let stbl = |t| boxes(inside(inside(inside(t, b"mdia"), b"minf"), b"stbl"), ANY).unwrap();
        traks.iter().map(|(_, t)| listed_samples(&stbl(*t)).unwrap().iter().map(|s| s.offset - head.len() as u64).collect()).collect()
    };
    assert_eq!(places[0], (0..6).map(|i| i << 31).collect::<Vec<u64>>());
    assert_eq!(places[1], (0..6).map(|i| (i << 31) + (1 << 30)).collect::<Vec<u64>>());
}

fn swap(file: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let at = file.windows(from.len()).position(|w| w == from).unwrap_or_else(|| panic!("no {}", from.escape_ascii()));
    let mut out = file.to_vec();
    out[at..at + to.len()].copy_from_slice(to);
    out
}

#[test]
fn what_is_not_understood_is_refused() {
    let (p, s) = (Made::picture(), Made::sound());
    let (full, short, plain) = (p.file(Style::Full), p.file(Style::Short), p.file(Style::Plain));
    let sound = s.file(Style::Full);
    let after = |file: &[u8], kind: &[u8], skip: usize, to: u32| {
        let at = file.windows(4).position(|w| w == kind).unwrap() + 4 + skip;
        let mut out = file.to_vec();
        out[at..at + 4].copy_from_slice(&to.to_be_bytes());
        out
    };
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("nothing", vec![]),
        ("a web page", b"<!DOCTYPE html><title>Sign in</title>".to_vec()),
        ("another codec", swap(&full, b"avc1", b"av01")),
        ("another codec", swap(&full, b"avc1", b"vp09")),
        ("encrypted", swap(&full, b"avc1", b"encv")),
        ("encrypted", swap(&short, b"sidx", b"pssh")),
        ("a box from the future", swap(&full, b"mfhd", b"mfhx")),
        ("another track", after(&full, b"tfhd", 4, 2)),
        ("a second description", after(&full, b"stsd", 4, 2)),
        ("no H.264 settings", swap(&full, b"avcC", b"free")),
        ("cut short", full[..full.len() - 1].to_vec()),
        ("cut at a fragment", {
            let last = short.windows(4).rposition(|w| w == b"moof").unwrap() - 4;
            short[..last].to_vec()
        }),
        ("a sample outside", after(&full, b"trun", 8, 0x7fff_0000)),
        ("a sample in the index", after(&full, b"trun", 8, 0)),
        ("millions of samples", after(&full, b"trun", 4, u32::MAX)),
        ("no clock", after(&full, b"mdhd", 12, 0)),
        ("another number of samples", after(&plain, b"stsz", 8, 199)),
        ("another number of samples", after(&plain, b"stts", 8, 199)),
        ("another number of samples", after(&plain, b"ctts", 8, 7)),
        ("another number of samples", after(&plain, b"stsc", 12, 8)),
        ("millions of rows", after(&plain, b"stco", 4, u32::MAX)),
        ("a chunk outside", after(&plain, b"stco", 8, u32::MAX)),
        ("two chunks in one place", after(&plain, b"stco", 12, 32)),
        ("pictures that aren't", after(&plain, b"mdat", 0, 77)),
        ("sound for a picture", sound.clone()),
    ];
    for (what, file) in cases {
        let e = joined(&file, &sound).map(|_| ()).expect_err(what);
        assert_eq!(e.kind(), ErrorKind::InvalidData, "{what}: {e}");
    }
    assert!(joined(&full, &full).is_err(), "a picture for the sound");
}

#[test]
fn stops_when_told_to() {
    let dir = tempfile::tempdir().unwrap();
    let [p, s, o] = ["p", "s", "o"].map(|n| dir.path().join(n));
    std::fs::write(&p, PICTURE).unwrap();
    std::fs::write(&s, SOUND).unwrap();
    let mut asked = 0;
    let stopped = join(&p, &s, &o, &mut || {
        asked += 1;
        asked < 4
    });
    assert_eq!(stopped.unwrap_err().kind(), ErrorKind::Interrupted);
}

/// A few bytes changed, some bytes gone or twice, and maybe cut short.
fn damaged(file: Vec<u8>) -> impl Strategy<Value = Vec<u8>> {
    let len = file.len();
    let value = prop_oneof![any::<u8>(), Just(0u8), Just(0xff), Just(0x7f), Just(1)];
    let poke = proptest::collection::vec((0..len, value), 0..5);
    (poke, 0..len, 0..40usize, any::<bool>(), proptest::option::weighted(0.2, 0..len)).prop_map(move |(pokes, at, n, twice, cut)| {
        let mut f = file.clone();
        for (i, v) in pokes {
            f[i] = v;
        }
        if n > 30 {
            let piece: Vec<u8> = f[at..(at + n - 30).min(len)].to_vec();
            if twice { drop(f.splice(at..at, piece)) } else { drop(f.drain(at..at + piece.len())) }
        }
        f.truncate(cut.unwrap_or(usize::MAX));
        f
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn damaged_files_are_refused_or_give_a_whole_file(
        picture in prop_oneof![
            damaged(Made { samples: Made::picture().samples[..60].to_vec(), ..Made::picture() }.file(Style::Full)),
            damaged(Made { samples: Made::picture().samples[..60].to_vec(), ..Made::picture() }.file(Style::Short)),
            damaged(Made { samples: Made::picture().samples[..60].to_vec(), ..Made::picture() }.file(Style::Plain)),
        ],
        sound in prop_oneof![
            3 => Just(Made { samples: Made::sound().samples[..60].to_vec(), ..Made::sound() }.file(Style::Full)),
            1 => damaged(Made { samples: Made::sound().samples[..60].to_vec(), ..Made::sound() }.file(Style::Short)),
        ],
    ) {
        let size = picture.len() + sound.len();
        match crate::fuzz_util::bounded(10, move || joined(&picture, &sound)) {
            Ok(out) => {
                prop_assert!(out.len() < size + 8192);
                heard(&out);
            }
            Err(e) => prop_assert!(matches!(e.kind(), ErrorKind::InvalidData | ErrorKind::UnexpectedEof), "{e}"),
        }
    }
}
