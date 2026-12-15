use nivra::*;
use std::io::{self, Read, Write};
use std::{env, fs, process::ExitCode};

const USAGE: &str = "Nivra 1 — read stdin, write stdout
Usage: nivra [--vocab FILE] COMMAND
  encode    JSON document -> IDs
  prefix    JSON document -> prompt ending at TURN
  link      literal JSON -> linked JSON (alias: compress)
  decode    IDs -> JSON document
  expand    IDs -> JSON with references resolved
  validate  IDs -> validity report, nonzero exit on error
  text      arbitrary bytes -> IDs
  untext    single text document IDs -> bytes
  info      vocabulary size and SHA-256 fingerprint
  learn [--merges N] [--symbols FILE]  training lines -> vocabulary (alias: build)";

fn read(path: &str) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn stdin() -> Result<Vec<u8>> {
    let mut data = Vec::new();
    io::stdin()
        .lock()
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    Ok(data)
}

fn run() -> Result<()> {
    let mut args = env::args().skip(1).peekable();
    let mut vocab = None;
    let mut count = None;
    let mut symbols = None;
    let mut command = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--vocab" if vocab.is_none() => {
                vocab = Some(args.next().ok_or("missing vocabulary path")?)
            }
            "--merges" if count.is_none() => {
                count = Some(
                    args.next()
                        .ok_or("missing count")?
                        .parse::<usize>()
                        .map_err(|_| "invalid merge count")?,
                )
            }
            "--symbols" if symbols.is_none() => {
                symbols = Some(args.next().ok_or("missing symbols path")?)
            }
            _ if !arg.starts_with('-') && command.is_none() => command = Some(arg),
            _ => return Err(format!("unexpected argument {arg}")),
        }
    }
    let cmd = command.as_deref().ok_or(USAGE)?;
    if matches!(cmd, "learn" | "build") {
        if vocab.is_some() {
            return Err("learn creates a fresh vocabulary, omit --vocab".into());
        }
        let names = match symbols {
            Some(path) => serde_json::from_slice(&read(&path)?).map_err(|e| e.to_string())?,
            None => vec![],
        };
        println!(
            "{}",
            Vocabulary::learn(&stdin()?, count.unwrap_or(128), names)?.to_json()
        );
        return Ok(());
    }
    if count.is_some() || symbols.is_some() {
        return Err("only learn takes --merges or --symbols".into());
    }
    let v = match vocab {
        Some(path) => Vocabulary::from_json(&read(&path)?)?,
        None => Vocabulary::default(),
    };
    let out = match cmd {
        "info" => json!({"size":v.size(),"sha256":v.fingerprint()}).to_string(),
        "text" => serde_json::to_string(&encode_text(&stdin()?, &v)).unwrap(),
        "link" | "compress" | "encode" | "prefix" => {
            let doc: Value = serde_json::from_slice(&stdin()?).map_err(|e| e.to_string())?;
            match cmd {
                "encode" => serde_json::to_string(&encode(&doc, &v)?).unwrap(),
                "prefix" => serde_json::to_string(&prefix(&doc, &v)?).unwrap(),
                _ => link(&doc, &v)?.to_string(),
            }
        }
        "decode" | "expand" | "validate" | "untext" => {
            let ids: Vec<Token> = serde_json::from_slice(&stdin()?).map_err(|e| e.to_string())?;
            match cmd {
                "validate" => {
                    validate(&ids, &v)?;
                    json!({"valid":true,"tokens":ids.len()}).to_string()
                }
                "untext" => {
                    return io::stdout()
                        .lock()
                        .write_all(&decode_text(&ids, &v)?)
                        .map_err(|e| e.to_string())
                }
                "expand" => expand(&decode(&ids, &v)?, &v)?.to_string(),
                _ => decode(&ids, &v)?.to_string(),
            }
        }
        _ => return Err(format!("unknown command {cmd}\n{USAGE}")),
    };
    writeln!(io::stdout().lock(), "{out}").map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("nivra: {err}");
            ExitCode::from(2)
        }
    }
}
