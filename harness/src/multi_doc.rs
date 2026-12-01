use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use kehosu::analysis::{embed_bits, read_carriers};
use kehosu::*;

use crate::common::*;
use crate::decoders::*;
use crate::reed_solomon::*;

pub(crate) fn body_of(name: &str, text: &str) -> String {
    if llm_mode() {
        return text.to_string();
    }
    let (start, end): (&str, Option<&str>) = match name {
        "austen" => (
            "It is a truth universally acknowledged",
            Some("CHISWICK PRESS"),
        ),
        "darwin" => ("When on board H.M.S.", Some("\nINDEX.\n")),
        _ => ("FEDERALIST No. 1", None),
    };
    let s = text.find(start).expect("body start marker");
    let e = match end {
        Some(m) => text.rfind(m).filter(|e| *e > s).unwrap_or(text.len()),
        None => text.len(),
    };
    text[s..e].to_string()
}

pub(crate) fn body_corpora() -> &'static Vec<(String, Vec<String>)> {
    static C: OnceLock<Vec<(String, Vec<String>)>> = OnceLock::new();
    C.get_or_init(|| {
        corpus_paths()
            .iter()
            .map(|p| {
                let name = p.file_stem().unwrap().to_string_lossy().to_string();
                let text = fs::read_to_string(p).unwrap();
                (name.clone(), keep(&body_of(&name, &text)))
            })
            .collect()
    })
}

pub(crate) fn body_all() -> &'static Vec<String> {
    static C: OnceLock<Vec<String>> = OnceLock::new();
    C.get_or_init(|| body_corpora().iter().flat_map(|(_, k)| k.clone()).collect())
}

pub(crate) fn doc_in(spans: &[String], skip: usize, want: usize) -> String {
    let mut doc = String::new();
    for s in &spans[skip..] {
        if letters(&doc) >= want {
            break;
        }
        doc.push_str(s);
        doc.push(' ');
    }
    doc.trim_end().to_string()
}

pub(crate) struct Doc {
    pub id: usize,
    pub corpus: String,
    pub key: [u8; 32],
    pub lib: String,
    pub rs: String,
}

pub(crate) fn docs() -> &'static Vec<Doc> {
    static D: OnceLock<Vec<Doc>> = OnceLock::new();
    D.get_or_init(|| {
        let mut rng = Rng(0x0DDC0FFEE);
        let keys: Vec<[u8; 32]> = (0..8)
            .map(|_| std::array::from_fn(|_| rng.next() as u8))
            .collect();
        let mut out = Vec::new();
        if llm_mode() {
            for (name, spans) in body_corpora() {
                let id = out.len();
                let plain = doc_in(spans, 0, 4000);
                let key = keys[id % 8];
                let lib = marked(&key, &plain);
                let rs = rs_embed(&key, &plain).expect("RS embed of a story document");
                out.push(Doc {
                    id,
                    corpus: name.clone(),
                    key,
                    lib,
                    rs,
                });
            }
            return out;
        }
        for ((name, spans), n) in body_corpora().iter().zip([14usize, 13, 13]) {
            let usable = spans.len() - 60;
            for j in 0..n {
                let id = out.len();
                let plain = doc_in(spans, j * usable / n, 4000);
                let key = keys[id % 8];
                let lib = marked(&key, &plain);
                let rs = rs_embed(&key, &plain).expect("RS embed of a 4000-letter doc");
                out.push(Doc {
                    id,
                    corpus: name.clone(),
                    key,
                    lib,
                    rs,
                });
            }
        }
        out
    })
}

pub(crate) fn par_docs<T: Send>(f: impl Fn(&Doc) -> T + Sync) -> Vec<T> {
    let ds = docs();
    let results: Mutex<Vec<Option<T>>> = Mutex::new((0..ds.len()).map(|_| None).collect());
    let next = Mutex::new(0usize);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let i = {
                        let mut n = next.lock().unwrap();
                        let i = *n;
                        *n += 1;
                        i
                    };
                    if i >= ds.len() {
                        break;
                    }
                    let r = f(&ds[i]);
                    results.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    results
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|r| r.unwrap())
        .collect()
}

pub(crate) fn seed(doc: usize, cell: &str, t: usize) -> Rng {
    let mut h = 0xcbf29ce484222325u64 ^ (doc as u64).wrapping_mul(0x9E3779B97F4A7C15);
    for b in cell.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    h ^= (t as u64).wrapping_mul(0xD6E8FEB86659FD93);
    Rng(h | 1)
}

pub(crate) fn marked_of(d: &Doc, dec: Dec) -> &str {
    if dec == Dec::Rs { &d.rs } else { &d.lib }
}

pub(crate) fn line(
    f: &mut fs::File,
    table: &str,
    dec: &str,
    row: &str,
    col: &str,
    k: usize,
    n: usize,
) {
    let (lo, hi) = wilson(k, n);
    writeln!(
        f,
        "{table},{dec},{row},{col},{k},{n},{:.3},{lo:.3},{hi:.3}",
        k as f64 / n as f64
    )
    .unwrap();
}

pub(crate) fn header(f: &mut fs::File) {
    writeln!(
        f,
        "table,decoder,row,col,successes,trials,rate,wilson_lo,wilson_hi"
    )
    .unwrap();
}

pub(crate) fn documents(dir: &str) {
    let mut f = out(dir, "documents_check.csv");
    writeln!(f, "check,value,total").unwrap();
    let (mut same, mut n) = (0, 0);
    for d in docs() {
        let plain = skeleton(&d.lib);
        for want in [200, 320, 1000] {
            let mut rng = seed(d.id, "val", want);
            let chars: Vec<char> = plain.chars().collect();
            let e = excerpt(&chars, want, &mut rng);
            let lib = embed(&d.key, PID, UID, &e).ok();
            let ours = embed_bits(&d.key, &bits_of(&seal(&d.key, PID, UID)), &e).ok();
            n += 1;
            same += usize::from(lib == ours);
        }
    }
    writeln!(f, "embed_equivalence,{same},{n}").unwrap();
    let mut rng = Rng(77);
    let (mut ok, mut tot, mut fail4, mut mis4) = (0, 0, 0, 0);
    for t in 0..20000 {
        let msg: Vec<u8> = (0..RS_K).map(|_| rng.next() as u8).collect();
        let mut cw = rs_encode(&msg);
        let e = t % 5;
        let mut ps: Vec<usize> = (0..RS_N).collect();
        rng.shuffle(&mut ps);
        for p in &ps[..e] {
            cw[*p] ^= 1 + (rng.next() % 255) as u8;
        }
        let r = rs_decode(&cw);
        if e <= 3 {
            tot += 1;
            ok += usize::from(r.as_deref() == Some(&msg[..]));
        } else if r.is_none() {
            fail4 += 1;
        } else if r.as_deref() != Some(&msg[..]) {
            mis4 += 1;
        }
    }
    let four = 20000 - tot;
    writeln!(f, "rs_le3_corrected,{ok},{tot}").unwrap();
    writeln!(f, "rs_4_errors_refused,{fail4},{four}").unwrap();
    writeln!(f, "rs_4_errors_miscorrected,{mis4},{four}").unwrap();
    let ex: Vec<bool> = docs()
        .iter()
        .map(|d| {
            decodes(Dec::Lib, &d.key, &d.lib)
                && decodes(Dec::Ransac, &d.key, &d.lib)
                && decodes(Dec::Rs, &d.key, &d.rs)
        })
        .collect();
    writeln!(
        f,
        "clean_documents_all_decoders,{},{}",
        ex.iter().filter(|b| **b).count(),
        ex.len()
    )
    .unwrap();
    let mut c = out(dir, "documents_corpora.csv");
    writeln!(c, "corpus,body_spans,mean_letters_per_span").unwrap();
    for (name, spans) in body_corpora() {
        let l: usize = spans.iter().map(|s| letters(s)).sum();
        writeln!(
            c,
            "{name},{},{:.1}",
            spans.len(),
            l as f64 / spans.len() as f64
        )
        .unwrap();
    }
    let mut g = out(dir, "documents.csv");
    writeln!(g, "doc_id,corpus,letters,sentences").unwrap();
    for d in docs() {
        writeln!(
            g,
            "{},{},{},{}",
            d.id,
            d.corpus,
            letters(&d.lib),
            sentences(&d.lib).len()
        )
        .unwrap();
    }
}

pub(crate) fn threshold(dir: &str) {
    let rows = par_docs(|d| {
        let mut rows = Vec::new();
        for dec in [Dec::Lib, Dec::Ransac, Dec::Rs] {
            let chars: Vec<char> = marked_of(d, dec).chars().collect();
            let (lo, hi) = if dec == Dec::Rs {
                (180, 420)
            } else {
                (110, 260)
            };
            for want in (lo..=hi).step_by(10) {
                for t in 0..4 {
                    let mut rng = seed(d.id, "thr", want * 10 + t);
                    let e = excerpt(&chars, want, &mut rng);
                    rows.push(format!(
                        "{},{},{},{},{},0,0,{},{}",
                        dec.name(),
                        d.id,
                        letters(&e),
                        e.chars().count(),
                        stable_carrier_count(&e),
                        u8::from(decodes(dec, &d.key, &e)),
                        u8::from(decodes(dec, &d.key, &e))
                    ));
                }
            }
        }
        let all = sentences(&d.lib);
        for t in 0..80 {
            let mut rng = seed(d.id, "sel", t);
            let count = 1 + rng.below(3);
            let mut pool = all.clone();
            rng.shuffle(&mut pool);
            let q = pool[..count].join(" ");
            rows.push(format!(
                "sentences (shipped),{},{},{},{},0,0,{},{}",
                d.id,
                letters(&q),
                q.chars().count(),
                stable_carrier_count(&q),
                u8::from(recovers(&d.key, &q)),
                u8::from(recovers(&d.key, &q))
            ));
        }
        rows
    });
    let mut f = out(dir, "threshold_trials.csv");
    writeln!(
        f,
        "arm,sentences,letters,chars,carriers,read_carriers,read_distinct,success,replica_success"
    )
    .unwrap();
    for r in rows.into_iter().flatten() {
        writeln!(f, "{r}").unwrap();
    }
}

pub(crate) type Mut = (&'static str, &'static str, fn(&str, &mut Rng) -> String);

pub(crate) const REGIME_ROWS: [Mut; 9] = [
    ("untouched", "", |e, _| e.to_string()),
    ("cut into F=2", "", |e, r| fragment(e, 2, false, r)),
    ("cut into F=4", "", |e, r| fragment(e, 4, false, r)),
    ("cut into F=8", "", |e, r| fragment(e, 8, false, r)),
    ("1 scattered substitution", "", |e, r| {
        rewrite(e, 1, false, r)
    }),
    ("2 scattered substitutions", "", |e, r| {
        rewrite(e, 2, false, r)
    }),
    ("4 scattered substitutions", "", |e, r| {
        rewrite(e, 4, false, r)
    }),
    ("one run of 10 characters", "", |e, r| {
        rewrite(e, 10, true, r)
    }),
    ("one run of 50 characters", "", |e, r| {
        rewrite(e, 50, true, r)
    }),
];

pub(crate) fn regime(dir: &str) {
    let lens = [155usize, 195, 230, 320, 400, 530];
    let per = 16;
    let counts = par_docs(|d| {
        let mut c: HashMap<(Dec, usize, usize), (usize, usize)> = HashMap::new();
        for dec in [Dec::Lib, Dec::Ransac, Dec::Rs] {
            let chars: Vec<char> = marked_of(d, dec).chars().collect();
            for &l in &lens {
                for (ri, (_, _, m)) in REGIME_ROWS.iter().enumerate() {
                    for t in 0..per {
                        let mut rng = seed(d.id, "regime", (l * 100 + ri) * 1000 + t);
                        let e = excerpt(&chars, l, &mut rng);
                        let s = m(&e, &mut rng);
                        let ok = decodes(dec, &d.key, &s);
                        let x = c.entry((dec, l, ri)).or_default();
                        x.0 += usize::from(ok);
                        x.1 += 1;
                    }
                }
            }
        }
        c
    });
    let mut f = out(dir, "regime.csv");
    header(&mut f);
    for dec in [Dec::Lib, Dec::Ransac, Dec::Rs] {
        for &l in &lens {
            for (ri, (name, _, _)) in REGIME_ROWS.iter().enumerate() {
                let (k, n) = counts
                    .iter()
                    .map(|c| c[&(dec, l, ri)])
                    .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
                line(&mut f, "regime40", dec.name(), name, &l.to_string(), k, n);
            }
        }
    }
}

pub(crate) fn erasure(dir: &str) {
    let rates = [0.0, 0.30, 0.40, 0.45, 0.50, 0.55, 0.60];
    let per = 16;
    let res = par_docs(|d| {
        let chars: Vec<char> = d.lib.chars().collect();
        let mut c = vec![(0usize, 0usize, 0usize, 0usize); rates.len()];
        for (ri, p) in rates.iter().enumerate() {
            for t in 0..per {
                let mut rng = seed(d.id, "erase", ri * 1000 + t);
                let e = excerpt(&chars, 320, &mut rng);
                let read = read_carriers(&d.key, &e);
                let mut idx: Vec<usize> = (0..read.len()).collect();
                rng.shuffle(&mut idx);
                let n_erase = (p * read.len() as f64).round() as usize;
                let mut keep = vec![true; read.len()];
                for i in &idx[..n_erase] {
                    keep[*i] = false;
                }
                c[ri].0 += usize::from(replica_decode(&d.key, &read, &keep));
                c[ri].1 += 1;
                c[ri].2 += distinct_read(&read, &keep);
                if *p == 0.0 {
                    c[ri].3 +=
                        usize::from(replica_decode(&d.key, &read, &keep) != recovers(&d.key, &e));
                }
            }
        }
        c
    });
    let mut f = out(dir, "erasure.csv");
    writeln!(
        f,
        "rate,successes,trials,rate_ok,wilson_lo,wilson_hi,mean_distinct_left,replica_mismatch_at_0"
    )
    .unwrap();
    for (ri, p) in rates.iter().enumerate() {
        let (k, n, dsum, mm) = res.iter().map(|c| c[ri]).fold((0, 0, 0, 0), |a, b| {
            (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3)
        });
        let (lo, hi) = wilson(k, n);
        writeln!(
            f,
            "{p:.2},{k},{n},{:.3},{lo:.3},{hi:.3},{:.1},{mm}",
            k as f64 / n as f64,
            dsum as f64 / n as f64
        )
        .unwrap();
    }
}

pub(crate) fn edits(dir: &str) {
    let kinds: [(&str, Attack); 3] = [
        ("substituted", rewrite),
        ("deleted", delete),
        ("inserted", insert),
    ];
    let budgets = [100usize, 150, 200, 250, 300];
    let per = 8;
    let res = par_docs(|d| {
        let mut c: HashMap<(usize, usize, Dec), usize> = HashMap::new();
        for (ki, (kname, attack)) in kinds.iter().enumerate() {
            for (bi, b) in budgets.iter().enumerate() {
                for t in 0..per {
                    let mut rng = seed(d.id, kname, bi * 1000 + t);
                    let s = attack(&d.lib, *b, false, &mut rng);
                    for dec in [Dec::Lib, Dec::Ransac] {
                        *c.entry((ki, bi, dec)).or_default() +=
                            usize::from(decodes(dec, &d.key, &s));
                    }
                }
            }
        }
        c
    });
    let mut f = out(dir, "edits.csv");
    header(&mut f);
    for dec in [Dec::Lib, Dec::Ransac] {
        for (ki, (kname, _)) in kinds.iter().enumerate() {
            for (bi, b) in budgets.iter().enumerate() {
                let k: usize = res.iter().map(|c| c[&(ki, bi, dec)]).sum();
                line(
                    &mut f,
                    "edits40",
                    dec.name(),
                    &format!("{kname} singly"),
                    &b.to_string(),
                    k,
                    per * 40,
                );
            }
        }
    }
}

pub(crate) fn interleave(dir: &str) {
    let unmarked = body_all();
    let cases: [(usize, usize, bool); 6] = [
        (2, 0, false),
        (4, 1, false),
        (8, 1, false),
        (8, 2, false),
        (2, 0, true),
        (4, 0, true),
    ];
    let per = 8;
    let res = par_docs(|d| {
        let all = sentences(&d.lib);
        let mut c: HashMap<(usize, Dec), usize> = HashMap::new();
        for (ci, (k, u, comment)) in cases.iter().enumerate() {
            for t in 0..per {
                let mut rng = seed(d.id, "foreign", ci * 1000 + t);
                let start = rng.below(all.len() - k);
                let mut parts: Vec<String> = all[start..start + k].to_vec();
                for _ in 0..*u {
                    let at = rng.below(parts.len() + 1);
                    parts.insert(at, unmarked[rng.below(unmarked.len())].clone());
                }
                let mut s = parts.join(" ");
                if *comment {
                    s = format!(
                        "Someone posted this today and I cannot stop thinking about it. {s}"
                    );
                }
                for dec in [Dec::Lib, Dec::Ransac] {
                    *c.entry((ci, dec)).or_default() += usize::from(decodes(dec, &d.key, &s));
                }
            }
        }
        c
    });
    let mut f = out(dir, "interleave.csv");
    header(&mut f);
    for dec in [Dec::Lib, Dec::Ransac] {
        for (ci, (k, u, comment)) in cases.iter().enumerate() {
            let hits: usize = res.iter().map(|c| c[&(ci, dec)]).sum();
            let col = if *comment {
                "+51-letter comment".to_string()
            } else {
                format!("+{u} unmarked")
            };
            line(
                &mut f,
                "foreign40",
                dec.name(),
                &format!("{k} marked sentences"),
                &col,
                hits,
                per * 40,
            );
        }
    }
}

pub(crate) fn false_accepts(dir: &str) {
    let all = body_all();
    let mut f = out(dir, "false_accepts.csv");
    writeln!(f, "kind,label,metric,value").unwrap();
    for (label, mixed, n) in [("pure_latin", false, 450usize), ("mixed_script", true, 844)] {
        let mut rng = Rng(if mixed { 31 } else { 30 });
        let (mut acc_lib, mut acc_r, mut q_lib, mut q_r, mut qmax_r, mut q_pre) =
            (0, 0, 0, 0, 0, 0);
        let mut rng_key = Rng(0xFA15E);
        for _ in 0..n {
            let key: [u8; 32] = std::array::from_fn(|_| rng_key.next() as u8);
            let mut s = sample(all, 2, &mut rng);
            if mixed {
                s = mixed_script(&s, &mut rng);
            }
            let (r1, q1) = extract_queries(&key, &s);
            let (r2, q2) = ransac_extract(&key, &s);
            acc_lib += usize::from(r1.is_ok());
            acc_r += usize::from(r2.is_some());
            q_lib += q1;
            q_r += q2;
            qmax_r = qmax_r.max(q2);

            let any_non_latin = read_carriers(&key, &s)
                .iter()
                .any(|(_, b)| *b == Some(true));
            q_pre += if any_non_latin { q1 } else { 0 };
        }
        writeln!(f, "false_accept,{label},samples,{n}").unwrap();
        writeln!(f, "false_accept,{label},accepts_library,{acc_lib}").unwrap();
        writeln!(f, "false_accept,{label},tag_checks_library,{q_lib}").unwrap();
        writeln!(f, "false_accept,{label},tag_checks_predecode,{q_pre}").unwrap();
        writeln!(f, "false_accept,{label},accepts_ransac,{acc_r}").unwrap();
        writeln!(f, "false_accept,{label},tag_checks_ransac,{q_r}").unwrap();
        writeln!(f, "false_accept,{label},max_tag_checks_ransac,{qmax_r}").unwrap();
    }

    let fired: usize = par_docs(|d| {
        let chars: Vec<char> = d.lib.chars().collect();
        (0..200)
            .filter(|t| {
                let mut rng = seed(d.id, "fire", *t);
                let e = excerpt(&chars, 150 + rng.below(200), &mut rng);
                !read_carriers(&d.key, &e)
                    .iter()
                    .any(|(_, b)| *b == Some(true))
            })
            .count()
    })
    .iter()
    .sum();
    writeln!(f, "predecode_refusal,,fired,{fired}").unwrap();
    writeln!(f, "predecode_refusal,,total,8000").unwrap();

    let qs: Vec<(usize, usize, usize)> = par_docs(|d| {
        let chars: Vec<char> = d.lib.chars().collect();
        let (mut tot, mut mx, mut n) = (0, 0, 0);
        for t in 0..32 {
            let mut rng = seed(d.id, "q", t);
            let e = excerpt(&chars, 320, &mut rng);
            let s = rewrite(&e, 1, false, &mut rng);
            let q = ransac_extract(&d.key, &s).1;
            tot += q;
            mx = mx.max(q);
            n += 1;
        }
        (tot, mx, n)
    });
    let (tot, mx, n) = qs
        .iter()
        .fold((0, 0, 0), |a, b| (a.0 + b.0, a.1.max(b.1), a.2 + b.2));
    writeln!(f, "substitution,one_substitution,samples,{n}").unwrap();
    writeln!(f, "substitution,one_substitution,tag_checks_ransac,{tot}").unwrap();
    writeln!(
        f,
        "substitution,one_substitution,max_tag_checks_ransac,{mx}"
    )
    .unwrap();
}

pub(crate) fn whitespace(dir: &str) {
    let wraps: [Wrap; 4] = [
        ("bare", |s| s.to_string()),
        ("newline before", |s| format!("\n{s}")),
        ("newline after", |s| format!("{s}\n")),
        ("two spaces both ends", |s| format!("  {s}  ")),
    ];
    let res = par_docs(|d| {
        let chars: Vec<char> = d.lib.chars().collect();
        let mut c = vec![(0usize, 0usize); wraps.len()];
        for t in 0..16 {
            let mut rng = seed(d.id, "trim", t);
            let start = rng.below(chars.len() - 240);
            let s: String = chars[start..start + 240].iter().collect();
            for (wi, (_, w)) in wraps.iter().enumerate() {
                let x = w(&s);
                c[wi].0 += usize::from(recovers(&d.key, &x));
                c[wi].1 += usize::from(recovers(&d.key, x.trim()));
            }
        }
        c
    });
    let mut f = out(dir, "whitespace.csv");
    header(&mut f);
    for (wi, (name, _)) in wraps.iter().enumerate() {
        let (a, b) = res
            .iter()
            .map(|c| c[wi])
            .fold((0, 0), |x, y| (x.0 + y.0, x.1 + y.1));
        line(&mut f, "trim40", "shipped", name, "240 chars", a, 640);
        line(
            &mut f,
            "trim40",
            "shipped + trim",
            name,
            "240 chars",
            b,
            640,
        );
    }
}

pub(crate) fn reordering(dir: &str) {
    let all = body_all();
    let mut f = out(dir, "reordering.csv");
    writeln!(
        f,
        "design,col,markable,permutable,changed,lost,gained,rate,wilson_lo,wilson_hi"
    )
    .unwrap();
    let key = REPORT_KEY;

    for want in [160usize, 175, 190, 205, 220, 300] {
        let (mut markable, mut permutable, mut changed, mut lost, mut gained) = (0, 0, 0, 0, 0);
        for d in 0..300 {
            let mut doc = String::new();
            for s in all.iter().cycle().skip(d * 7) {
                if letters(&doc) >= want {
                    break;
                }
                doc.push_str(s);
                doc.push(' ');
            }
            let Ok(hidden) = embed(&key, PID, UID, doc.trim_end()) else {
                continue;
            };
            markable += 1;
            let parts = sentences(&hidden);
            if parts.len() < 2 {
                continue;
            }
            permutable += 1;
            let mut rng = Rng(0xC0FFEE + d as u64);
            let mut sh = parts.clone();
            while sh == parts {
                rng.shuffle(&mut sh);
            }
            let (a, b) = (recovers(&key, &hidden), recovers(&key, &sh.join(" ")));
            if a != b {
                changed += 1;
                if b { gained += 1 } else { lost += 1 }
            }
        }
        let (lo, hi) = wilson(changed, permutable);
        writeln!(f, "consecutive,{want},{markable},{permutable},{changed},{lost},{gained},{:.4},{lo:.4},{hi:.4}", changed as f64 / permutable.max(1) as f64).unwrap();
    }

    let short: Vec<&String> = all.iter().filter(|s| letters(s) <= 90).collect();
    for k in [3usize, 4, 5] {
        let mut rng = Rng(0x5E7 + k as u64);
        let (mut markable, mut changed, mut lost, mut gained, mut tried) = (0, 0, 0, 0, 0);
        while markable < 1000 && tried < 200_000 {
            tried += 1;
            let pick: Vec<&String> = (0..k).map(|_| short[rng.below(short.len())]).collect();
            let doc = pick
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if !(160..=230).contains(&letters(&doc)) {
                continue;
            }
            let Ok(hidden) = embed(&key, PID, UID, &doc) else {
                continue;
            };
            let parts = sentences(&hidden);
            if parts.len() != k {
                continue;
            }
            markable += 1;
            let mut sh = parts.clone();
            while sh == parts {
                rng.shuffle(&mut sh);
            }
            let (a, b) = (recovers(&key, &hidden), recovers(&key, &sh.join(" ")));
            if a != b {
                changed += 1;
                if b { gained += 1 } else { lost += 1 }
            }
        }
        let (lo, hi) = wilson(changed, markable);
        writeln!(f, "{k} chosen sentences (160-230 letters),{k},{markable},{markable},{changed},{lost},{gained},{:.4},{lo:.4},{hi:.4}", changed as f64 / markable.max(1) as f64).unwrap();
    }
}

pub(crate) fn rs_smear(dir: &str) {
    let mut rng = Rng(0x5EA7);
    let k = RS_N * 8;
    let mut hist = [0usize; 16];
    let mut unaffected = 0;
    let trials = 5000;
    for _ in 0..trials {
        let payload: Vec<bool> = (0..k).map(|_| rng.next() & 1 == 1).collect();
        let base = rng.next() as usize;
        let mut eqs: Vec<(usize, bool)> = (0..k + 4)
            .map(|i| (base + i, fountain_encode(&payload, base + i)))
            .collect();
        rng.shuffle(&mut eqs);
        let Some(clean) = fountain_decode(&eqs, k) else {
            continue;
        };
        assert_eq!(clean, payload);
        let j = rng.below(eqs.len());
        eqs[j].1 = !eqs[j].1;
        let Some(x) = fountain_decode(&eqs, k) else {
            continue;
        };
        let a = to_bytes(&x);
        let b = to_bytes(&payload);
        let bad = a.iter().zip(&b).filter(|(p, q)| p != q).count();
        if bad == 0 {
            unaffected += 1;
        }
        hist[bad] += 1;
    }
    let mut f = out(dir, "rs_smear.csv");
    let within: usize = hist[1..=3].iter().sum();
    writeln!(f, "kind,key,value").unwrap();
    writeln!(f, "summary,trials,{trials}").unwrap();
    writeln!(f, "summary,unaffected,{unaffected}").unwrap();
    writeln!(f, "summary,correctable_1_to_3,{within}").unwrap();
    writeln!(
        f,
        "summary,uncorrectable_ge4,{}",
        trials - unaffected - within
    )
    .unwrap();
    for (bad, count) in hist.iter().enumerate() {
        writeln!(f, "histogram,{bad},{count}").unwrap();
    }
}
