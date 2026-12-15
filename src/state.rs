use super::*;

struct Frame {
    operator: Token,
    items: Vec<Value>,
    filled: usize,
}

#[derive(Default)]
enum Literal {
    #[default]
    None,
    Text(Vec<u8>),
    Integer {
        negative: bool,
        magnitude: u128,
        len: u8,
    },
}

/// Incremental parser and grammar mask. Only completed rows become addressable.
pub struct State<'a> {
    vocab: &'a Vocabulary,
    started: bool,
    done: bool,
    rows: Vec<Value>,
    count: usize,
    widths: [u8; 256],
    split: Option<usize>,
    stack: Vec<Frame>,
    literal: Literal,
}

impl<'a> State<'a> {
    pub fn new(vocab: &'a Vocabulary) -> Self {
        Self {
            vocab,
            started: false,
            done: false,
            rows: vec![],
            count: 0,
            widths: [0; 256],
            split: None,
            stack: vec![],
            literal: Literal::None,
        }
    }

    pub fn done(&self) -> bool {
        self.done
    }

    /// Constant-time membership check without building the whole mask.
    pub fn accepts(&self, id: Token) -> bool {
        if !self.started {
            return id == BOS;
        }
        if self.done {
            return id == PAD;
        }
        match self.literal {
            Literal::Text(_) => {
                id == END
                    || (BYTE..INT).contains(&id)
                    || (id >= MERGE && (id as usize) < self.vocab.size())
            }
            Literal::Integer {
                negative,
                magnitude,
                len,
            } => {
                if id == END {
                    magnitude > if negative { 128 } else { 127 }
                } else {
                    len < 16 && (BYTE..INT).contains(&id) && (len != 0 || id != BYTE)
                }
            }
            Literal::None => match id {
                EOS => self.stack.is_empty() && self.count > 0 && self.split != Some(self.count),
                TURN => self.stack.is_empty() && self.count > 0 && self.split.is_none(),
                END => self.stack.last().is_some_and(|f| f.operator == SEQ),
                TEXT | POS..=HOLE | INT..SYMBOL => true,
                SEQ | 16..=47 => self.stack.len() < MAX_DEPTH,
                SYMBOL..REF => ((id - SYMBOL) as usize) < self.vocab.symbols.len(),
                REF..MERGE => {
                    let (r, s) = address(id);
                    s < self.widths[r] as usize
                }
                _ => false,
            },
        }
    }

    /// Iterate over legal next IDs in increasing order.
    pub fn allowed(&self) -> impl Iterator<Item = Token> + '_ {
        let end = if matches!(self.literal, Literal::Text(_)) {
            self.vocab.size() as Token
        } else {
            MERGE
        };
        (0..end).filter(|&i| self.accepts(i))
    }

    // With BUILD=false the validator keeps only the stack and address widths.
    fn finish<const BUILD: bool>(&mut self, mut form: Value, mut fields: usize) {
        while let Some(frame) = self.stack.last_mut() {
            if BUILD {
                frame.items.push(form);
            }
            frame.filled += 1;
            if frame.operator == SEQ || frame.filled < OPS[(frame.operator - 16) as usize].1 {
                return;
            }
            let closed = self.stack.pop().unwrap();
            fields = closed.filled;
            form = if BUILD {
                Value::Array(closed.items)
            } else {
                Value::Null
            };
        }
        if self.count < 256 {
            self.widths[self.count] = (1 + fields.min(3)) as u8;
        }
        self.count += 1;
        if BUILD {
            self.rows.push(form);
        }
    }

    /// Reject illegal input before changing the parser state.
    pub fn feed(&mut self, id: Token) -> Result<()> {
        self.step::<true>(id)
    }

    fn step<const BUILD: bool>(&mut self, id: Token) -> Result<()> {
        if !self.accepts(id) {
            return Err(format!("unexpected ID {id} after {} rows", self.count));
        }
        if id == END {
            let mut fields = 0;
            let form = match std::mem::take(&mut self.literal) {
                Literal::None => {
                    let frame = self.stack.pop().unwrap();
                    fields = frame.filled;
                    Value::Array(frame.items)
                }
                _ if !BUILD => Value::Null,
                Literal::Text(bytes) => match String::from_utf8(bytes) {
                    Ok(s) => Value::String(s),
                    Err(err) => json!({"hex":hex::encode(err.as_bytes())}),
                },
                Literal::Integer {
                    negative,
                    magnitude,
                    ..
                } => {
                    let mut n = magnitude.to_string();
                    if negative {
                        n.insert(0, '-');
                    }
                    Value::Number(n.parse().map_err(|_| "invalid integer")?)
                }
            };
            self.finish::<BUILD>(form, fields);
            return Ok(());
        }
        match &mut self.literal {
            Literal::Text(data) => {
                if !BUILD {
                    return Ok(());
                }
                if id >= MERGE {
                    data.extend_from_slice(self.vocab.piece(id));
                } else {
                    data.push((id - BYTE) as u8);
                }
                return Ok(());
            }
            Literal::Integer { magnitude, len, .. } => {
                *magnitude = (*magnitude << 8) | (id - BYTE) as u128;
                *len += 1;
                return Ok(());
            }
            Literal::None => {}
        }
        match id {
            PAD => {}
            BOS => self.started = true,
            EOS => self.done = true,
            TURN => self.split = Some(self.count),
            TEXT => self.literal = Literal::Text(vec![]),
            POS | NEG => {
                self.literal = Literal::Integer {
                    negative: id == NEG,
                    magnitude: 0,
                    len: 0,
                }
            }
            SEQ | 16..=47 => {
                let (name, k) = if id == SEQ {
                    ("seq", 0)
                } else {
                    OPS[(id - 16) as usize]
                };
                let mut items = Vec::new();
                if BUILD {
                    items.reserve(k + 1);
                    items.push(Value::from(name));
                }
                self.stack.push(Frame {
                    operator: id,
                    filled: 0,
                    items,
                });
            }
            _ => {
                let form = if !BUILD {
                    Value::Null
                } else {
                    match id {
                        NIL => Value::Null,
                        FALSE | TRUE => Value::Bool(id == TRUE),
                        HOLE => json!(["hole"]),
                        INT..SYMBOL => Value::from(id as i32 - 640),
                        SYMBOL..REF => json!({"symbol":self.vocab.symbols[(id-SYMBOL) as usize]}),
                        REF..MERGE => json!({"ref":address(id)}),
                        _ => unreachable!(),
                    }
                };
                self.finish::<BUILD>(form, 0);
            }
        }
        Ok(())
    }

    pub fn document(mut self) -> Result<Value> {
        if !self.done {
            return Err("incomplete document, expected EOS".into());
        }
        let mut doc = serde_json::Map::new();
        if let Some(i) = self.split {
            doc.insert("target".into(), Value::Array(self.rows.split_off(i)));
        }
        doc.insert("context".into(), Value::Array(self.rows));
        Ok(Value::Object(doc))
    }
}

pub fn decode(ids: &[Token], v: &Vocabulary) -> Result<Value> {
    let mut s = State::new(v);
    for (i, &id) in ids.iter().enumerate() {
        s.feed(id).map_err(|err| format!("token {i}: {err}"))?;
    }
    s.document()
}

/// Check all token, grammar, address and framing constraints.
pub fn validate(ids: &[Token], v: &Vocabulary) -> Result<()> {
    let mut state = State::new(v);
    for (i, &id) in ids.iter().enumerate() {
        state
            .step::<false>(id)
            .map_err(|e| format!("token {i}: {e}"))?;
    }
    if !state.done {
        return Err("incomplete document, expected EOS".into());
    }
    Ok(())
}
