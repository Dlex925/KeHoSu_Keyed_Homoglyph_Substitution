use crate::Error;

pub const TABLE: &[(char, Option<char>, Option<char>)] = &[
    ('a', Some('\u{0430}'), None),
    ('c', Some('\u{0441}'), Some('\u{03F2}')),
    ('e', Some('\u{0435}'), None),
    ('i', Some('\u{0456}'), None),
    ('j', Some('\u{0458}'), None),
    ('o', Some('\u{043E}'), Some('\u{03BF}')),
    ('p', Some('\u{0440}'), Some('\u{03C1}')),
    ('s', Some('\u{0455}'), None),
    ('x', Some('\u{0445}'), Some('\u{03C7}')),
    ('y', Some('\u{0443}'), None),
    ('A', Some('\u{0410}'), Some('\u{0391}')),
    ('B', Some('\u{0412}'), Some('\u{0392}')),
    ('C', Some('\u{0421}'), Some('\u{03F9}')),
    ('E', Some('\u{0415}'), Some('\u{0395}')),
    ('H', Some('\u{041D}'), Some('\u{0397}')),
    ('I', Some('\u{0406}'), Some('\u{0399}')),
    ('J', Some('\u{0408}'), None),
    ('K', Some('\u{041A}'), Some('\u{039A}')),
    ('M', Some('\u{041C}'), Some('\u{039C}')),
    ('N', None, Some('\u{039D}')),
    ('O', Some('\u{041E}'), Some('\u{039F}')),
    ('P', Some('\u{0420}'), Some('\u{03A1}')),
    ('S', Some('\u{0405}'), None),
    ('T', Some('\u{0422}'), Some('\u{03A4}')),
    ('X', Some('\u{0425}'), Some('\u{03A7}')),
    ('Y', Some('\u{0423}'), Some('\u{03A5}')),
    ('Z', None, Some('\u{0396}')),
];

pub fn row_of(c: char) -> Option<&'static (char, Option<char>, Option<char>)> {
    TABLE
        .iter()
        .find(|(l, cy, gr)| *l == c || *cy == Some(c) || *gr == Some(c))
}

pub(crate) type Row = (char, Option<char>, Option<char>);

pub(crate) fn variants(row: &Row) -> impl Iterator<Item = char> {
    [Some(row.0), row.1].into_iter().flatten()
}

pub fn carrier_count(text: &str) -> usize {
    text.chars()
        .filter(|c| row_of(*c).is_some_and(|row| row.1.is_some()))
        .count()
}

pub fn skeleton(text: &str) -> String {
    text.chars()
        .map(|c| match row_of(c) {
            Some(row) => row.0,
            None => c,
        })
        .collect()
}

pub fn embed_digits(text: &str, digits: &[u32]) -> Result<String, Error> {
    let carriers = carrier_count(text);
    if carriers < digits.len() {
        return Err(Error::TooManyDigits(digits.len(), carriers));
    }

    let mut digits = digits.iter();
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match row_of(c).filter(|row| row.1.is_some()) {
            None => out.push(c),
            Some(row) => {
                let d = *digits.next().unwrap_or(&0);
                let variant = variants(row)
                    .nth(d as usize)
                    .ok_or(Error::NoVariant(row.0, d))?;
                out.push(variant);
            }
        }
    }
    Ok(out)
}

pub fn extract_digits(text: &str) -> Result<Vec<u32>, Error> {
    let mut digits = Vec::new();
    for c in text.chars() {
        let Some(row) = row_of(c) else { continue };
        if row.2 == Some(c) {
            return Err(Error::NotBinary(c));
        }
        if row.1.is_some() {
            let d = variants(row).position(|v| v == c).unwrap_or(0);
            digits.push(d as u32);
        }
    }
    Ok(digits)
}
