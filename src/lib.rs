#![doc = include_str!("../README.md")]
#![doc = include_str!("../TRAINING.md")]
//! Nivra 1 token codec. JSON values are assembly, u16 IDs are model input.
mod vocab;
pub use serde_json::{json, Value};
pub use vocab::Vocabulary;
pub type Token = u16;
pub type Result<T> = std::result::Result<T, String>;

pub const PAD: Token = 0;
pub const BOS: Token = 1;
pub const EOS: Token = 2;
pub const TURN: Token = 3;
pub const TEXT: Token = 4;
pub const END: Token = 5;
const SEQ: Token = 6;
const POS: Token = 7;
const NEG: Token = 8;
const NIL: Token = 9;
const FALSE: Token = 10;
const TRUE: Token = 11;
const HOLE: Token = 12;
const BYTE: Token = 256;
const INT: Token = 512;
const SYMBOL: Token = 768;
const REF: Token = 1024;
const MERGE: Token = 2048;
const MAX_DEPTH: usize = 64;
const OPS: [(&str, usize); 32] = [
    ("rel", 3),
    ("at", 2),
    ("has", 2),
    ("isa", 2),
    ("attr", 3),
    ("move", 3),
    ("give", 3),
    ("event", 3),
    ("ask", 1),
    ("say", 2),
    ("do", 1),
    ("because", 2),
    ("before", 2),
    ("when", 2),
    ("if", 2),
    ("not", 1),
    ("and", 2),
    ("or", 2),
    ("eq", 2),
    ("lt", 2),
    ("add", 2),
    ("sub", 2),
    ("mul", 2),
    ("div", 2),
    ("count", 1),
    ("get", 2),
    ("pair", 2),
    ("apply", 2),
    ("source", 2),
    ("maybe", 1),
    ("quote", 1),
    ("unit", 2),
];

fn address(id: Token) -> (usize, usize) {
    (((id - REF) / 4) as usize, (id % 4) as usize)
}

fn slots(form: &Value) -> usize {
    form.as_array().map_or(1, |a| a.len().min(4))
}

mod codec;
mod references;
mod state;
pub use codec::{decode_text, encode, encode_text, prefix};
pub use references::{expand, link};
pub use state::{decode, validate, State};
