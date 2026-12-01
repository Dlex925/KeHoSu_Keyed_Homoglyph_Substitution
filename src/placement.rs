use blake2::{Blake2b512, Digest};
use unicode_segmentation::UnicodeSegmentation;

use crate::carriers::{Row, row_of, skeleton};

const WINDOW: usize = 17;

pub const SYMBOLS: usize = 1024;

const _: () = assert!(SYMBOLS.is_power_of_two());

fn stable(c: char) -> Option<&'static Row> {
    let row = row_of(c)?;
    row_of(row.0.to_ascii_lowercase())
        .filter(|low| low.1.is_some())
        .map(|_| row)
}

pub fn stable_carrier_count(text: &str) -> usize {
    text.chars().filter(|c| stable(*c).is_some()).count()
}

fn folded(text: &str) -> (Vec<char>, Vec<usize>) {
    let mut view = Vec::new();
    let mut from = Vec::new();
    for (i, c) in text.chars().enumerate() {
        let latin = row_of(c).map_or(c, |row| row.0);
        if latin.is_whitespace() {
            if view.last() == Some(&' ') {
                continue;
            }
            view.push(' ');
        } else {
            view.push(latin.to_uppercase().next().unwrap_or(latin));
        }
        from.push(i);
    }
    (view, from)
}

fn bounds(view: &[char]) -> Vec<usize> {
    let mut at = 0;
    let mut cuts = vec![0];
    for piece in view.iter().collect::<String>().split_sentence_bounds() {
        at += piece.chars().count();
        cuts.push(at);
    }
    cuts
}

pub fn sentences(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let (view, from) = folded(text);
    bounds(&view)
        .windows(2)
        .map(|w| {
            let end = from.get(w[1]).copied().unwrap_or(chars.len());
            chars[from[w[0]]..end].iter().collect::<String>()
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn context(sentence: &[char], pos: usize, w: usize) -> String {
    let lo = pos.saturating_sub(w / 2).min(sentence.len());
    let hi = (pos + w / 2 + 1).min(sentence.len());
    skeleton(&sentence[lo..hi].iter().collect::<String>())
        .trim_end()
        .to_lowercase()
}

pub fn index_of(key: &[u8], ctx: &str, n_symbols: usize) -> usize {
    Blake2b512::new()
        .chain_update(key)
        .chain_update(ctx)
        .finalize()
        .iter()
        .take(8)
        .fold(0usize, |a, b| a << 8 | *b as usize)
        % n_symbols.max(1)
}

pub(crate) fn carriers(text: &str) -> Vec<(usize, usize, &'static Row, String)> {
    let chars: Vec<char> = text.chars().collect();
    let (view, from) = folded(text);
    bounds(&view)
        .windows(2)
        .flat_map(|w| {
            let sentence = &view[w[0]..w[1]];
            (w[0]..w[1])
                .filter_map(|i| {
                    let at = from[i];
                    Some((
                        at,
                        i,
                        stable(chars[at])?,
                        context(sentence, i - w[0], WINDOW),
                    ))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

pub(crate) fn trusted_carriers(text: &str) -> Vec<(usize, usize, &'static Row, String)> {
    let end = folded(text).0.len().saturating_sub(WINDOW / 2);
    let trusted = WINDOW / 2..end;
    carriers(text)
        .into_iter()
        .filter(|(_, seen, _, _)| trusted.contains(seen))
        .collect()
}

pub fn contexts(text: &str) -> Vec<String> {
    carriers(text)
        .into_iter()
        .map(|(_, _, _, ctx)| ctx)
        .collect()
}
