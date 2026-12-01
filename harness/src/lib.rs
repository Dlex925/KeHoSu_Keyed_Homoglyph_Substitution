mod common;
mod decoders;
mod multi_doc;
mod reed_solomon;
mod single_doc;

pub use common::Corpus;

use std::time::Instant;

type Experiment = (&'static str, fn(&str), &'static str);

const EXPERIMENTS: &[Experiment] = &[
    (
        "rates_one_doc",
        single_doc::rates_one_doc,
        "quotes, cuts, edits and the positional baseline at 256 trials",
    ),
    (
        "threshold_one_doc",
        single_doc::threshold_one_doc,
        "per-trial data for the single-document threshold fits",
    ),
    (
        "regime_one_doc",
        single_doc::regime_one_doc,
        "cuts and edits near the threshold; one long run",
    ),
    (
        "erasure_one_doc",
        single_doc::erasure_one_doc,
        "pure erasures of 320- and 640-letter excerpts",
    ),
    (
        "misindex",
        single_doc::misindex,
        "mis-indexed carriers vs 1-(1-W/n)^k; boundary layer",
    ),
    (
        "pure_latin",
        single_doc::pure_latin,
        "pure Latin text and the all-zero payload",
    ),
    (
        "embed_margin",
        single_doc::embed_margin,
        "the K+8 embedding margin over 40 keys",
    ),
    (
        "key_rotation",
        single_doc::key_rotation,
        "a verifier holding 16 epoch keys",
    ),
    (
        "detect",
        single_doc::detect,
        "a word-level mixed-script detector",
    ),
    (
        "sentences_kept",
        single_doc::sentences_kept,
        "two or three kept sentences, scattered or contiguous",
    ),
    (
        "splicing",
        single_doc::splicing,
        "two marks spliced together",
    ),
    (
        "mixed_script_rejections",
        single_doc::mixed_script_rejections,
        "why mixed-script samples are rejected before the tag",
    ),
    (
        "piece_counts",
        single_doc::piece_counts,
        "identity permutations and actual fragment counts",
    ),
    (
        "whitespace_one_doc",
        single_doc::whitespace_one_doc,
        "whitespace around a single-document excerpt",
    ),
    (
        "documents",
        multi_doc::documents,
        "the 40 threshold documents; embedder and RS self-checks",
    ),
    (
        "reordering",
        multi_doc::reordering,
        "permutations at the threshold",
    ),
    (
        "whitespace",
        multi_doc::whitespace,
        "surrounding whitespace, as read and trimmed",
    ),
    (
        "false_accepts",
        multi_doc::false_accepts,
        "false accepts and tag checks",
    ),
    (
        "erasure",
        multi_doc::erasure,
        "pure erasures at 320 letters",
    ),
    (
        "interleave",
        multi_doc::interleave,
        "marked sentences mixed with unmarked text",
    ),
    ("edits", multi_doc::edits, "scattered edits, by decoder"),
    (
        "threshold",
        multi_doc::threshold,
        "per-trial data for the 40-document threshold fits",
    ),
    (
        "regime",
        multi_doc::regime,
        "recovery near the threshold, three decoders",
    ),
    (
        "rs_smear",
        multi_doc::rs_smear,
        "one flipped equation and the outer code",
    ),
];

fn usage(bin: &str) -> ! {
    eprintln!("usage: {bin} list | {bin} <experiment> <out_dir> | {bin} all <out_dir>");
    std::process::exit(2);
}

fn run(name: &str, f: fn(&str), dir: &str) {
    std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("cannot create {dir}: {e}"));
    let t = Instant::now();
    f(dir);
    eprintln!("{name:<24} {:>7.1}s  -> {dir}", t.elapsed().as_secs_f64());
}

pub fn main_for(corpus: Corpus, bin: &str, args: &[String]) {
    common::select_corpus(corpus);
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["list"] => {
            for (name, _, what) in EXPERIMENTS {
                println!("{name:<24} {what}");
            }
        }
        ["all", dir] => {
            eprintln!("corpus: {}", common::corpus_dir().display());
            for (name, f, _) in EXPERIMENTS {
                run(name, *f, dir);
            }
        }
        [name, dir] => match EXPERIMENTS.iter().find(|e| e.0 == name) {
            Some((_, f, _)) => run(name, *f, dir),
            None => {
                eprintln!("unknown experiment {name}; `{bin} list` shows them");
                std::process::exit(2);
            }
        },
        _ => usage(bin),
    }
}
