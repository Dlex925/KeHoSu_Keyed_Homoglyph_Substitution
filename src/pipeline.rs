use std::collections::{HashMap, HashSet};

use crate::Error;
use crate::carriers::variants;
use crate::fountain::{fountain_decode, fountain_encode};
use crate::payload::{PAYLOAD, open, seal};
use crate::placement::{SYMBOLS, carriers, index_of, trusted_carriers};

const SLACK: usize = 16;

pub(crate) const OVERHEAD: usize = 8;

const ROUNDS: usize = 8;

pub(crate) fn to_bits(payload: &[u8]) -> Vec<bool> {
    payload
        .iter()
        .flat_map(|b| (0..8).map(move |i| b >> i & 1 == 1))
        .collect()
}

fn to_bytes(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8)
        .map(|c| {
            c.iter()
                .enumerate()
                .fold(0u8, |b, (i, v)| b | u8::from(*v) << i)
        })
        .collect()
}

pub fn embed(key: &[u8; 32], pid: u8, uid: u32, text: &str) -> Result<String, Error> {
    embed_bits(key, &to_bits(&seal(key, pid, uid)), text)
}

pub(crate) fn embed_bits(key: &[u8; 32], payload: &[bool], text: &str) -> Result<String, Error> {
    let mut chars: Vec<char> = text.chars().collect();
    for (at, _, row, ctx) in carriers(text) {
        let bit = fountain_encode(payload, index_of(key, &ctx, SYMBOLS));
        chars[at] = variants(row)
            .nth(usize::from(bit))
            .ok_or(Error::NoVariant(row.0, u32::from(bit)))?;
    }
    let addressed: HashSet<usize> = trusted_carriers(text)
        .iter()
        .map(|(_, _, _, ctx)| index_of(key, ctx, SYMBOLS))
        .collect();
    let need = payload.len() + OVERHEAD;
    if addressed.len() < need {
        return Err(Error::TooFewSymbols(addressed.len(), need));
    }
    Ok(chars.into_iter().collect())
}

pub(crate) fn votes(key: &[u8; 32], text: &str) -> HashMap<usize, i32> {
    let chars: Vec<char> = text.chars().collect();
    let mut tally = HashMap::new();
    for (at, _, row, ctx) in trusted_carriers(text) {
        let Some(bit) = variants(row).position(|v| v == chars[at]) else {
            continue;
        };
        *tally.entry(index_of(key, &ctx, SYMBOLS)).or_default() += if bit == 1 { 1 } else { -1 };
    }
    tally
}

pub(crate) fn solve<T>(
    tally: &HashMap<usize, i32>,
    k: usize,
    open: impl Fn(&[u8]) -> Option<T>,
) -> (Option<T>, usize) {
    let mut pool: Vec<(i32, usize, bool)> = tally
        .iter()
        .filter(|(_, v)| **v != 0)
        .map(|(i, v)| (-v.abs(), *i, *v > 0))
        .collect();
    pool.sort_unstable();

    if pool.len() < k {
        return (None, 0);
    }
    let draw = (k + SLACK).min(pool.len());
    let mut seed = 0x5EEDu64;
    let mut queries = 0;
    for round in 0..ROUNDS {
        if round > 0 {
            let top = (2 * draw).min(pool.len());
            for i in (1..top).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                pool.swap(i, (seed % (i as u64 + 1)) as usize);
            }
        }
        let drawn: Vec<(usize, bool)> = pool[..draw].iter().map(|(_, i, b)| (*i, *b)).collect();

        if let Some(bits) = fountain_decode(&drawn, k) {
            queries += 1;
            if let Some(id) = open(&to_bytes(&bits)) {
                return (Some(id), queries);
            }
        }

        if pool.len() <= draw {
            break;
        }
    }
    (None, queries)
}

pub fn extract_queries(key: &[u8; 32], text: &str) -> (Result<(u8, u32), Error>, usize) {
    let (id, queries) = solve(&votes(key, text), PAYLOAD * 8, |data| open(key, data).ok());
    (id.ok_or(Error::NotFound), queries)
}

pub fn extract(key: &[u8; 32], text: &str) -> Result<(u8, u32), Error> {
    extract_queries(key, text).0
}
