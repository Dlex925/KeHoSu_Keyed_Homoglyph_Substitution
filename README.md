# KeHoSu: Keyed Homoglyph Substitution


## Examples on using the library and the CLI

```sh
cargo build --release --locked
B=target/release/kehosu

$B keygen -o key.hex                                   
$B capacity -i text.txt                                 
$B embed -k key.hex --pid 7 --uid 1312 -i text.txt -o marked.txt
$B extract -k key.hex -i marked.txt                     
$B strip -i marked.txt -o clean.txt                    
$B roundtrip -k key.hex -b marked.txt -a came-back.txt 
```

As a library:

```rust
let key = kehosu::keygen();
let marked = kehosu::embed(&key, 7, 1312, text)?;
assert_eq!(kehosu::extract(&key, &marked)?, (7, 1312));
assert_eq!(kehosu::skeleton(&marked), text); 
```

## Experiments

```sh
cargo run --release -p kehosu-harness -- books list
cargo run --release -p kehosu-harness -- books all results/books
cargo run --release -p kehosu-harness -- llm all results/llm-stories
```

## Web demo

```sh
wasm-pack build --target web --out-dir www/pkg
python3 -m http.server -d www
```

## Texts 

The books used are in ````texts/books/```` and the stories in ````texts/llm-stories/corpus/````.
The premises used for the llm-stories generation are in ````texts/llm-stories/premises````.
