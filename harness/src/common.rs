use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use kehosu::analysis::decode_tally;
use kehosu::*;

pub(crate) const PID: u8 = 7;

pub(crate) const UID: u32 = 1312;

pub(crate) const REPORT_KEY: [u8; 32] = [
    0x2d, 0x35, 0x18, 0x3b, 0x10, 0xb5, 0x8f, 0xcb, 0x2d, 0xf7, 0x11, 0x58, 0x52, 0xc3, 0xfc, 0xbf,
    0xbf, 0x83, 0x72, 0xdb, 0xd5, 0x1a, 0x93, 0x4a, 0x0b, 0x09, 0x9c, 0x4c, 0xbd, 0xf7, 0xf9, 0x8d,
];

pub(crate) const TRIALS: usize = 256;

pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub(crate) fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }
}

pub(crate) fn letters(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphabetic()).count()
}

pub(crate) type Filter = (&'static str, fn(&str) -> bool);

pub(crate) const FILTERS: [Filter; 4] = [
    ("40 to 400 letters", |s| (40..=400).contains(&letters(s))),
    ("ends in punctuation", |s| s.ends_with(['.', '!', '?'])),
    ("three-quarters lower", |s| {
        let alphabetic = s.chars().filter(|c| c.is_alphabetic());
        let lower = alphabetic.clone().filter(|c| c.is_lowercase()).count();
        lower * 4 >= alphabetic.count() * 3
    }),
    ("segmentation round trip", |s| sentences(s) == [s]),
];

pub(crate) fn candidates(text: &str) -> Vec<String> {
    text.split_inclusive(['.', '!', '?'])
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

pub(crate) fn keep(text: &str) -> Vec<String> {
    let mut kept = candidates(text);
    for (_, pass) in FILTERS {
        kept.retain(|s| pass(s));
    }
    kept
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corpus {
    Books,
    LlmStories,
}

static CORPUS: OnceLock<Corpus> = OnceLock::new();

pub(crate) fn select_corpus(corpus: Corpus) {
    CORPUS
        .set(corpus)
        .expect("the corpus is selected once, at startup");
}

pub(crate) fn llm_mode() -> bool {
    *CORPUS.get().expect("no corpus selected") == Corpus::LlmStories
}

pub(crate) fn corpus_dir() -> PathBuf {
    std::env::var_os("KEHOSU_CORPUS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../texts");
            match llm_mode() {
                false => root.join("books"),
                true => root.join("llm-stories/corpus"),
            }
        })
}

pub(crate) fn corpus_paths() -> Vec<PathBuf> {
    let dir = corpus_dir();
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read the corpus directory {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .filter(|p| !p.file_name().unwrap().to_string_lossy().starts_with('.'))
        .collect();
    paths.sort();
    paths
}

pub(crate) fn corpus() -> &'static Vec<String> {
    static C: OnceLock<Vec<String>> = OnceLock::new();
    C.get_or_init(|| {
        corpus_paths()
            .iter()
            .flat_map(|p| keep(&fs::read_to_string(p).unwrap()))
            .collect()
    })
}

pub(crate) fn document_from(skip: usize, want: usize) -> String {
    let all = corpus();
    let mut doc = String::new();
    for i in 0..all.len() {
        if letters(&doc) >= want {
            break;
        }
        doc.push_str(&all[(skip + i) % all.len()]);
        doc.push(' ');
    }
    doc.trim_end().to_string()
}

pub(crate) fn document(want: usize) -> String {
    document_from(0, want)
}

pub(crate) fn marked(key: &[u8; 32], text: &str) -> String {
    embed(key, PID, UID, text).expect("marking failed")
}

pub(crate) fn recovers(key: &[u8; 32], text: &str) -> bool {
    matches!(extract(key, text), Ok(id) if id == (PID, UID))
}

pub(crate) fn fragment(text: &str, pieces: usize, on_sentences: bool, rng: &mut Rng) -> String {
    let mut parts: Vec<String> = if on_sentences {
        let s = sentences(text);
        let per = s.len().div_ceil(pieces);
        s.chunks(per).map(|c| c.join(" ")).collect()
    } else {
        let chars: Vec<char> = text.chars().collect();
        let per = chars.len().div_ceil(pieces);
        chars.chunks(per).map(|c| c.iter().collect()).collect()
    };
    rng.shuffle(&mut parts);
    parts.join(" ")
}

pub(crate) type Attack = fn(&str, usize, bool, &mut Rng) -> String;

pub(crate) type NamedAttack = (&'static str, Box<dyn Fn(&str, &mut Rng) -> String>);

pub(crate) type Wrap = (&'static str, fn(&str) -> String);

pub(crate) fn sites(len: usize, n: usize, contiguous: bool, rng: &mut Rng) -> Vec<usize> {
    if contiguous {
        let start = rng.below(len.saturating_sub(n).max(1));
        return (0..n).map(|k| start + k).collect();
    }
    let mut all: Vec<usize> = (0..len).collect();
    rng.shuffle(&mut all);
    all.truncate(n);
    all.sort_unstable();
    all
}

pub(crate) fn recase(text: &str, n: usize, contiguous: bool, rng: &mut Rng) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for i in sites(chars.len(), n, contiguous, rng) {
        if let Some(c) = chars.get_mut(i) {
            *c = match c.is_lowercase() {
                true => c.to_uppercase().next().unwrap_or(*c),
                false => c.to_lowercase().next().unwrap_or(*c),
            };
        }
    }
    chars.into_iter().collect()
}

pub(crate) fn rewrite(text: &str, n: usize, contiguous: bool, rng: &mut Rng) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for i in sites(chars.len(), n, contiguous, rng) {
        if let Some(c) = chars.get_mut(i) {
            *c = 'q';
        }
    }
    chars.into_iter().collect()
}

pub(crate) fn delete(text: &str, n: usize, contiguous: bool, rng: &mut Rng) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let mut at = sites(chars.len(), n, contiguous, rng);
    at.dedup();
    for i in at.into_iter().rev() {
        if i < chars.len() {
            chars.remove(i);
        }
    }
    chars.into_iter().collect()
}

pub(crate) fn insert(text: &str, n: usize, contiguous: bool, rng: &mut Rng) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let at = sites(chars.len(), n, contiguous, rng);
    let at = match contiguous {
        true => vec![at.first().copied().unwrap_or(0); n],
        false => at,
    };
    for (k, i) in at.into_iter().enumerate() {
        chars.insert((i + k).min(chars.len()), 'q');
    }
    chars.into_iter().collect()
}

pub(crate) fn excerpt(chars: &[char], want: usize, rng: &mut Rng) -> String {
    let start = rng.below(chars.len().saturating_sub(3 * want).max(1));
    let mut taken = 0;
    chars[start..]
        .iter()
        .take_while(|c| {
            taken += usize::from(c.is_alphabetic());
            taken <= want
        })
        .collect()
}

pub(crate) fn mixed_script(text: &str, rng: &mut Rng) -> String {
    let digits: Vec<u32> = (0..carrier_count(text))
        .map(|_| rng.below(2) as u32)
        .collect();
    embed_digits(text, &digits).expect("random variants do not fit")
}

pub(crate) fn sample(all: &[String], n: usize, rng: &mut Rng) -> String {
    let start = rng.below(all.len() - n);
    all[start..start + n].join(" ")
}

pub(crate) fn wilson(k: usize, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let z = 1.959964f64;
    let (k, n) = (k as f64, n as f64);
    let p = k / n;
    let den = 1.0 + z * z / n;
    let centre = (p + z * z / (2.0 * n)) / den;
    let half = z * ((p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt()) / den;
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

pub(crate) fn rate_line(
    out: &mut impl Write,
    table: &str,
    row: &str,
    col: &str,
    k: usize,
    n: usize,
) {
    let (lo, hi) = wilson(k, n);
    writeln!(
        out,
        "{table},{row},{col},{k},{n},{:.3},{lo:.3},{hi:.3}",
        k as f64 / n as f64
    )
    .unwrap();
}

pub(crate) fn hits(trials: usize, mut attack: impl FnMut(&mut Rng) -> (String, [u8; 32])) -> usize {
    let mut rng = Rng(0x5EED);
    (0..trials)
        .filter(|_| {
            let (t, k) = attack(&mut rng);
            recovers(&k, &t)
        })
        .count()
}

pub(crate) const WINDOW: usize = 17;

pub(crate) fn is_stable(c: char) -> bool {
    stable_carrier_count(&c.to_string()) == 1
}

pub(crate) fn to_bytes(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8)
        .map(|c| {
            c.iter()
                .enumerate()
                .fold(0u8, |b, (i, v)| b | u8::from(*v) << i)
        })
        .collect()
}

pub(crate) fn replica_decode(
    key: &[u8; 32],
    read: &[(usize, Option<bool>)],
    keep: &[bool],
) -> bool {
    let mut tally: HashMap<usize, i32> = HashMap::new();
    for ((idx, bit), k) in read.iter().zip(keep) {
        if let (Some(b), true) = (bit, k) {
            *tally.entry(*idx).or_default() += if *b { 1 } else { -1 };
        }
    }
    matches!(decode_tally(&tally, PAYLOAD * 8, |d| open(key, d).ok()).0, Some(id) if id == (PID, UID))
}

pub(crate) fn distinct_read(read: &[(usize, Option<bool>)], keep: &[bool]) -> usize {
    read.iter()
        .zip(keep)
        .filter(|((_, b), k)| b.is_some() && **k)
        .map(|((i, _), _)| *i)
        .collect::<HashSet<_>>()
        .len()
}

pub(crate) fn out(dir: &str, name: &str) -> fs::File {
    fs::File::create(Path::new(dir).join(name)).unwrap()
}

pub(crate) fn all_len(t: &str) -> usize {
    sentences(t).len()
}
