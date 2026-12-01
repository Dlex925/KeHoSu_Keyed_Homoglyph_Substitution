use std::collections::{HashMap, HashSet};

use kehosu::analysis::{decode_tally, embed_bits, read_carriers};
use kehosu::*;

use crate::common::*;
use crate::reed_solomon::*;

pub(crate) fn bits_of(bytes: &[u8]) -> Vec<bool> {
    bytes
        .iter()
        .flat_map(|b| (0..8).map(move |i| b >> i & 1 == 1))
        .collect()
}

pub(crate) fn rs_embed(key: &[u8; 32], text: &str) -> Option<String> {
    embed_bits(key, &bits_of(&rs_encode(&seal(key, PID, UID))), text).ok()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Dec {
    Lib,
    Ransac,
    Rs,
}

impl Dec {
    pub fn name(self) -> &'static str {
        match self {
            Dec::Lib => "shipped",
            Dec::Ransac => "ransac",
            Dec::Rs => "rs",
        }
    }
}

pub(crate) fn tally_of(read: &[(usize, Option<bool>)]) -> HashMap<usize, i32> {
    let mut t: HashMap<usize, i32> = HashMap::new();
    for (idx, bit) in read {
        if let Some(b) = bit {
            *t.entry(*idx).or_default() += if *b { 1 } else { -1 };
        }
    }
    t
}

pub(crate) const RANSAC_ITERS: usize = 4000;

pub(crate) const RANSAC_TAGS: usize = 64;

pub(crate) fn ransac_extract(key: &[u8; 32], text: &str) -> (Option<(u8, u32)>, usize) {
    let read = read_carriers(key, text);
    if !read.iter().any(|(_, b)| *b == Some(true)) {
        return (None, 0);
    }
    let tally = tally_of(&read);
    let k = PAYLOAD * 8;
    let (id, mut q) = decode_tally(&tally, k, |d| open(key, d).ok());
    if id.is_some() {
        return (id, q);
    }
    let mut eqs: Vec<(usize, bool, i32)> = tally
        .iter()
        .filter(|(_, v)| **v != 0)
        .map(|(i, v)| (*i, *v > 0, v.abs()))
        .collect();

    eqs.sort_unstable_by_key(|e| e.0);
    if eqs.len() < k {
        return (None, q);
    }
    let strong: Vec<usize> = (0..eqs.len()).filter(|i| eqs[*i].2 >= 2).collect();
    let weak: Vec<usize> = (0..eqs.len()).filter(|i| eqs[*i].2 == 1).collect();
    let draw = (k + 4).min(eqs.len());
    let mut rng = Rng(0xA5A5_5A5A ^ eqs.len() as u64);
    let mut seen: HashSet<u128> = HashSet::new();
    let mut tags = 0;
    for _ in 0..RANSAC_ITERS {
        let mut pick: Vec<usize> = strong.clone();
        rng.shuffle(&mut pick);
        pick.truncate(draw);
        if pick.len() < draw {
            let mut w = weak.clone();
            rng.shuffle(&mut w);
            pick.extend(w.into_iter().take(draw - pick.len()));
        }
        let drawn: Vec<(usize, bool)> = pick.iter().map(|i| (eqs[*i].0, eqs[*i].1)).collect();
        let Some(x) = fountain_decode(&drawn, k) else {
            continue;
        };
        let packed = x
            .iter()
            .enumerate()
            .fold(0u128, |a, (i, b)| a | u128::from(*b) << i);
        if !seen.insert(packed) {
            continue;
        }
        let in_draw: HashSet<usize> = pick.iter().copied().collect();
        let (mut outside, mut bad) = (0, 0);
        for (j, (idx, bit, _)) in eqs.iter().enumerate() {
            if in_draw.contains(&j) {
                continue;
            }
            outside += 1;
            bad += usize::from(fountain_encode(&x, *idx) != *bit);
        }
        if bad * 4 > outside {
            continue;
        }
        tags += 1;
        q += 1;
        if let Ok(id) = open(key, &to_bytes(&x)) {
            return (Some(id), q);
        }
        if tags >= RANSAC_TAGS {
            break;
        }
    }
    (None, q)
}

pub(crate) fn rs_extract(key: &[u8; 32], text: &str) -> (Option<(u8, u32)>, usize) {
    let read = read_carriers(key, text);
    if !read.iter().any(|(_, b)| *b == Some(true)) {
        return (None, 0);
    }
    let tally = tally_of(&read);
    decode_tally(&tally, RS_N * 8, |d| {
        rs_decode(d).and_then(|m| open(key, &m).ok())
    })
}

pub(crate) fn decodes(dec: Dec, key: &[u8; 32], text: &str) -> bool {
    let id = match dec {
        Dec::Lib => extract(key, text).ok(),
        Dec::Ransac => ransac_extract(key, text).0,
        Dec::Rs => rs_extract(key, text).0,
    };
    id == Some((PID, UID))
}
