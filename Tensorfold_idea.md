# Could Nivra help TensorFold finish structured tasks faster?

When a tool call needs a long value that already appears in the prompt, could the model point to it once and let the client copy the exact bytes? The test is whether that gives us **more correct answers per second at the same accuracy**.

[TensorFold](https://tensorfold.dev/brief) already runs models through a native Zig engine with direct Metal and CUDA execution, speculative decoding and prompt reuse. The proposal is to keep that engine intact and test whether [Nivra](README.md) can reduce the number of tokens a model needs to read and generate. We have token counts for one example. **We haven't measured a TensorFold speedup.**

## One answer, two ways to produce it

In the [route example](examples/route.json), crate 07 moves from the north dock to `Cold storage / Bay 14`. Another crate is at inspection. The question asks where crate 07 is now.

The model could spell out the destination or emit token `1031` followed by the stop token. Under [Nivra's address rules](SPEC.md#references), `1031` points to row 1, argument 3, the destination of the move. The decoder copies that field exactly. The model still has to work out which move matters.

| Nivra vocabulary | Representation | Prompt | Answer | Total |
| --- | --- | ---: | ---: | ---: |
| Base | Literal | 123 | 24 | 147 |
| Base | With references | 86 | 2 | 88 |
| Learned | Literal | 44 | 7 | 51 |
| Learned | With references | 34 | 2 | 36 |

Counts include the stop token. Both learned rows use the same [four training lines](examples/train.txt). The [comparison](examples/compare.rs) checks that every encoding expands to the same record. Run it from the repository root with `cargo run --locked --release --example compare`.

For this hand-written example, references cut output tokens by **92%** and total tokens by **40%** with the base vocabulary. With learned text pieces, the output savings shrink from 22 tokens to five. An existing model's tokenizer and speculative decoding could make copying the original text cheap enough to erase the advantage.

## A small experiment on one Mac

1. **Start with an existing TensorFold checkpoint.** Give each candidate destination a short label. Compare returning the full destination with returning a label such as `B` that the client resolves. This tests the idea today without changing the engine or training a model.
2. **Test native Nivra references.** Compare literal and linked records with the same vocabulary, model dimensions and training budget. A stock checkpoint assigns its own meaning to ID `1031`. Native support needs [training or an adapter](TRAINING.md) and a way to pass token IDs directly. Sending the digits `1031` through a chat API tests a text shortcut.
3. **Check whether the model learned the task.** Hold out names and destinations, shuffle candidate labels, vary the position of the last move and include distractors. Test long tool arguments and repeated agent messages alongside short values and answers that require new text.

Time each request from the original input through the resolved answer, including prompt preparation, generation, any grammar checks and expansion. Keep hardware, precision and concurrency fixed. Record drafting and cache settings. Report exact-match accuracy, median and p95 latency, and correct answers per second. Count wrong references and unfinished answers as failures.

If short labels perform just as well, we can keep the solution in the client. If native references win at matched accuracy, we'd like to try them in TensorFold.

**Which TensorFold model path would make it easiest to pass token IDs in and read generated IDs back before text decoding?**
