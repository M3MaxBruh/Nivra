# Training with Nivra

Use this guide to connect [Nivra 1](SPEC.md) to a causal language model. Build the CLI with `cargo build --release --locked` at the repository root. The [Rust example](examples/training.rs) includes a deterministic test scorer so you can run it without model weights.

## 1. Choose what the model sees

- **Text pretraining.** Encode each text sample as a single string row. This tests byte or learned-piece prediction.
- **Structured training.** Write explicit facts, questions and targets. Structured sources such as event logs can map directly to rows. Decide how your dataset treats time, conflicts and missing values.
- **Mixed training.** Combine text and expressions. For example, a text question can follow a set of structured facts. A text answer can follow an expression.

In the [route example](examples/route.json), rows are chronological. Moving a crate replaces its previous location. The [sensor example](examples/sensor.json) asks whether a measured temperature is below zero. The grammar represents both tasks. The training data supplies the answers.

Split your data **before** learning merges or picking symbols. Keep near-duplicates and paraphrases of a case in the same split. Vary entity names, answer positions, question types and the number of distractors. A dataset whose answer is always ID 1031 teaches a shortcut.

## 2. Choose a vocabulary once

Start with `nivra::Vocabulary::default()` for small structured experiments. For text, try a vocabulary learned from a representative sample of the training split. Here is a complete shell example using the included files.

```sh
./target/release/nivra learn --merges 128 --symbols examples/symbols.json < examples/train.txt > vocab.json
./target/release/nivra --vocab vocab.json info
./target/release/nivra --vocab vocab.json encode < examples/sensor.json | ./target/release/nivra --vocab vocab.json expand
```

This creates `vocab.json` in the current directory. For these four lines the learner finds 65 merges, giving **2,113 slots**. The learner rescans its sample for every merge. Use a small sample for this reference implementation. For larger runs a faster learner can emit the same [vocabulary format](SPEC.md#vocabulary-files).

In Rust, load the bytes with `Vocabulary::from_json(&bytes)?`. Pass the same vocabulary to every step, including linking. Save its file and `vocab.fingerprint()` with the checkpoint. An ID stream does not identify the vocabulary that produced it.

Set the input embedding and output projection sizes to `vocab.size()`. Feed integer IDs directly. Tokenizing the JSON or the printed numbers with a text tokenizer changes the experiment. A pretrained model's existing token meanings will not match these IDs. Start with fresh token embeddings and output weights or explicitly train an adapter.

## 3. Prepare next-token labels

This example assumes your loss compares each output position with an already shifted label. It uses `-100` as the ignore index. Choose the ignore index supported by your training code.

```sh
cargo run --release --example training
```

The [training example](examples/training.rs) creates a prompt asking where K is located. It prints the token IDs, shifted labels and answer. The last two labels are 1026 (row 0, field 2) and 2 (EOS). The rest are masked. It also checks an unsupervised text example.

```rust
use nivra::{encode, link, json, Vocabulary, TURN};

fn main() -> nivra::Result<()> {
    let v = Vocabulary::default();
    let record = json!({
        "context": [["at","K","A"], ["ask",["at","K",["hole"]]]],
        "target": ["A"]
    });
    // Skip link() for records that already contain explicit references.
    let ids = encode(&link(&record, &v)?, &v)?;
    let inputs = &ids[..ids.len()-1];
    let mut labels: Vec<i64> = ids[1..].iter().map(|&id| i64::from(id)).collect();
    if let Some(i) = ids.iter().position(|&id| id == TURN) {
        labels[..i].fill(-100);
    }
    assert!(inputs.ends_with(&[TURN, 1026]));
    assert!(labels.ends_with(&[1026, 2]));
    Ok(())
}
```

At the position holding TURN, predict the first answer token. At the final answer token, predict EOS. With no target, every next token contributes to loss. For an API that shifts labels **internally**, pass the full sequence as inputs and a copy as labels, masking through TURN **inclusive** in that unshifted copy. Shift only once.

Use causal attention. For right padding, append PAD to inputs and the ignore index to labels, and mask padding in attention. Keep documents separate or reset attention, positions and reference state at each document boundary. A cropped sequence can lose its referenced rows. Rebuild self-contained records before encoding instead of slicing through an expression.

## 4. Generate with grammar constraints

The `generate` function in [examples/training.rs](examples/training.rs) takes a scoring function, a prompt, a vocabulary and a token limit. Replace the test scorer with your model. It should accept a slice of `u16` IDs and return one `f32` logit per vocabulary slot. Convert the input IDs to the tensor type your model expects.

1. Apply `link` to the literal context alone, or supply a context that already has references. Call `prefix` to encode up through TURN.
2. Create `State::new(&vocab)` and call `state.feed(id)?` for each prompt token.
3. At each generation step, select a token from `state.allowed()`. For a single candidate, `state.accepts(id)` checks legality in constant time. The example deliberately gives PAD the highest score to test that the mask excludes it.
4. Feed the chosen ID to the state and append it to the model's input. Once `state.done()` is true, call `state.document()?` and `expand` to recover the answer.

Only the prompt enters the first model call. The grammar excludes unavailable references, illegal delimiters and reserved IDs. It cannot guarantee truth, valid UTF-8, consistent units or termination. Count unfinished generations as failures. Keep an output size limit when resolving repeated references.

## 5. Test the speed hypothesis

A useful first experiment is a paired ablation. Encode each case once literally and once with `link`, using the same vocabulary and model dimensions. Then add a strong text baseline with the same underlying information. Report the cost of any text-to-structure conversion.

1. Match total trainable parameters, including embeddings and output weights. Record training examples, total tokens, compute budget, hardware, precision, batch size, context length and decoding settings.
2. Use held-out tasks. Compare resolved answers and task accuracy, including invalid outputs. Different valid ID sequences can mean the same thing. For lossless text, compare bits per original byte rather than perplexity across tokenizers.
3. Warm up each run. Synchronize the device before timing. Report prompt and generated ID counts, median and p95 end-to-end latency, successful tasks per second and peak memory. Include preprocessing, grammar masking and expansion. Report training time separately.
4. Repeat across seeds and lengths. Include cases with little repetition, unseen names, large copy targets and answers that must be newly composed. Compare at matched quality and report uncertainty.

`cargo run --release --example compare` checks representation lengths only. A reduction in answer IDs does not establish a wall-clock speedup.
