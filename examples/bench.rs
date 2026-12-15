//! Reproducible in-memory timings, with parsing and sample construction outside the timer.
use nivra::*;
use std::hint::black_box;
use std::time::{Duration, Instant};

fn measure<T>(label: &str, mut task: impl FnMut() -> T) {
    black_box(task());
    let mut times = Vec::new();
    for _ in 0..9 {
        let start = Instant::now();
        let mut n = 0;
        while start.elapsed() < Duration::from_millis(50) {
            black_box(task());
            n += 1;
        }
        times.push(start.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    times.sort_by(f64::total_cmp);
    println!("{label:16} {:9.2} us/op", times[4]);
}

fn main() -> Result<()> {
    let training = (0..256)
        .map(|n| {
            format!(
                "Move crate {n} from dock {} to Cold storage / Bay {}.\n",
                n % 11,
                n % 23
            )
        })
        .collect::<String>();
    let data = training.as_bytes();
    let v = Vocabulary::learn(data, 128, vec![])?;
    let mut rows = vec![];
    for n in 0..64 {
        let name = format!("crate {n}");
        let bay = format!("Cold storage / Bay {}", n % 23);
        rows.push(json!(["at", name, bay]));
        rows.push(json!(["move", name, bay, "Inspection"]));
    }
    let doc = json!({"context":rows,"target":["Inspection"]});
    let linked = link(&doc, &v)?;
    let ids = encode(&doc, &v)?;
    assert_eq!(expand(&linked, &v)?, doc);
    assert_eq!(decode(&ids, &v)?, doc);
    println!(
        "{} bytes, {} slots, {} literal IDs, {} linked IDs",
        data.len(),
        v.size(),
        ids.len(),
        encode(&linked, &v)?.len()
    );
    println!("Vocabulary SHA-256 {}", v.fingerprint());
    measure("encode", || encode(black_box(&doc), &v).unwrap());
    measure("decode", || decode(black_box(&ids), &v).unwrap());
    measure("link", || link(black_box(&doc), &v).unwrap());
    measure("validate", || validate(black_box(&ids), &v).unwrap());
    measure("tokenize", || v.tokenize(black_box(data)));
    measure("learn", || {
        Vocabulary::learn(black_box(data), 128, vec![]).unwrap()
    });
    Ok(())
}
