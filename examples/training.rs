//! Label preparation and constrained generation with a deterministic test scorer.
use nivra::*;

fn training_pair(record: &Value, v: &Vocabulary) -> Result<(Vec<Token>, Vec<i64>)> {
    let mut ids = encode(record, v)?;
    let mut labels: Vec<_> = ids[1..].iter().map(|&id| id as i64).collect();
    if let Some(i) = ids.iter().position(|&id| id == TURN) {
        labels[..i].fill(-100);
    }
    ids.pop();
    Ok((ids, labels))
}

fn generate(
    prompt: &Value,
    v: &Vocabulary,
    limit: usize,
    mut scores: impl FnMut(&[Token]) -> Vec<f32>,
) -> Result<Value> {
    let mut ids = prefix(prompt, v)?;
    let mut state = State::new(v);
    for &id in &ids {
        state.feed(id)?;
    }
    for _ in 0..limit {
        let logits = scores(&ids);
        if logits.len() != v.size() {
            return Err("wrong output width".into());
        }
        let id = state
            .allowed()
            .filter(|&id| logits[id as usize].is_finite())
            .max_by(|&a, &b| logits[a as usize].total_cmp(&logits[b as usize]))
            .ok_or("no legal token with a finite score")?;
        state.feed(id)?;
        ids.push(id);
        if state.done() {
            let mut document = expand(&state.document()?, v)?;
            return Ok(document["target"].take());
        }
    }
    Err("generation did not finish within the token budget".into())
}

fn main() -> Result<()> {
    let v = Vocabulary::default();
    let prompt = json!({"context":[["at","K","A"],["ask",["at","K",["hole"]]]]});
    let mut record = prompt.clone();
    record["target"] = json!(["A"]);
    let (x, y) = training_pair(&link(&record, &v)?, &v)?;
    assert!(x.ends_with(&[TURN, 1026]));
    assert!(y.ends_with(&[1026, 2]));
    assert!(y[..y.len() - 2].iter().all(|&i| i == -100));
    let (_, text_y) = training_pair(&json!({"context":["Rain on glass."]}), &v)?;
    assert_eq!(text_y.last(), Some(&2));

    // Replace this test double with the model's next-token logits.
    let answer = generate(&link(&prompt, &v)?, &v, 128, |ids| {
        let mut scores = vec![0.; v.size()];
        scores[PAD as usize] = 2.; // Illegal until EOS, so the mask must exclude it.
        let next = if ids.last() == Some(&TURN) { 1026 } else { EOS };
        scores[next as usize] = 1.;
        scores
    })?;
    assert_eq!(answer, json!(["A"]));
    println!("Input IDs: {x:?}\nLabels: {y:?}\nResolved test answer: {answer}");
    Ok(())
}
