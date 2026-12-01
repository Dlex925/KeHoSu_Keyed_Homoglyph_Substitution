use kehosu_harness::{Corpus, main_for};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str);

    let corpus = if first == Some("books") {
        Corpus::Books
    } else if first == Some("llm") {
        Corpus::LlmStories
    } else {
        eprintln!(
            "usage: kehosu-harness <books|llm> list\n       \
             kehosu-harness <books|llm> <experiment> <out_dir>\n       \
             kehosu-harness <books|llm> all <out_dir>"
        );
        std::process::exit(2);
    };

    let bin = format!("kehosu-harness {}", args.remove(0));
    main_for(corpus, &bin, &args);
}
