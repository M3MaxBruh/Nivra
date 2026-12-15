# Nivra 1 language specification

Nivra uses a sequence of unsigned integer IDs. A document is an ordered series of expressions called **rows**. Operators precede their arguments. Row boundaries follow from the grammar, so no separators or punctuation tokens are needed between rows.

JSON is an assembly and interchange format. Each ID in the resulting stream occupies one model position. Whitespace, operator spellings, JSON keys and punctuation outside text values cost no positions. A stream requires an agreed vocabulary. It has no embedded version header.

## Grammar

```text
document  = BOS form+ [TURN form+] EOS PAD*
form      = NIL | FALSE | TRUE | HOLE | small | symbol | reference
          | TEXT piece* END
          | (POS | NEG) byte+ END
          | SEQ form* END
          | op1 form
          | op2 form form
          | op3 form form form
piece     = byte | merge
```

Here `opN` is an operator with N arguments. Each outermost form is one row. TURN separates context from target. At most 64 operator and SEQ frames may be open simultaneously. A text or integer literal does not open a frame. The additional constraints below are part of validity.

Assembly is an object with exactly `context` and optionally `target`. Each holds a nonempty array of forms. Encode context first, regardless of key order. A training prompt is a valid prefix ending at TURN. It cannot be decoded as a complete document until at least one target row and EOS follow.

## ID map

| IDs | Interpretation |
| ---: | --- |
| 0 | PAD, only after EOS |
| 1 | BOS, starts one document |
| 2 | EOS, ends one document |
| 3 | TURN, starts the target |
| 4 | TEXT, begins a byte string |
| 5 | END, closes the innermost open literal or SEQ |
| 6 | SEQ, ordered sequence of zero or more forms |
| 7, 8 | POS, NEG, integer with unsigned magnitude |
| 9, 10, 11 | NIL, FALSE, TRUE |
| 12 | HOLE, requested or missing argument |
| 13–15 | Reserved |
| 16–47 | Fixed-arity operators below |
| 48–255 | Reserved |
| 256–511 | Raw byte, ID = 256 + byte value |
| 512–767 | Small integer, ID = 640 + value |
| 768–1023 | Domain symbol, ID = 768 + symbol index |
| 1024–2047 | Reference, ID = 1024 + 4 × row + slot |
| 2048–32767 | Optional text piece, ID = 2048 + merge index |

Reserved slots, absent symbols and undefined merges are illegal. Unused slots below 2048 still count toward the model's vocabulary size.

## Forms and meanings

- JSON `null`, `false`, `true` and `["hole"]` each take one token. Null is an explicit value. A hole asks for a value.
- Integers from −128 through 127 must use the small encoding. All other integers use POS or NEG, then 1–16 raw byte IDs giving the absolute magnitude in big-endian order without leading zeroes, then END. No merge IDs are allowed in integers. Maximum magnitude is 2¹²⁸ − 1. Use a lossless integer parser. For fractions use an expression such as `["div", 1, 3]`. JSON floats have no encoding.
- A JSON string becomes TEXT, its UTF-8 bytes encoded as pieces, then END. There is no normalization. `{"hex":"ff00"}` supplies arbitrary bytes. Concatenate every piece before decoding. Emit a JSON string for valid UTF-8, otherwise a lowercase hex object. The byte content survives even when the assembly spelling changes.
- `{"symbol":"sensor"}` selects an entry by exact name. A symbol is distinct from a text string with the same spelling.
- `["seq", a, b, ...]` encodes SEQ, its children and END. Other nonempty arrays use the operator table. A fixed-arity expression closes when its last argument is complete.
- `{"ref":[r,s]}` copies a prior form according to the rules below.

### Operator table

The operands in each signature give the argument order and arity. These are conventions for building datasets. Parsing and expansion do not evaluate expressions, run tools or enforce domain types.

| ID | Signature | Meaning |
| ---: | --- | --- |
| 16 | `rel(subject, predicate, object)` | General relation |
| 17 | `at(entity, location)` | Location |
| 18 | `has(owner, item)` | Possession |
| 19 | `isa(entity, class)` | Class membership |
| 20 | `attr(entity, key, value)` | Property |
| 21 | `move(entity, origin, destination)` | Change of location |
| 22 | `give(sender, item, recipient)` | Transfer |
| 23 | `event(actor, action, object)` | Action involving an object |
| 24 | `ask(query)` | Request for a value or judgment |
| 25 | `say(speaker, content)` | Attributed statement |
| 26 | `do(action)` | Requested action |
| 27 | `because(effect, cause)` | Causal explanation |
| 28 | `before(earlier, later)` | Temporal order |
| 29 | `when(time, statement)` | Temporal qualification |
| 30 | `if(condition, consequence)` | Implication |
| 31 | `not(statement)` | Negation |
| 32 | `and(a, b)` | Conjunction |
| 33 | `or(a, b)` | Inclusive disjunction |
| 34 | `eq(a, b)` | Equality |
| 35 | `lt(a, b)` | Strict comparison |
| 36 | `add(a, b)` | Sum |
| 37 | `sub(a, b)` | Difference, a minus b |
| 38 | `mul(a, b)` | Product |
| 39 | `div(a, b)` | Ratio, a over b |
| 40 | `count(collection)` | Cardinality |
| 41 | `get(collection, key)` | Lookup, zero-based for sequences |
| 42 | `pair(key, value)` | Key-value pair |
| 43 | `apply(function, arguments)` | Application, usually with a SEQ of arguments |
| 44 | `source(claim, origin)` | Provenance |
| 45 | `maybe(statement)` | Uncertainty |
| 46 | `quote(form)` | Mention the form as data |
| 47 | `unit(value, unit)` | Quantity with unit |

## References

Number rows from zero, continuing across TURN. A row becomes addressable **only when complete**. The address table resets at BOS. Rows 0–255 are addressable. Later rows may still read these addresses.

| Slot | Selects |
| ---: | --- |
| 0 | The entire row |
| 1 | First direct argument or first SEQ item |
| 2 | Second direct argument or second SEQ item |
| 3 | Third direct argument or third SEQ item |

Only existing slots are valid. Inspect the row **as encoded** when checking slots. A row consisting of a reference has only slot 0, even if it resolves to an operator. Text has no character slots. A reference can select an argument that is itself a reference. Recursively resolve until the value is literal. Even under `quote`, references represent shared data.

Self-references, forward references and cycles are impossible under this rule. Repeated copies can still expand exponentially. Keep the shared representation when possible. The Rust expander limits output to 100,000 visited forms, a depth of 128 and 64 MiB of literal string data (counting hex characters and symbol names). Expanded output may exceed the nesting limit for re-encoding.

### Optional automatic linking

For reproducible literal-to-linked conversion, process rows in order. At each form, first try matching the full literal form against earlier addressable values. Compare canonical literal IDs. If it occupies more than one ID and matches, emit the lowest matching address. Otherwise process its children left to right. After closing a row, register its available slots with their original literal values. Do not register descendants hidden by a whole-row reference. The answer never affects the context. Links are optional and multiple streams can resolve to the same document.

## Vocabulary files

The base vocabulary is the following single JSON object.

```json
{"merges":[],"symbols":[],"version":1}
```

- `symbols` contains up to 256 unique, nonempty Unicode strings in index order.
- `merges` contains up to 30,720 distinct ordered pairs of IDs. Each pair joins two raw bytes or previously defined text pieces. The resulting piece may contain at most 256 bytes.
- The model width at the vocabulary axis is 2048 + number of merges. Symbols occupy preallocated slots.
- The fingerprint is SHA-256 of canonical JSON bytes, without a newline. Use compact ASCII JSON, with keys ordered as in the base example. Use short JSON escapes for backspace, tab, newline, form feed and carriage return. Escape quotes and backslashes. Encode remaining controls and characters outside printable ASCII with lowercase `\uXXXX` escapes, using UTF-16 surrogate pairs when needed. See `Vocabulary::to_json` in [vocab.rs](src/vocab.rs). The base fingerprint is `4d38dcde1e8cd61cf2d86fc33cf20aed1ca628f8a6b4e22487155045c21bcbe9`.

**Canonical text encoding.** Start with raw byte IDs. Repeatedly replace the adjacent pair with the lowest defined merge ID, breaking ties by leftmost position. Stop when no pair applies. Never cross TEXT boundaries. Any legal segmentation of the same bytes decodes to the same value.

**Reference learner.** Treat each input line as an independent bytes sample including its line ending. Count all adjacent pairs, including overlaps, weighted by sample multiplicity. Exclude pairs whose combined length exceeds 256 bytes. Choose the most frequent pair, breaking ties lexicographically by the two integer IDs. Stop if its frequency is below two or the requested merge count has been reached. Replace nonoverlapping occurrences left to right within each sample and repeat. Other learners can supply compatible merge tables.

## Test vectors

Each row below is a full document using the base vocabulary unless indicated. Additional cases are in [the test suite](tests/language.rs).

| Assembly | IDs |
| --- | --- |
| `{"context":["A"]}` | `[1,4,321,5,2]` |
| `{"context":[-129,-128,0,127,128]}` | `[1,8,385,5,512,640,767,7,384,5,2]` |
| `{"context":[["add",2,3]],"target":[5]}` | `[1,36,642,643,3,645,2]` |
| `{"context":[["seq",true,null]],"target":[{"ref":[0,2]}]}` | `[1,6,11,9,5,3,1026,2]` |
| `{"context":["abab"]}` with merges `[[353,354],[2048,2048]]` | `[1,4,2049,5,2]` |

Reject `[1,1024,2]` because no row has closed. Reject `[1,9,1025,2]` because null has no first argument. Reject `[1,9,3,2]` because the target is empty.
