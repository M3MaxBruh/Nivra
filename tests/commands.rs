use nivra::*;
use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &[u8], ok: bool) -> Vec<u8> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nivra"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(
        result.status.code(),
        Some(if ok { 0 } else { 2 }),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    if !ok {
        assert!(result.stdout.is_empty());
        assert!(!result.stderr.is_empty());
    }
    result.stdout
}

fn cli(cmd: &str, input: &[u8]) -> Vec<u8> {
    run(&[cmd], input, true)
}

#[test]
fn binary_text() {
    let mut data: Vec<_> = (0..=255).collect();
    data.extend(b"\r\n\0");
    assert_eq!(cli("untext", &cli("text", &data)), data);
}

#[test]
fn structured_commands() {
    let doc = include_bytes!("../examples/route.json");
    let ids = cli("encode", doc);
    let parsed: Value = serde_json::from_slice(doc).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&cli("decode", &ids)).unwrap(),
        parsed
    );
    assert_eq!(cli("link", &cli("expand", &ids)), cli("decode", &ids));
    assert_eq!(cli("compress", &cli("expand", &ids)), cli("decode", &ids));
    assert_eq!(
        serde_json::from_slice::<Value>(&cli("validate", &ids)).unwrap(),
        json!({"tokens":88,"valid":true})
    );
    let mut full: Vec<Token> = serde_json::from_slice(&ids).unwrap();
    full.truncate(full.len() - 2);
    assert_eq!(
        serde_json::from_slice::<Vec<Token>>(&cli("prefix", doc)).unwrap(),
        full
    );
}

#[test]
fn learn_and_reload() {
    let raw = run(
        &[
            "build",
            "--merges",
            "128",
            "--symbols",
            "examples/symbols.json",
        ],
        include_bytes!("../examples/train.txt"),
        true,
    );
    let v = Vocabulary::from_json(&raw).unwrap();
    assert_eq!(v.size(), 2113);
    assert_eq!(
        v.fingerprint(),
        "1daa6cc9fad178a30eaa39c63a7071d54e720eddc2eccb92262f70b5d8370c3f"
    );
}

#[test]
fn bad_inputs_exit_with_error() {
    for ids in [
        "[1,0,2]",
        "[1,-1,2]",
        "[true,9,2]",
        "[1,9,65536]",
        "[1,9,2.0]",
        "{}",
    ] {
        run(&["validate"], ids.as_bytes(), false);
    }
    run(&["untext"], b"[1,9,2]", false);
    run(&["learn", "--merges", "30721"], b"", false);
    run(&["encode"], br#"{"context":[1.5]}"#, false);
}
