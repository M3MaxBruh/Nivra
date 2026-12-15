use crate::{Result, Token, BYTE, INT, MERGE, SYMBOL};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt::Write;

type Pair = [Token; 2];
const MAX_MERGES: usize = 32768 - MERGE as usize;

/// A fixed symbol table and ranked byte-pair rules. The default is the base vocabulary.
#[derive(Default, Debug)]
pub struct Vocabulary {
    pub(crate) symbols: Vec<String>,
    symbol_ids: HashMap<String, Token>,
    merges: Vec<Pair>,
    pieces: Vec<Vec<u8>>,
    ranks: HashMap<Pair, Token>,
}

impl Vocabulary {
    pub fn new(symbols: Vec<String>, merges: Vec<Pair>) -> Result<Self> {
        if symbols.len() > 256 || merges.len() > MAX_MERGES {
            return Err("at most 256 symbols and 30720 merges are allowed".into());
        }
        let mut v = Self {
            symbols,
            ..Self::default()
        };
        for (i, name) in v.symbols.iter().enumerate() {
            if name.is_empty()
                || v.symbol_ids
                    .insert(name.clone(), SYMBOL + i as Token)
                    .is_some()
            {
                return Err("symbols must be nonempty and unique".into());
            }
        }
        for pair in merges {
            v.add(pair)?;
        }
        Ok(v)
    }

    fn add(&mut self, pair: Pair) -> Result<()> {
        let id = self.size() as Token;
        let mut bytes = Vec::new();
        for part in pair {
            match part {
                BYTE..INT => bytes.push((part - BYTE) as u8),
                MERGE.. if part < id => bytes.extend_from_slice(self.piece(part)),
                _ => return Err(format!("invalid merge at ID {id}")),
            }
        }
        if bytes.len() > 256 || self.ranks.contains_key(&pair) {
            return Err(format!("oversized or duplicate merge at ID {id}"));
        }
        self.ranks.insert(pair, id);
        self.pieces.push(bytes);
        self.merges.push(pair);
        Ok(())
    }

    pub fn size(&self) -> usize {
        MERGE as usize + self.merges.len()
    }

    pub(crate) fn piece(&self, id: Token) -> &[u8] {
        &self.pieces[(id - MERGE) as usize]
    }

    pub(crate) fn symbol(&self, name: &str) -> Result<Token> {
        self.symbol_ids
            .get(name)
            .copied()
            .ok_or_else(|| format!("unknown symbol {name:?}"))
    }

    pub fn from_json(data: &[u8]) -> Result<Self> {
        let mut obj: serde_json::Map<String, Value> =
            serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if obj.len() != 3 || obj.get("version").and_then(Value::as_u64) != Some(1) {
            return Err("expected a Nivra 1 vocabulary".into());
        }
        let symbols = obj.remove("symbols").ok_or("missing symbols")?;
        let merges = obj.remove("merges").ok_or("missing merges")?;
        Self::new(
            serde_json::from_value(symbols).map_err(|e| e.to_string())?,
            serde_json::from_value(merges).map_err(|e| e.to_string())?,
        )
    }

    /// Compact, ASCII-only JSON, including surrogate pairs for non-BMP symbols.
    pub fn to_json(&self) -> String {
        let json = json!({"merges":self.merges,"symbols":self.symbols,"version":1}).to_string();
        let mut out = String::with_capacity(json.len());
        for c in json.encode_utf16() {
            if c < 127 {
                out.push(c as u8 as char);
            } else {
                write!(out, "\\u{c:04x}").unwrap();
            }
        }
        out
    }

    pub fn fingerprint(&self) -> String {
        hex::encode(Sha256::digest(self.to_json()))
    }

    /// Return the canonical text pieces without TEXT and END.
    pub fn tokenize(&self, bytes: &[u8]) -> Vec<Token> {
        let mut ids: Vec<_> = bytes.iter().map(|&b| BYTE + b as Token).collect();
        let n = ids.len();
        if self.merges.is_empty() || n < 2 {
            return ids;
        }

        // Keep original indices stable so ties favor the leftmost live pair.
        let mut prev: Vec<_> = (0..n).map(|i| i.wrapping_sub(1)).collect();
        let mut next: Vec<_> = (1..=n).collect();
        let candidate = |i: usize, ids: &[Token], next: &[usize]| {
            if i >= n || next[i] >= n {
                return None;
            }
            self.ranks
                .get(&[ids[i], ids[next[i]]])
                .map(|&rank| Reverse((rank, i)))
        };
        let mut queue: BinaryHeap<_> = (0..n).filter_map(|i| candidate(i, &ids, &next)).collect();
        while let Some(Reverse((rank, i))) = queue.pop() {
            let j = next[i];
            // Each rank has exactly one pair. Ignore stale heap entries.
            if j == n || self.merges[(rank - MERGE) as usize] != [ids[i], ids[j]] {
                continue;
            }
            ids[i] = rank;
            ids[j] = 0;
            next[i] = next[j];
            if next[i] < n {
                prev[next[i]] = i;
            }
            for k in [prev[i], i] {
                if let Some(pair) = candidate(k, &ids, &next) {
                    queue.push(pair);
                }
            }
        }
        ids.retain(|&id| id != 0);
        ids
    }

    /// Fit at most 'count' merges. Each LF-terminated line is an independent sample.
    pub fn learn(data: &[u8], count: usize, symbols: Vec<String>) -> Result<Self> {
        if count > MAX_MERGES {
            return Err("expected at most 30720 merges".into());
        }
        let mut v = Self::new(symbols, vec![])?;
        let mut unique = HashMap::new();
        for line in data.split_inclusive(|&b| b == b'\n') {
            *unique.entry(line).or_insert(0usize) += 1;
        }
        let mut lines: Vec<_> = unique
            .into_iter()
            .map(|(line, n)| (v.tokenize(line), n))
            .collect();
        let mut widths = vec![1usize; MERGE as usize];
        let mut counts = HashMap::<Pair, usize>::new();
        for _ in 0..count {
            counts.clear();
            for (line, weight) in &lines {
                for pair in line.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    if widths[a as usize] + widths[b as usize] <= 256 {
                        *counts.entry([a, b]).or_default() += weight;
                    }
                }
            }
            let Some((&pair, &freq)) = counts.iter().max_by_key(|&(&pair, &n)| (n, Reverse(pair)))
            else {
                break;
            };
            if freq < 2 {
                break;
            }
            let new = v.size() as Token;
            v.add(pair)?;
            widths.push(v.piece(new).len());
            for (line, _) in &mut lines {
                let mut end = 0;
                for i in 0..line.len() {
                    if end > 0 && line[end - 1] == pair[0] && line[i] == pair[1] {
                        line[end - 1] = new;
                    } else {
                        line[end] = line[i];
                        end += 1;
                    }
                }
                line.truncate(end);
            }
        }
        Ok(v)
    }
}
