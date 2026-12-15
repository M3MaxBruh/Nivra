use nivra::*;

fn main() -> Result<()> {
    let doc: Value = serde_json::from_str(include_str!("route.json")).unwrap();
    let base = Vocabulary::default();
    let plain = expand(&doc, &base)?;
    let learned = Vocabulary::learn(include_bytes!("train.txt"), 128, vec![])?;
    println!("Vocabulary  Form        Prompt   Answer   Total");
    for (name, v) in [("base", &base), ("learned", &learned)] {
        for (label, record) in [("literal", &plain), ("linked", &doc)] {
            let ids = encode(record, v)?;
            assert_eq!(expand(&decode(&ids, v)?, v)?, plain);
            let prompt = prefix(record, v)?.len();
            println!(
                "{name:11} {label:10} {prompt:7} {:8} {:7}",
                ids.len() - prompt,
                ids.len()
            );
        }
    }
    println!("Prompt includes BOS and TURN. Answer includes EOS.");
    println!("Resolved answer: {}", plain["target"][0]);
    Ok(())
}
