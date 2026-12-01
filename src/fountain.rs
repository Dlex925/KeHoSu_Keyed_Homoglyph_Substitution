fn row(index: usize, k: usize) -> u128 {
    let mix = |mut x: u64| {
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    };
    let lo = u128::from(mix(index as u64));
    let hi = u128::from(mix((index as u64).wrapping_add(0x9E37_79B9_7F4A_7C15)));
    let mask = u128::MAX.checked_shr(128 - k.min(128) as u32).unwrap_or(0);
    (lo | hi << 64) & mask
}

pub fn fountain_encode(payload: &[bool], index: usize) -> bool {
    debug_assert!(payload.len() <= 128, "a coded row is one u128 wide");
    let bits = payload
        .iter()
        .enumerate()
        .take(128)
        .fold(0u128, |a, (i, b)| a | u128::from(*b) << i);
    (row(index, payload.len()) & bits).count_ones() % 2 == 1
}

pub fn fountain_decode(symbols: &[(usize, bool)], k: usize) -> Option<Vec<bool>> {
    let mut basis: Vec<Option<(u128, bool)>> = vec![None; k];
    for (index, value) in symbols {
        let (mut r, mut v) = (row(*index, k), *value);
        while r != 0 {
            let pivot = r.trailing_zeros() as usize;
            match basis[pivot] {
                None => {
                    basis[pivot] = Some((r, v));
                    break;
                }
                Some((br, bv)) => {
                    r ^= br;
                    v ^= bv;
                }
            }
        }
    }
    let mut solved = 0u128;
    for pivot in (0..k).rev() {
        let (r, v) = basis[pivot]?;
        if v != ((r & solved).count_ones() % 2 == 1) {
            solved |= 1 << pivot;
        }
    }
    Some((0..k).map(|i| solved >> i & 1 == 1).collect())
}
