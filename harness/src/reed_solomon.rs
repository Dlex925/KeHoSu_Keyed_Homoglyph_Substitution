use std::sync::OnceLock;

pub(crate) struct Gf {
    exp: [u8; 512],
    log: [u8; 256],
}

pub(crate) fn gf() -> &'static Gf {
    static G: OnceLock<Gf> = OnceLock::new();
    G.get_or_init(|| {
        let (mut exp, mut log) = ([0u8; 512], [0u8; 256]);
        let mut x: u16 = 1;
        for (i, e) in exp.iter_mut().take(255).enumerate() {
            *e = x as u8;
            log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= 0x11d;
            }
        }
        for i in 255..512 {
            exp[i] = exp[i - 255];
        }
        Gf { exp, log }
    })
}

pub(crate) fn gmul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    let g = gf();
    g.exp[g.log[a as usize] as usize + g.log[b as usize] as usize]
}

pub(crate) fn ginv(a: u8) -> u8 {
    let g = gf();
    g.exp[255 - g.log[a as usize] as usize]
}

pub(crate) fn gpow2(e: i32) -> u8 {
    gf().exp[e.rem_euclid(255) as usize]
}

pub(crate) fn peval(p: &[u8], x: u8) -> u8 {
    p.iter().rev().fold(0u8, |acc, c| gmul(acc, x) ^ c)
}

pub(crate) const RS_N: usize = 15;

pub(crate) const RS_K: usize = 9;

pub(crate) const RS_P: usize = RS_N - RS_K;

pub(crate) fn rs_encode(msg: &[u8]) -> Vec<u8> {
    assert_eq!(msg.len(), RS_K);

    let mut g = vec![1u8];
    for i in 0..RS_P {
        let r = gpow2(i as i32);
        let mut ng = vec![0u8; g.len() + 1];
        for (j, c) in g.iter().enumerate() {
            ng[j + 1] ^= c;
            ng[j] ^= gmul(*c, r);
        }
        g = ng;
    }

    let mut rem = [0u8; RS_N];
    rem[RS_P..].copy_from_slice(msg);
    for d in (RS_P..RS_N).rev() {
        let c = rem[d];
        if c != 0 {
            for (j, gj) in g.iter().enumerate() {
                rem[d - RS_P + j] ^= gmul(c, *gj);
            }
        }
    }
    let mut cw = vec![0u8; RS_N];
    cw[..RS_P].copy_from_slice(&rem[..RS_P]);
    cw[RS_P..].copy_from_slice(msg);
    cw
}

pub(crate) fn rs_decode(cw: &[u8]) -> Option<Vec<u8>> {
    let mut r = cw.to_vec();
    let s: Vec<u8> = (0..RS_P).map(|j| peval(&r, gpow2(j as i32))).collect();
    if s.iter().all(|x| *x == 0) {
        return Some(r[RS_P..].to_vec());
    }

    let (mut c, mut b) = (vec![1u8], vec![1u8]);
    let (mut l, mut m, mut bb) = (0usize, 1usize, 1u8);
    for n in 0..RS_P {
        let mut d = s[n];
        for i in 1..=l.min(c.len() - 1) {
            d ^= gmul(c[i], s[n - i]);
        }
        if d == 0 {
            m += 1;
            continue;
        }
        let coef = gmul(d, ginv(bb));
        let mut nc = c.clone();
        if nc.len() < b.len() + m {
            nc.resize(b.len() + m, 0);
        }
        for (i, bi) in b.iter().enumerate() {
            nc[i + m] ^= gmul(coef, *bi);
        }
        if 2 * l <= n {
            b = c;
            l = n + 1 - l;
            bb = d;
            m = 1;
        } else {
            m += 1;
        }
        c = nc;
    }
    if l > RS_P / 2 {
        return None;
    }

    let pos: Vec<usize> = (0..RS_N)
        .filter(|d| peval(&c, gpow2(-(*d as i32))) == 0)
        .collect();
    if pos.len() != l {
        return None;
    }

    let mut a: Vec<Vec<u8>> = (0..l)
        .map(|j| {
            let mut row: Vec<u8> = pos.iter().map(|d| gpow2((j * d) as i32)).collect();
            row.push(s[j]);
            row
        })
        .collect();
    for col in 0..l {
        let piv = (col..l).find(|r| a[*r][col] != 0)?;
        a.swap(col, piv);
        let inv = ginv(a[col][col]);
        for v in a[col].iter_mut() {
            *v = gmul(*v, inv);
        }
        for r in 0..l {
            if r != col && a[r][col] != 0 {
                let f = a[r][col];
                let pr = a[col].clone();
                for (v, p) in a[r].iter_mut().zip(pr) {
                    *v ^= gmul(f, p);
                }
            }
        }
    }
    for (k, d) in pos.iter().enumerate() {
        r[*d] ^= a[k][l];
    }
    if (0..RS_P).any(|j| peval(&r, gpow2(j as i32)) != 0) {
        return None;
    }
    Some(r[RS_P..].to_vec())
}
