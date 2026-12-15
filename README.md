# Nivra 1

**A small token language for experiments with autoregressive language models.**

A model can point to an earlier value in **one token**, even when that value is a long name, a block of text or a nested expression. The model still has to learn which value to choose.

Nivra represents statements, questions and answers directly as integer IDs. The base vocabulary has 2,048 slots. It supports lossless byte strings, optional learned text pieces, domain symbols and a grammar that can restrict the next token during generation.

This repository contains the language, a Rust library, a native command-line tool and examples. It includes no trained weights.

[Run it](#run-it) · [Write a record](#write-a-record) · [Train with the IDs](TRAINING.md) · [Language specification](SPEC.md)

## How a one-token answer works

Imagine that crate 07 moves from the north dock to **Cold storage / Bay 14**. A second crate is waiting for inspection.

| Row | Meaning |
| --- | --- |
| 0 | Crate 07 is at the north dock. |
| 1 | Crate 07 moves from the north dock to Cold storage / Bay 14. |
| 2 | Crate 08 is at inspection. |
| 3 | Where is crate 07 now? |

The third argument of the move in row 1 holds the destination. With zero-based rows and fields numbered from 1, its address is `1024 + 4 × 1 + 3 = 1031`.

```text
                  prompt             generated
          ───────────────────────    ─────────
IDs   …    24   17   1025   12   3    1031   2
           ask  at   crate  ?   TURN   │    EOS
                      07               │
                                       └─ row 1, field 3
```

The decoder retrieves the exact bytes of the destination. It does no location tracking itself. Picking the right row and field is the learning task.

## Run it

Use stable Rust and Cargo from the repository root. The first build needs the crates pinned in `Cargo.lock`. After compilation the CLI runs standalone.

```sh
cargo build --release --locked
./target/release/nivra encode < examples/route.json
./target/release/nivra encode < examples/route.json | ./target/release/nivra validate
./target/release/nivra encode < examples/route.json | ./target/release/nivra expand
cargo run --release --example compare
cargo test --locked
```

The CLI emits JSON IDs, checks that they form a complete document, and can recover the original values. The comparison example checks that the linked and literal forms resolve identically.

| Vocabulary | Form | Prompt IDs | Answer IDs | Total |
| --- | --- | ---: | ---: | ---: |
| Base | Literal | 123 | 24 | 147 |
| Base | Linked | 86 | 2 | 88 |
| Learned | Literal | 44 | 7 | 51 |
| Learned | Linked | 34 | 2 | 36 |

These are **token counts for one hand-written example**. The prompt includes the opening and answer markers. The answer includes the stop token. Both learned rows use the same vocabulary fitted on [four training lines](examples/train.txt). There is no measured model speedup here. Shorter sequences help only if a model learns the task reliably and saves enough work to cover the encoding and decoding costs.

## Write a record

Use JSON as readable assembly. Each item in `context` or `target` is a row. A list starts with an operator. A quoted string is literal text.

Use the Rust library in this repository, or add it to another Cargo project with `cargo add --path /path/to/nivra`.

```rust
use nivra::{json, Vocabulary, encode, decode, link, expand, prefix};

fn main() -> nivra::Result<()> {
    let vocab = Vocabulary::default();
    let record = json!({
        "context": [
            ["at", "K", "A"],
            ["move", "K", "A", "B"],
            ["ask", ["at", "K", ["hole"]]]
        ],
        "target": ["B"]
    });

    let linked = link(&record, &vocab)?;
    let ids = encode(&linked, &vocab)?;
    let prompt = prefix(&linked, &vocab)?;
    assert_eq!(&ids[prompt.len()..], &[1031, 2]);
    assert_eq!(expand(&decode(&ids, &vocab)?, &vocab)?, record);
    Ok(())
}
```

`link` finds repeated values in previously completed rows. It turns the answer into `{"ref": [1, 3]}`. Slot 0 copies an entire row. Slots 1–3 copy its first three arguments. You can also write references by hand as in [route.json](examples/route.json). Use `link` on literal records only.

For ordinary text, put a string in a row or pipe raw bytes through the CLI.

```sh
printf 'Hello, 世界!\n' | ./target/release/nivra text | ./target/release/nivra untext
```

The base text mode uses one ID per byte plus framing. To learn shorter text sequences and add local symbols, see [Training with Nivra](TRAINING.md). Converting prose into structured facts requires a parser, annotations or a model of your own.

## Command reference

Each command reads one input from standard input and writes one output to standard output. Put `--vocab FILE` before the command to reuse a learned vocabulary.

| Command | Input → output |
| --- | --- |
| `link` / `compress` | Literal record → record with automatic references |
| `encode` | Record → JSON array of model IDs |
| `prefix` | Record → prompt IDs through TURN, ignoring any target |
| `validate` | Complete IDs → validity report, exit status 2 on failure |
| `decode` | Complete IDs → record retaining references |
| `expand` | Complete IDs → record with references resolved |
| `text` / `untext` | Raw bytes ↔ IDs for one text row |
| `learn --merges N [--symbols FILE]` | Training lines → vocabulary JSON (alias `build`) |
| `info` | Loaded vocabulary → embedding size and SHA-256 fingerprint |

The [specification](SPEC.md) gives the full operator table, address rules, limits and test vectors. The [training guide](TRAINING.md) covers next-token labels, constrained generation, text training and fair comparisons.

## Benchmark the implementation

Run `cargo run --release --example bench` to time encoding, decoding, automatic linking, validation, byte-pair tokenization and vocabulary learning. The [benchmark](examples/bench.rs) uses synthetic data, warms up each operation, and prints the median time per operation across nine timed batches. Timings exclude compilation, CLI startup, file I/O and model execution. Use the library directly to avoid process and JSON overhead for repeated calls.

## License

The code, specification, documentation and examples are released under the [Zero-Clause BSD license (0BSD)](LICENSE). You can use, modify and distribute them for any purpose, including commercial work, without attribution. [Official license text](https://opensource.org/license/0bsd)
