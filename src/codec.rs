use super::*;

fn emit_integer(number: &serde_json::Number, ids: &mut Vec<Token>) -> Result<()> {
    if let Some(n @ -128..=127) = number.as_i64() {
        ids.push((640 + n) as Token);
        return Ok(());
    }
    let s = number.as_str();
    let magnitude = s
        .trim_start_matches('-')
        .parse::<u128>()
        .map_err(|_| "expected an integer of at most 128 magnitude bits")?;
    ids.push(if s.starts_with('-') { NEG } else { POS });
    ids.extend(
        magnitude
            .to_be_bytes()
            .into_iter()
            .skip_while(|&x| x == 0)
            .map(|b| BYTE + b as Token),
    );
    ids.push(END);
    Ok(())
}

pub(crate) fn reference(form: &Value) -> Result<(usize, usize)> {
    let parts = form["ref"]
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("expected [row, slot]")?;
    let row = parts[0]
        .as_u64()
        .filter(|&r| r < 256)
        .ok_or("invalid row")?;
    let slot = parts[1].as_u64().filter(|&s| s < 4).ok_or("invalid slot")?;
    Ok((row as usize, slot as usize))
}

fn raw_hex(value: &Value) -> Result<Vec<u8>> {
    let s = value.as_str().ok_or("expected a hex string")?;
    let mut digits = Vec::with_capacity(s.len());
    for b in s.bytes() {
        if digits.len() % 2 == 0 && (b.is_ascii_whitespace() || b == 11) {
            continue;
        }
        digits.push(b);
    }
    hex::decode(digits).map_err(|e| e.to_string())
}

fn emit(
    form: &Value,
    v: &Vocabulary,
    rows: &[&Value],
    depth: usize,
    ids: &mut Vec<Token>,
) -> Result<()> {
    match form {
        Value::Null => ids.push(NIL),
        Value::Bool(b) => ids.push(if *b { TRUE } else { FALSE }),
        Value::Number(n) => emit_integer(n, ids)?,
        Value::String(s) => {
            ids.push(TEXT);
            ids.extend(v.tokenize(s.as_bytes()));
            ids.push(END);
        }
        Value::Object(o) if o.len() == 1 && o.contains_key("hex") => {
            ids.push(TEXT);
            ids.extend(v.tokenize(&raw_hex(&o["hex"])?));
            ids.push(END);
        }
        Value::Object(o) if o.len() == 1 && o.contains_key("symbol") => {
            ids.push(v.symbol(o["symbol"].as_str().ok_or("expected a symbol name")?)?);
        }
        Value::Object(o) if o.len() == 1 && o.contains_key("ref") => {
            let (row, slot) = reference(form)?;
            if row >= rows.len() || slot >= slots(rows[row]) {
                return Err(format!("invalid reference [{row},{slot}]"));
            }
            ids.push(REF + (row * 4 + slot) as Token);
        }
        Value::Object(_) => return Err("expected a hex, symbol or ref object".into()),
        Value::Array(a) => {
            let name = a
                .first()
                .and_then(Value::as_str)
                .ok_or("missing operator name")?;
            if name == "hole" && a.len() == 1 {
                ids.push(HOLE);
                return Ok(());
            }
            if depth >= MAX_DEPTH {
                return Err("nesting exceeds 64".into());
            }
            let op = if name == "seq" {
                SEQ
            } else {
                let i = OPS
                    .iter()
                    .position(|&(n, k)| n == name && k + 1 == a.len())
                    .ok_or_else(|| format!("unknown operator or wrong arity for {name:?}"))?;
                16 + i as Token
            };
            ids.push(op);
            for arg in &a[1..] {
                emit(arg, v, rows, depth + 1, ids)?;
            }
            if op == SEQ {
                ids.push(END);
            }
        }
    }
    Ok(())
}

fn assemble(doc: &Value, v: &Vocabulary, prompt: bool) -> Result<Vec<Token>> {
    let obj = doc.as_object().ok_or("expected a document object")?;
    if !prompt && obj.keys().any(|k| k != "context" && k != "target") {
        return Err("expected only context and optional target".into());
    }
    let mut ids = vec![BOS];
    let mut rows = Vec::new();
    for key in ["context", "target"] {
        if key == "target" {
            if prompt || !obj.contains_key(key) {
                break;
            }
            ids.push(TURN);
        }
        let section = doc[key]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| format!("{key} must be a nonempty array"))?;
        for form in section {
            emit(form, v, &rows, 0, &mut ids)?;
            if rows.len() < 256 {
                rows.push(form);
            }
        }
    }
    ids.push(if prompt { TURN } else { EOS });
    Ok(ids)
}

/// Assemble a complete document, including BOS and EOS.
pub fn encode(doc: &Value, v: &Vocabulary) -> Result<Vec<Token>> {
    assemble(doc, v, false)
}

/// Assemble only the context, ignoring any target. The result ends with TURN.
pub fn prefix(doc: &Value, v: &Vocabulary) -> Result<Vec<Token>> {
    assemble(doc, v, true)
}

/// Encode arbitrary bytes as one text row.
pub fn encode_text(data: &[u8], v: &Vocabulary) -> Vec<Token> {
    let mut ids = vec![BOS, TEXT];
    ids.extend(v.tokenize(data));
    ids.extend([END, EOS]);
    ids
}

/// Recover raw bytes, rejecting documents with other forms or a target.
pub fn decode_text(ids: &[Token], v: &Vocabulary) -> Result<Vec<u8>> {
    let doc = decode(ids, v)?;
    let rows = doc["context"].as_array().unwrap();
    if rows.len() != 1 || doc.get("target").is_some() {
        return Err("expected one text row".into());
    }
    match &rows[0] {
        Value::String(s) => Ok(s.as_bytes().to_vec()),
        Value::Object(o) if o.contains_key("hex") => raw_hex(&o["hex"]),
        _ => Err("expected a text literal".into()),
    }
}
