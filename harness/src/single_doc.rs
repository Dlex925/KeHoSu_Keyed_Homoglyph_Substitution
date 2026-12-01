use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;

use kehosu::analysis::read_carriers;
use kehosu::*;

use crate::common::*;

pub(crate) fn rates_one_doc(dir: &str) {
    let key = REPORT_KEY;
    let mut f = out(dir, "rates_one_doc.csv");
    writeln!(f, "table,row,col,successes,trials,rate,wilson_lo,wilson_hi").unwrap();
    let hidden = marked(&key, &document(4000));
    let chars: Vec<char> = hidden.chars().collect();
    let all = sentences(&hidden);
    eprintln!(
        "doc: {} letters, {} chars, {} sentences",
        letters(&hidden),
        chars.len(),
        all.len()
    );

    for count in [2, 3, 4, 5] {
        let c = hits(TRIALS, |rng| {
            let start = rng.below(all.len() - count);
            (all[start..start + count].join(" "), key)
        });
        let s = hits(TRIALS, |rng| {
            let mut picked = all.clone();
            rng.shuffle(&mut picked);
            (picked[..count].join(" "), key)
        });
        rate_line(
            &mut f,
            "contiguity",
            "scattered",
            &count.to_string(),
            s,
            TRIALS,
        );
        rate_line(
            &mut f,
            "contiguity",
            "contiguous",
            &count.to_string(),
            c,
            TRIALS,
        );
    }

    let p = hits(TRIALS, |rng| {
        let mut parts = all.clone();
        rng.shuffle(&mut parts);
        (parts.join(" "), key)
    });
    rate_line(&mut f, "perm4000", "permuted", "4000", p, TRIALS);

    let half: String = chars[..chars.len() / 2].iter().collect();
    for fcount in [1, 2, 4, 8, 16] {
        let b = hits(TRIALS, |rng| (fragment(&half, fcount, true, rng), key));
        let i = hits(TRIALS, |rng| (fragment(&half, fcount, false, rng), key));
        rate_line(
            &mut f,
            "frag",
            "cuts_bounds",
            &fcount.to_string(),
            b,
            TRIALS,
        );
        rate_line(
            &mut f,
            "frag",
            "cuts_inside",
            &fcount.to_string(),
            i,
            TRIALS,
        );
    }

    let edit: [(&str, Attack); 4] = [
        ("substituted", rewrite),
        ("deleted", delete),
        ("inserted", insert),
        ("recased", recase),
    ];
    for (name, attack) in edit {
        for n in [25, 100, 150, 200, 250, 300, 400, 1600] {
            let h = hits(TRIALS, |rng| (attack(&hidden, n, false, rng), key));
            rate_line(&mut f, "edits", name, &n.to_string(), h, TRIALS);
        }
        for n in [100, 200, 400, 1600, 4000] {
            let h = hits(TRIALS, |rng| (attack(&hidden, n, true, rng), key));
            rate_line(
                &mut f,
                "edits",
                &format!("{name}_run"),
                &n.to_string(),
                h,
                TRIALS,
            );
        }
    }

    let plain_digits: Vec<u32> = (0..PAYLOAD * 8)
        .map(|i| u32::from(i.is_multiple_of(3)))
        .collect();
    let prior = embed_digits(&document(4000), &plain_digits).unwrap();
    let prior_reads = |t: &str| {
        matches!(extract_digits(t),
                 Ok(d) if d.len() >= plain_digits.len() && d[..plain_digits.len()] == plain_digits[..])
    };
    let carriers_of = |t: &str| -> Vec<usize> {
        t.chars()
            .enumerate()
            .filter(|(_, c)| row_of(*c).is_some())
            .map(|(i, _)| i)
            .collect()
    };
    let drop_carrier = |t: &str, pick: usize| {
        let mut cs: Vec<char> = t.chars().collect();
        cs.remove(pick);
        cs.into_iter().collect::<String>()
    };
    let attacks: Vec<NamedAttack> = vec![
        ("clean", Box::new(|t: &str, _: &mut Rng| t.to_string())),
        (
            "deleted_anywhere",
            Box::new(move |t: &str, rng: &mut Rng| {
                let at = carriers_of(t);
                drop_carrier(t, at[rng.below(at.len())])
            }),
        ),
        (
            "deleted_first_k",
            Box::new(move |t: &str, rng: &mut Rng| {
                let at = carriers_of(t);
                drop_carrier(t, at[rng.below((PAYLOAD * 8).min(at.len()))])
            }),
        ),
        (
            "reordered",
            Box::new(|t: &str, rng: &mut Rng| {
                let mut parts = sentences(t);
                rng.shuffle(&mut parts);
                parts.join(" ")
            }),
        ),
    ];
    for (name, attack) in &attacks {
        let count = |text: &str, read: &dyn Fn(&str) -> bool| {
            let mut rng = Rng(0x5EED);
            (0..TRIALS)
                .filter(|_| read(&attack(text, &mut rng)))
                .count()
        };
        rate_line(
            &mut f,
            "baseline",
            name,
            "positional",
            count(&prior, &prior_reads),
            TRIALS,
        );
        rate_line(
            &mut f,
            "baseline",
            name,
            "kehosu",
            count(&hidden, &|t: &str| recovers(&key, t)),
            TRIALS,
        );
    }
}

pub(crate) fn threshold_one_doc(dir: &str) {
    let key = REPORT_KEY;
    let hidden = marked(&key, &document(4000));
    let chars: Vec<char> = hidden.chars().collect();
    let all = sentences(&hidden);
    let mut f = out(dir, "threshold_one_doc_trials.csv");
    writeln!(
        f,
        "arm,sentences,letters,chars,carriers,read_carriers,read_distinct,success,replica_success"
    )
    .unwrap();
    let mut mismatches = 0;
    let mut row = |f: &mut fs::File, arm: &str, n: usize, quote: &str| {
        let read = read_carriers(&key, quote);
        let keep = vec![true; read.len()];
        let real = recovers(&key, quote);
        let sim = replica_decode(&key, &read, &keep);
        mismatches += usize::from(real != sim);
        writeln!(
            f,
            "{arm},{n},{},{},{},{},{},{},{}",
            letters(quote),
            quote.chars().count(),
            stable_carrier_count(quote),
            read.iter().filter(|(_, b)| b.is_some()).count(),
            distinct_read(&read, &keep),
            u8::from(real),
            u8::from(sim)
        )
        .unwrap();
    };
    let mut rng = Rng(5);
    for _ in 0..3000 {
        let count = 1 + rng.below(3);
        let mut pool = all.clone();
        rng.shuffle(&mut pool);
        row(&mut f, "scattered", count, &pool[..count].join(" "));
        let start = rng.below(all.len() - count);
        row(
            &mut f,
            "contiguous",
            count,
            &all[start..start + count].join(" "),
        );
    }
    let mut rng = Rng(6);
    for want in (100..=260).step_by(5) {
        for _ in 0..100 {
            row(&mut f, "char_excerpt", 0, &excerpt(&chars, want, &mut rng));
        }
    }
    eprintln!("replica/extract disagreements: {mismatches}");
    fs::write(
        Path::new(dir).join("threshold_one_doc_replica_check.csv"),
        format!("check,disagreements\nreplica_vs_extract,{mismatches}\n"),
    )
    .unwrap();
}

pub(crate) fn regime_one_doc(dir: &str) {
    let key = REPORT_KEY;
    let hidden = marked(&key, &document(4000));
    let chars: Vec<char> = hidden.chars().collect();
    let mut f = out(dir, "regime_one_doc.csv");
    writeln!(f, "table,row,col,successes,trials,rate,wilson_lo,wilson_hi").unwrap();
    for want in [155, 195, 230, 320] {
        let t = format!("regime_{want}");
        for fc in [1, 2, 4, 8, 16] {
            let h = hits(TRIALS, |rng| {
                let e = excerpt(&chars, want, rng);
                (fragment(&e, fc, false, rng), key)
            });
            rate_line(&mut f, &t, "cuts_f", &fc.to_string(), h, TRIALS);
        }
        for n in [0, 1, 2, 4, 8, 16] {
            let h = hits(TRIALS, |rng| {
                let e = excerpt(&chars, want, rng);
                (rewrite(&e, n, false, rng), key)
            });
            rate_line(&mut f, &t, "scattered", &n.to_string(), h, TRIALS);
        }
        for n in [10, 25, 50, 100] {
            let h = hits(TRIALS, |rng| {
                let e = excerpt(&chars, want, rng);
                (rewrite(&e, n, true, rng), key)
            });
            rate_line(&mut f, &t, "run_substitution", &n.to_string(), h, TRIALS);
        }
    }

    let len = chars.len();
    for remain in [800, 600, 450, 350, 300, 250, 200] {
        let h = hits(TRIALS, |rng| {
            (rewrite(&hidden, len - remain, true, rng), key)
        });
        rate_line(
            &mut f,
            "doc4000_long_run",
            "untouched_chars",
            &remain.to_string(),
            h,
            TRIALS,
        );
    }
}

pub(crate) fn erasure_one_doc(dir: &str) {
    let key = REPORT_KEY;
    let hidden = marked(&key, &document(4000));
    let chars: Vec<char> = hidden.chars().collect();
    let mut f = out(dir, "erasure_one_doc.csv");
    writeln!(
        f,
        "method,letters,rate,successes,trials,success_rate,wilson_lo,wilson_hi,mean_read_distinct,replica_mismatch"
    )
    .unwrap();
    let rates: Vec<f64> = (0..=14).map(|i| i as f64 * 0.05).collect();
    for want in [320, 640, 4000] {
        for &p in &rates {
            let mut rng = Rng(0xE5A + want as u64);
            let (mut ok, mut distinct, mut mism) = (0, 0, 0);
            for _ in 0..TRIALS {
                let text = if want >= 4000 {
                    hidden.clone()
                } else {
                    excerpt(&chars, want, &mut rng)
                };
                let read = read_carriers(&key, &text);
                if p == 0.0 {
                    mism += usize::from(
                        replica_decode(&key, &read, &vec![true; read.len()])
                            != recovers(&key, &text),
                    );
                }
                let mut idx: Vec<usize> = (0..read.len()).collect();
                rng.shuffle(&mut idx);
                let n_erase = (p * read.len() as f64).round() as usize;
                let mut keep = vec![true; read.len()];
                for i in &idx[..n_erase] {
                    keep[*i] = false;
                }
                distinct += distinct_read(&read, &keep);
                ok += usize::from(replica_decode(&key, &read, &keep));
            }
            let (lo, hi) = wilson(ok, TRIALS);
            writeln!(
                f,
                "replica_any_carrier,{want},{p:.2},{ok},{TRIALS},{:.3},{lo:.3},{hi:.3},{:.1},{mism}",
                ok as f64 / TRIALS as f64,
                distinct as f64 / TRIALS as f64
            )
            .unwrap();
        }

        for &p in &rates {
            let mut rng = Rng(0xE5B + want as u64);
            let (mut ok, mut done, mut mism, mut distinct) = (0, 0, 0, 0);
            for _ in 0..TRIALS {
                let text = if want >= 4000 {
                    hidden.clone()
                } else {
                    excerpt(&chars, want, &mut rng)
                };
                let mut cs: Vec<char> = text.chars().collect();
                let read_total = read_carriers(&key, &text)
                    .iter()
                    .filter(|(_, b)| b.is_some())
                    .count();
                let mut eligible: Vec<usize> = (0..cs.len())
                    .filter(|i| is_stable(cs[*i]) && row_of(cs[*i]).unwrap().2.is_some())
                    .collect();
                let n_erase = (p * read_total as f64).round() as usize;
                if n_erase > eligible.len() {
                    continue;
                }
                rng.shuffle(&mut eligible);
                for i in &eligible[..n_erase] {
                    cs[*i] = row_of(cs[*i]).unwrap().2.unwrap();
                }
                let t: String = cs.into_iter().collect();
                let read = read_carriers(&key, &t);
                let keep = vec![true; read.len()];
                let real = recovers(&key, &t);
                mism += usize::from(real != replica_decode(&key, &read, &keep));
                distinct += distinct_read(&read, &keep);
                ok += usize::from(real);
                done += 1;
            }
            if done == 0 {
                continue;
            }
            let (lo, hi) = wilson(ok, done);
            writeln!(
                f,
                "eligible,{want},{p:.2},{ok},{done},{:.3},{lo:.3},{hi:.3},{:.1},{mism}",
                ok as f64 / done as f64,
                distinct as f64 / done as f64
            )
            .unwrap();
        }
    }
}

pub(crate) fn misindex(dir: &str) {
    let key = REPORT_KEY;
    let hidden = marked(&key, &document(4000));
    let n = hidden.chars().count();
    let original: HashSet<String> = contexts(&hidden).into_iter().collect();
    let mut f = out(dir, "misindex.csv");
    writeln!(
        f,
        "attack,edits,doc_chars,predicted_1-(1-17/n)^k,measured_misindexed_fraction,measured_carriers_lost_fraction,recovery"
    )
    .unwrap();
    let edit: [(&str, Attack); 3] = [
        ("substituted", rewrite),
        ("deleted", delete),
        ("inserted", insert),
    ];
    let l0 = contexts(&hidden).len() as f64;
    for (name, attack) in edit {
        for k in [25, 100, 200, 300, 400] {
            let mut rng = Rng(0x5EED);
            let (mut mis, mut lost, mut ok) = (0.0, 0.0, 0);
            for _ in 0..64 {
                let t = attack(&hidden, k, false, &mut rng);
                let ctx = contexts(&t);
                let bad = ctx.iter().filter(|c| !original.contains(*c)).count();
                mis += bad as f64 / ctx.len() as f64;
                lost += (l0 - (ctx.len() - bad) as f64).max(0.0) / l0;
                ok += usize::from(recovers(&key, &t));
            }
            let pred = 1.0 - (1.0 - WINDOW as f64 / n as f64).powi(k as i32);
            writeln!(
                f,
                "{name},{k},{n},{pred:.3},{:.3},{:.3},{:.3}",
                mis / 64.0,
                lost / 64.0,
                ok as f64 / 64.0
            )
            .unwrap();
        }
    }

    let chars: Vec<char> = hidden.chars().collect();
    let mut rng = Rng(77);
    let (mut dropped, mut cpc) = (0.0, 0.0);
    let m = 2000;
    for _ in 0..m {
        let e = excerpt(&chars, 200, &mut rng);
        let total = stable_carrier_count(&e);
        let read = read_carriers(&key, &e).len();
        dropped += (total - read) as f64;
        cpc += total as f64 / e.chars().count() as f64;
    }
    let mut g = out(dir, "boundary_layer.csv");
    writeln!(g, "scope,metric,value").unwrap();
    writeln!(g, "excerpt_200,draws,{m}").unwrap();
    writeln!(
        g,
        "excerpt_200,mean_carriers_discarded,{:.2}",
        dropped / m as f64
    )
    .unwrap();
    writeln!(
        g,
        "excerpt_200,carriers_per_character,{:.4}",
        cpc / m as f64
    )
    .unwrap();
    writeln!(g, "excerpt_200,alpha_w_half,{:.2}", 0.4956 * 8.5).unwrap();
    writeln!(
        g,
        "excerpt_200,carriers_per_character_8,{:.2}",
        8.0 * cpc / m as f64
    )
    .unwrap();
    writeln!(g, "document_4000,letters,{}", letters(&hidden)).unwrap();
    writeln!(g, "document_4000,characters,{n}").unwrap();
    writeln!(
        g,
        "document_4000,stable_carriers,{}",
        stable_carrier_count(&hidden)
    )
    .unwrap();
}

pub(crate) fn pure_latin(dir: &str) {
    let key = REPORT_KEY;
    let all = corpus();
    let mut rng = Rng(13);
    let (mut decoded, mut accepted) = (0, 0);
    for _ in 0..450 {
        let s = sample(all, 2, &mut rng);
        let (res, q) = extract_queries(&key, &s);
        decoded += usize::from(q > 0);
        accepted += usize::from(res.is_ok());
    }
    let mut f = out(dir, "pure_latin.csv");
    writeln!(f, "samples,full_rank,accepted").unwrap();
    writeln!(f, "450,{decoded},{accepted}").unwrap();
}

pub(crate) fn embed_margin(dir: &str) {
    let mut rng = Rng(0xA11CE);
    let (mut accepted, mut failed, mut tried) = (0, 0, 0);
    for k in 0..40 {
        let key: [u8; 32] = std::array::from_fn(|_| rng.next() as u8);
        let doc = document_from(k * 37, 1100);
        let chars: Vec<char> = doc.chars().collect();
        for len in (120..chars.len().min(1350)).step_by(1) {
            let text: String = chars[..len].iter().collect();
            tried += 1;
            if let Ok(h) = embed(&key, PID, UID, &text) {
                accepted += 1;
                failed += usize::from(!recovers(&key, &h));
            }
        }
    }
    let mut f = out(dir, "embed_margin.csv");
    writeln!(f, "keys,texts,accepted,not_recovered").unwrap();
    writeln!(f, "40,{tried},{accepted},{failed}").unwrap();
}

pub(crate) fn key_rotation(dir: &str) {
    let e = 16;
    let mut rng = Rng(0xE90C);
    let keys: Vec<[u8; 32]> = (0..e)
        .map(|_| std::array::from_fn(|_| rng.next() as u8))
        .collect();
    let all = corpus();
    let mut f = out(dir, "key_rotation.csv");
    writeln!(
        f,
        "kind,label,samples,epochs,accepts,tag_checks_e1,tag_checks_e16,ratio,own_key_recovered,cross_key_accepts,cross_key_total"
    )
    .unwrap();
    for (label, mixed) in [("latin", false), ("mixed", true)] {
        let mut rng = Rng(if mixed { 21 } else { 20 });
        let (mut acc, mut q1, mut qe) = (0, 0, 0);
        let n = if mixed { 844 } else { 450 };
        for _ in 0..n {
            let mut s = sample(all, 2, &mut rng);
            if mixed {
                s = mixed_script(&s, &mut rng);
            }
            for (j, k) in keys.iter().enumerate() {
                let (r, q) = extract_queries(k, &s);
                acc += usize::from(r.is_ok());
                qe += q;
                if j == 0 {
                    q1 += q;
                }
            }
        }
        writeln!(
            f,
            "false_positive,{label},{n},{e},{acc},{q1},{qe},{:.2},,,",
            qe as f64 / q1.max(1) as f64
        )
        .unwrap();
    }

    let doc = document_from(500, 1000);
    let mut cross = 0;
    let mut own = 0;
    for (j, kj) in keys.iter().enumerate() {
        let h = marked(kj, &doc);
        for (i, ki) in keys.iter().enumerate() {
            let ok = recovers(ki, &h);
            if i == j {
                own += usize::from(ok);
            } else {
                cross += usize::from(extract(ki, &h).is_ok());
            }
        }
    }
    writeln!(
        f,
        "genuine_marks,,{e},{e},,,,,{own},{cross},{}",
        e * (e - 1)
    )
    .unwrap();
}

pub(crate) fn detect(dir: &str) {
    let is_cyr = |c: char| ('\u{0400}'..='\u{04FF}').contains(&c);
    let is_lat = |c: char| c.is_ascii_alphabetic();
    let flagged = |w: &str| w.chars().any(is_cyr) && w.chars().any(is_lat);
    let any_cyr = |t: &str| t.chars().any(is_cyr);
    let mut f = out(dir, "detect.csv");
    writeln!(f, "scope,metric,value").unwrap();

    let (mut words, mut fp, mut cyr) = (0, 0, 0);
    for p in corpus_paths() {
        let t = fs::read_to_string(&p).unwrap();
        for w in t.split_whitespace() {
            words += 1;
            fp += usize::from(flagged(w));
            cyr += usize::from(any_cyr(w));
        }
    }
    writeln!(f, "corpus,words,{words}").unwrap();
    writeln!(f, "corpus,flagged_mixed_script,{fp}").unwrap();
    writeln!(f, "corpus,containing_cyrillic,{cyr}").unwrap();

    let hidden = marked(&REPORT_KEY, &document(4000));
    let ws: Vec<&str> = hidden.split_whitespace().collect();
    let fl: Vec<bool> = ws.iter().map(|w| flagged(w)).collect();
    let anyc: Vec<bool> = ws.iter().map(|w| any_cyr(w)).collect();
    let rate = fl.iter().filter(|b| **b).count() as f64 / ws.len() as f64;
    let rate_any = anyc.iter().filter(|b| **b).count() as f64 / ws.len() as f64;
    writeln!(f, "marked_document,words,{}", ws.len()).unwrap();
    writeln!(f, "marked_document,flagged_mixed_script_fraction,{rate:.3}").unwrap();
    writeln!(f, "marked_document,cyrillic_fraction,{rate_any:.3}").unwrap();

    for n in [1, 2, 3, 5, 10] {
        let mut det = 0;
        let mut tot = 0;
        for s in 0..ws.len().saturating_sub(n) {
            tot += 1;
            det += usize::from(fl[s..s + n].iter().any(|b| *b));
        }
        writeln!(f, "run_{n},detections,{det}").unwrap();
        writeln!(f, "run_{n},trials,{tot}").unwrap();
        writeln!(f, "run_{n},rate,{:.4}", det as f64 / tot as f64).unwrap();
    }
}

pub(crate) fn sentences_kept(dir: &str) {
    let key = REPORT_KEY;
    let mut f = out(dir, "sentences_kept.csv");
    writeln!(f, "table,row,col,successes,trials,rate,wilson_lo,wilson_hi").unwrap();
    let mut g = out(dir, "sentences_kept_letters.csv");
    writeln!(g, "documents,mean_letters_per_sentence").unwrap();
    for count in [2, 3] {
        let (mut s_ok, mut c_ok, mut n) = (0, 0, 0);
        let mut letters_sum = 0.0;
        for d in 0..40 {
            let hidden = marked(&key, &document_from(d * 351, 4000));
            letters_sum += letters(&hidden) as f64 / all_len(&hidden) as f64;
            let all = sentences(&hidden);
            c_ok += hits(32, |rng| {
                let start = rng.below(all.len() - count);
                (all[start..start + count].join(" "), key)
            });
            s_ok += hits(32, |rng| {
                let mut picked = all.clone();
                rng.shuffle(&mut picked);
                (picked[..count].join(" "), key)
            });
            n += 32;
        }
        if count == 2 {
            writeln!(g, "40,{:.1}", letters_sum / 40.0).unwrap();
        }
        rate_line(
            &mut f,
            "contiguity_40docs",
            "scattered",
            &count.to_string(),
            s_ok,
            n,
        );
        rate_line(
            &mut f,
            "contiguity_40docs",
            "contiguous",
            &count.to_string(),
            c_ok,
            n,
        );
    }
}

pub(crate) fn splicing(dir: &str) {
    let key = REPORT_KEY;
    let hidden = marked(&key, &document(4000));
    let all = sentences(&hidden);
    let (a, b) = if llm_mode() {
        (1500, 1900)
    } else {
        (9000, 9400)
    };
    let unmarked: Vec<String> = corpus()[a..b].to_vec();
    let mut f = out(dir, "splicing.csv");
    writeln!(f, "table,row,col,successes,trials,rate,wilson_lo,wilson_hi").unwrap();
    let mut g = out(dir, "splicing_summary.csv");
    writeln!(
        g,
        "a_letters,b_letters,keys,attributed_a,attributed_b,rejected"
    )
    .unwrap();
    for k in [2, 4, 8] {
        for u in [0, 1, 2, 4] {
            let h = hits(100, |rng| {
                let start = rng.below(all.len() - k);
                let mut parts: Vec<String> = all[start..start + k].to_vec();
                for _ in 0..u {
                    let at = rng.below(parts.len() + 1);
                    parts.insert(at, unmarked[rng.below(unmarked.len())].clone());
                }
                (parts.join(" "), key)
            });
            rate_line(
                &mut f,
                "foreign",
                &format!("marked_{k}"),
                &format!("unmarked_{u}"),
                h,
                100,
            );
        }
        let h = hits(100, |rng| {
            let start = rng.below(all.len() - k);
            (
                format!(
                    "Someone posted this today and I cannot stop thinking about it. {}",
                    all[start..start + k].join(" ")
                ),
                key,
            )
        });
        rate_line(
            &mut f,
            "foreign",
            &format!("marked_{k}"),
            "comment_51",
            h,
            100,
        );
    }

    let mut rng = Rng(0x5A1);
    for (na, nb) in [(2000, 2000), (2000, 500), (4000, 300)] {
        let (mut a, mut b, mut none) = (0, 0, 0);
        for _ in 0..20 {
            let k: [u8; 32] = std::array::from_fn(|_| rng.next() as u8);
            let ta = embed(&k, 1, 111, &document_from(3000, na)).unwrap();
            let tb = embed(&k, 2, 222, &document_from(7000, nb)).unwrap();
            assert_eq!(extract(&k, &tb).ok(), Some((2, 222)), "B alone must decode");
            match extract(&k, &format!("{ta} {tb}")) {
                Ok((1, 111)) => a += 1,
                Ok((2, 222)) => b += 1,
                _ => none += 1,
            }
        }
        writeln!(g, "{na},{nb},20,{a},{b},{none}").unwrap();
    }
}

pub(crate) fn mixed_script_rejections(dir: &str) {
    let key = REPORT_KEY;
    let all = corpus();
    let mut rng = Rng(14);
    let (mut q0, mut few, mut rankdef) = (0, 0, 0);
    for _ in 0..450 {
        let text = mixed_script(&sample(all, 2, &mut rng), &mut rng);
        if extract_queries(&key, &text).1 != 0 {
            continue;
        }
        q0 += 1;
        let mut tally: HashMap<usize, i32> = HashMap::new();
        for (idx, bit) in read_carriers(&key, &text) {
            if let Some(b) = bit {
                *tally.entry(idx).or_default() += if b { 1 } else { -1 };
            }
        }
        if tally.values().filter(|v| **v != 0).count() < PAYLOAD * 8 {
            few += 1;
        } else {
            rankdef += 1;
        }
    }
    let mut f = out(dir, "mixed_script_rejections.csv");
    writeln!(f, "samples,rng,q0,few_symbols,rank_deficient").unwrap();
    writeln!(f, "450,14,{q0},{few},{rankdef}").unwrap();
}

pub(crate) fn piece_counts(dir: &str) {
    let key = REPORT_KEY;
    let mut f = out(dir, "piece_counts.csv");
    writeln!(
        f,
        "kind,want_letters,text,requested_fragments,markable,identity_permutations,single_sentence,sentences,actual_pieces"
    )
    .unwrap();
    for want in [160, 175, 190, 205, 220, 300] {
        let (mut markable, mut identity, mut single) = (0, 0, 0);
        for d in 0..300 {
            let Ok(hidden) = embed(&key, PID, UID, &document_from(d * 7, want)) else {
                continue;
            };
            markable += 1;
            let parts = sentences(&hidden);
            let mut shuffled = parts.clone();
            Rng(0xC0FFEE + d as u64).shuffle(&mut shuffled);
            identity += usize::from(shuffled == parts);
            single += usize::from(parts.len() == 1);
        }
        writeln!(f, "perm,{want},,,{markable},{identity},{single},,").unwrap();
    }
    let hidden = marked(&key, &document(4000));
    let chars: Vec<char> = hidden.chars().collect();
    let half: String = chars[..chars.len() / 2].iter().collect();
    for (name, text) in [("half", &half), ("full", &hidden)] {
        for fc in [8, 16, 64] {
            let s = sentences(text);
            let per = s.len().div_ceil(fc);
            writeln!(
                f,
                "frag,,{name},{fc},,,,{},{}",
                s.len(),
                s.chunks(per).count()
            )
            .unwrap();
        }
    }
}

pub(crate) fn whitespace_one_doc(dir: &str) {
    let key = REPORT_KEY;
    let hidden = marked(&key, &document(4000));
    let chars: Vec<char> = hidden.chars().collect();
    let mut f = out(dir, "whitespace_one_doc.csv");
    writeln!(f, "table,row,col,successes,trials,rate,wilson_lo,wilson_hi").unwrap();
    for len in [215, 240] {
        let wraps: [Wrap; 4] = [
            ("bare", |s| s.to_string()),
            ("newline_before", |s| format!("\n{s}")),
            ("newline_after", |s| format!("{s}\n")),
            ("spaces_both_ends", |s| format!("  {s}  ")),
        ];
        for (name, wrap) in wraps {
            let h = hits(300, |rng| {
                let start = rng.below(chars.len() - len);
                let s: String = chars[start..start + len].iter().collect();
                (wrap(&s), key)
            });
            rate_line(&mut f, "whitespace", name, &format!("{len} chars"), h, 300);
        }
    }
}
