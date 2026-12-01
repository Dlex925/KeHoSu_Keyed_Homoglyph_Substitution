use std::collections::HashMap;

use crate::Error;
use crate::carriers::variants;
use crate::placement::{SYMBOLS, index_of, trusted_carriers};

pub fn read_carriers(key: &[u8; 32], text: &str) -> Vec<(usize, Option<bool>)> {
    let chars: Vec<char> = text.chars().collect();
    trusted_carriers(text)
        .into_iter()
        .map(|(at, _, row, ctx)| {
            let bit = variants(row).position(|v| v == chars[at]).map(|b| b == 1);
            (index_of(key, &ctx, SYMBOLS), bit)
        })
        .collect()
}

pub fn decode_tally<T>(
    tally: &HashMap<usize, i32>,
    k: usize,
    open: impl Fn(&[u8]) -> Option<T>,
) -> (Option<T>, usize) {
    crate::pipeline::solve(tally, k, open)
}

pub fn embed_bits(key: &[u8; 32], payload: &[bool], text: &str) -> Result<String, Error> {
    crate::pipeline::embed_bits(key, payload, text)
}
