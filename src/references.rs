use super::*;
use std::collections::HashMap;

fn worth_linking(form: &Value) -> bool {
    match form {
        Value::Number(n) => !matches!(n.as_i64(), Some(-128..=127)),
        Value::Array(a) => a[0] != "hole",
        Value::String(_) => true,
        Value::Object(o) => o.contains_key("hex"),
        _ => false,
    }
}

fn rewrite(form: &Value, table: &HashMap<&Value, Token>) -> Value {
    if let Some(&token) = table.get(form) {
        return json!({"ref":address(token)});
    }
    if let Value::Array(a) = form {
        let mut items = Vec::with_capacity(a.len());
        items.push(a[0].clone());
        items.extend(a[1..].iter().map(|f| rewrite(f, table)));
        Value::Array(items)
    } else {
        form.clone()
    }
}

/// Compress a literal document, preferring the largest match and then the first address.
pub fn link(doc: &Value, v: &Vocabulary) -> Result<Value> {
    let ids = encode(doc, v)?;
    if ids.iter().any(|t| (REF..MERGE).contains(t)) {
        return Err("link expects a literal document".into());
    }
    // Normalize alternate hex spellings once. Equal normalized forms have equal canonical IDs.
    let normalized = decode(&ids, v)?;
    let mut table = HashMap::new();
    let mut row = 0;
    let mut out = serde_json::Map::new();
    for key in ["context", "target"] {
        let Some(section) = normalized[key].as_array() else {
            continue;
        };
        let mut linked = Vec::with_capacity(section.len());
        for form in section {
            let value = rewrite(form, &table);
            if row < 256 {
                // Only the slots still visible after rewriting may be used by later rows.
                for slot in 0..slots(&value) {
                    let original = if slot == 0 { form } else { &form[slot] };
                    if worth_linking(original) {
                        table
                            .entry(original)
                            .or_insert(REF + (row * 4 + slot) as Token);
                    }
                }
            }
            linked.push(value);
            row += 1;
        }
        out.insert(key.to_owned(), Value::Array(linked));
    }
    Ok(Value::Object(out))
}

struct Budget {
    forms: usize,
    string_bytes: usize,
}

fn visit<'a>(
    mut form: &'a Value,
    rows: &[&'a Value],
    depth: usize,
    budget: &mut Budget,
) -> Result<Value> {
    if depth > 128 || budget.forms == 0 {
        return Err("expansion exceeds node or depth limit".into());
    }
    budget.forms -= 1;
    // Validation guarantees references move strictly backwards.
    while form.get("ref").is_some() {
        let (r, s) = codec::reference(form)?;
        form = if s == 0 { rows[r] } else { &rows[r][s] };
    }
    if let Value::Array(a) = form {
        let mut items = vec![a[0].clone()];
        for arg in &a[1..] {
            items.push(visit(arg, rows, depth + 1, budget)?);
        }
        return Ok(Value::Array(items));
    }
    let bytes = match form {
        Value::String(s) => s.len(),
        Value::Object(o) => o.values().filter_map(Value::as_str).map(str::len).sum(),
        _ => 0,
    };
    budget.string_bytes = budget
        .string_bytes
        .checked_sub(bytes)
        .ok_or("expanded text exceeds 64 MiB")?;
    Ok(form.clone())
}

/// Resolve references without executing operators. Limits guard against explosive copying.
pub fn expand(doc: &Value, v: &Vocabulary) -> Result<Value> {
    encode(doc, v)?;
    let mut budget = Budget {
        forms: 100_000,
        string_bytes: 64 * 1024 * 1024,
    };
    let mut rows = Vec::new();
    let mut out = serde_json::Map::new();
    for key in ["context", "target"] {
        let Some(section) = doc[key].as_array() else {
            continue;
        };
        let mut expanded = Vec::new();
        for form in section {
            expanded.push(visit(form, &rows, 0, &mut budget)?);
            rows.push(form);
        }
        out.insert(key.to_owned(), Value::Array(expanded));
    }
    Ok(Value::Object(out))
}
