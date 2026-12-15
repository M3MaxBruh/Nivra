use nivra::*;

fn check(doc: &Value, v: &Vocabulary) -> Vec<Token> {
    let mut ids = encode(doc, v).unwrap();
    let mut state = State::new(v);
    for &id in &ids {
        assert!(state.accepts(id));
        state.feed(id).unwrap();
    }
    assert_eq!(state.allowed().collect::<Vec<_>>(), [PAD]);
    assert_eq!(state.document().unwrap(), *doc);
    if let Some(i) = ids.iter().position(|&t| t == TURN) {
        assert_eq!(prefix(doc, v).unwrap(), ids[..=i]);
    }
    ids.extend([PAD, PAD]);
    assert_eq!(decode(&ids, v).unwrap(), *doc);
    validate(&ids, v).unwrap();
    ids.truncate(ids.len() - 2);
    ids
}

#[test]
fn golden() {
    let v = Vocabulary::default();
    let plain = json!({"context":[["at","K","A"],["move","K","A","B"],["ask",["at","K",["hole"]]]],"target":["B"]});
    let d = link(&plain, &v).unwrap();
    assert_eq!(
        check(&d, &v),
        [1, 17, 4, 331, 5, 4, 321, 5, 21, 1025, 1026, 4, 322, 5, 24, 17, 1025, 12, 3, 1031, 2]
    );
    assert_eq!(expand(&d, &v).unwrap(), plain);
    assert_eq!(
        v.fingerprint(),
        "4d38dcde1e8cd61cf2d86fc33cf20aed1ca628f8a6b4e22487155045c21bcbe9"
    );
}

#[test]
fn integer_boundaries() {
    let v = Vocabulary::default();
    assert_eq!(
        check(&json!({"context":[-129,-128,0,127,128]}), &v),
        [1, 8, 385, 5, 512, 640, 767, 7, 384, 5, 2]
    );
    check(&json!({"context":(-256..=256).collect::<Vec<_>>()}), &v);
    for sign in ["", "-"] {
        let n: Value = serde_json::from_str(&format!("{sign}{}", u128::MAX)).unwrap();
        check(&json!({"context":[n]}), &v);
        let bad: Value = serde_json::from_str(&format!("{sign}{}0", u128::MAX)).unwrap();
        assert!(encode(&json!({"context":[bad]}), &v).is_err());
    }
}

#[test]
fn operators_and_literals() {
    let v = Vocabulary::default();
    let mut rows = vec![
        json!(null),
        json!(true),
        json!(false),
        json!(["hole"]),
        json!(["seq"]),
        json!(""),
        json!("🌙\0"),
        json!(["seq", "a", ["eq", 1, 1]]),
        json!({"hex":"ff80"}),
    ];
    for line in include_str!("../SPEC.md")
        .lines()
        .filter(|l| l.contains('('))
    {
        let mut cols = line.split('|').skip(1);
        let Some(id) = cols
            .next()
            .and_then(|s| s.trim().parse::<u16>().ok())
            .filter(|n| (16..48).contains(n))
        else {
            continue;
        };
        let Some((name, params)) = cols
            .next()
            .unwrap()
            .trim()
            .trim_matches('`')
            .split_once('(')
        else {
            continue;
        };
        let mut op = vec![Value::from(name)];
        op.extend(params.split(',').map(|_| Value::Null));
        assert_eq!(encode(&json!({"context":[op]}), &v).unwrap()[1], id);
        rows.push(Value::Array(op));
    }
    assert_eq!(rows.len(), 41);
    check(&json!({"context":rows}), &v);
}

#[test]
fn references_and_slots() {
    let v = Vocabulary::default();
    let d = json!({"context":[["seq","a","b","c","d"],["pair",{"ref":[0,3]},7]],"target":[{"ref":[1,1]},{"ref":[2,0]},{"ref":[1,0]}]});
    check(&d, &v);
    assert_eq!(
        expand(&d, &v).unwrap()["target"],
        json!(["c", "c", ["pair", "c", 7]])
    );
    let mut rows = vec![json!(1); 255];
    rows.extend([json!(["rel", 0, 0, 0]), json!(1), json!({"ref":[255,3]})]);
    let ids = check(&json!({"context":rows}), &v);
    assert_eq!(ids[ids.len() - 2], 2047);
    let mut state = State::new(&v);
    for id in prefix(&json!({"context":[["at","x","y"],"z"]}), &v).unwrap() {
        state.feed(id).unwrap();
    }
    assert_eq!(
        state.allowed().filter(|&i| i >= 1024).collect::<Vec<_>>(),
        [1024, 1025, 1026, 1028]
    );
    assert!(state.feed(1027).is_err());
    state.feed(1026).unwrap();
    state.feed(EOS).unwrap();
    assert!(state.done());
}

#[test]
fn example_lengths_and_compatibility() {
    let doc: Value = serde_json::from_str(include_str!("../examples/route.json")).unwrap();
    let v = Vocabulary::learn(
        include_bytes!("../examples/train.txt"),
        128,
        serde_json::from_str(include_str!("../examples/symbols.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        v.fingerprint(),
        "1daa6cc9fad178a30eaa39c63a7071d54e720eddc2eccb92262f70b5d8370c3f"
    );
    check(
        &serde_json::from_str(include_str!("../examples/sensor.json")).unwrap(),
        &v,
    );
    for (v, expected) in [(Vocabulary::default(), (147, 88)), (v, (51, 36))] {
        let plain = expand(&doc, &v).unwrap();
        assert_eq!(link(&plain, &v).unwrap(), doc);
        assert_eq!((check(&plain, &v).len(), check(&doc, &v).len()), expected);
    }
}

#[test]
fn invalid_assembly() {
    let v = Vocabulary::default();
    let cases = json!([1.5,[],["bad"],["at",1],["hole",0],{"ref":[0,1]},{"ref":[0,-1]},{"ref":[0,4]},{"ref":[1,0]},{"ref":[false,0]},{"symbol":"missing"},{"hex":"xy"},{}]);
    for bad in cases.as_array().unwrap() {
        assert!(encode(&json!({"context":[0,bad]}), &v).is_err(), "{bad}");
    }
    for bad in [
        json!({}),
        json!({"context":[]}),
        json!({"context":[1],"target":[]}),
        json!({"context":[1],"extra":[1]}),
        json!({"context":vec![1;257],"target":[{"ref":[256,0]}]}),
    ] {
        assert!(encode(&bad, &v).is_err());
    }
}

#[test]
fn malformed_streams() {
    let v = Vocabulary::default();
    let bad: &[&[Token]] = &[
        &[],
        &[1],
        &[1, 2],
        &[1, 9, 3, 2],
        &[1, 9, 3, 3],
        &[1, 0],
        &[1, 9, 2, 1],
        &[1, 6, 2],
        &[1, 17, 9, 2],
        &[1, 4, 3, 5, 2],
        &[1, 4, 2048, 5, 2],
        &[1, 256, 2],
        &[1, 768, 2],
        &[1, 1024, 2],
        &[1, 9, 1025, 2],
        &[1, 9, 5],
        &[1, 48, 2],
        &[1, 7, 256, 384, 5, 2],
        &[1, 7, 383, 5, 2],
        &[1, 8, 384, 5, 2],
        &[1, 65535, 2],
        &[1, 6, 9, 5, 1024, 1029, 2],
    ];
    for ids in bad {
        assert!(
            decode(ids, &v).is_err() && validate(ids, &v).is_err(),
            "{ids:?}"
        );
    }
    let over = [vec![1, 7], vec![511; 17], vec![5, 2]].concat();
    assert!(validate(&over, &v).is_err());
}

#[test]
fn limits() {
    let v = Vocabulary::default();
    let mut form = json!(0);
    for _ in 0..64 {
        form = json!(["not", form]);
    }
    check(&json!({"context":[form]}), &v);
    assert!(encode(&json!({"context":[["not",form]]}), &v).is_err());
    assert!(validate(&[vec![1], vec![31; 65], vec![640, 2]].concat(), &v).is_err());
    let mut rows = vec![json!("X")];
    for i in 0..20 {
        rows.push(json!(["pair",{"ref":[i,0]},{"ref":[i,0]}]));
    }
    assert!(expand(&json!({"context":rows}), &v).is_err());
}

fn random(seed: &mut u64, n: usize) -> usize {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    (*seed >> 32) as usize % n
}

#[test]
fn linking_is_causal_and_lossless() {
    let mut seed = 19;
    let v = Vocabulary::learn(b"aaab\naaab\n", 128, vec![]).unwrap();
    for _ in 0..100 {
        let mut rows = json!([null,false,true,1,0,-235,"aaab","1",{"hex":"ff"},["seq"],["hole"]])
            .as_array()
            .unwrap()
            .clone();
        for _ in 0..15 {
            rows.push(json!([
                "pair",
                rows[random(&mut seed, rows.len())],
                rows[random(&mut seed, rows.len())]
            ]));
        }
        let target: Vec<_> = (0..10)
            .map(|_| &rows[random(&mut seed, rows.len())])
            .collect();
        let raw = json!({"context":rows,"target":target});
        let linked = link(&raw, &v).unwrap();
        assert_eq!(
            linked["context"],
            link(&json!({"context":rows}), &v).unwrap()["context"]
        );
        assert_eq!(expand(&linked, &v).unwrap(), raw);
        assert!(check(&linked, &v).len() <= encode(&raw, &v).unwrap().len());
    }
}

#[test]
fn vocabulary_roundtrip_and_ties() {
    let v = Vocabulary::learn(b"abab\nabab", 2, vec!["name".into(), "🌙é\u{7f}".into()]).unwrap();
    assert_eq!(
        check(&json!({"context":[{"symbol":"name"},"abab"]}), &v),
        [1, 768, 4, 2049, 5, 2]
    );
    assert_eq!(
        v.to_json(),
        r#"{"merges":[[353,354],[2048,2048]],"symbols":["name","\ud83c\udf19\u00e9\u007f"],"version":1}"#
    );
    assert_eq!(
        Vocabulary::from_json(v.to_json().as_bytes())
            .unwrap()
            .fingerprint(),
        v.fingerprint()
    );
    assert_eq!(
        Vocabulary::learn(b"aaaaa", 1, vec![])
            .unwrap()
            .tokenize(b"aaaaa"),
        [2048, 2048, 353]
    );
    assert_eq!(
        Vocabulary::learn(b"xyabxyab", 1, vec![])
            .unwrap()
            .tokenize(b"ab"),
        [2048]
    );
    assert_eq!(
        decode(&[1, 4, 353, 354, 5, 2], &v).unwrap(),
        json!({"context":["ab"]})
    );
}

#[test]
fn invalid_vocabulary() {
    for pairs in [
        vec![[0, 1]],
        vec![[2048, 2048]],
        vec![[256, 257]; 2],
        std::iter::once([256, 256])
            .chain((2048..2056).map(|i| [i, i]))
            .collect(),
    ] {
        assert!(Vocabulary::new(vec![], pairs).is_err());
    }
    for names in [
        vec!["a".into(), "a".into()],
        vec!["".into()],
        vec!["a".into(); 257],
    ] {
        assert!(Vocabulary::new(names, vec![]).is_err());
    }
    assert!(Vocabulary::from_json(br#"{"version":2,"symbols":[],"merges":[]}"#).is_err());
}

#[test]
fn bpe_against_rank_passes() {
    let mut seed = 617;
    let mut samples: Vec<_> = (0..50)
        .map(|_| {
            (0..80)
                .map(|_| random(&mut seed, 5) as u8)
                .chain([10])
                .collect::<Vec<_>>()
        })
        .collect();
    let v = Vocabulary::learn(&samples.concat(), 128, vec![]).unwrap();
    samples.reverse();
    assert_eq!(
        v.to_json(),
        Vocabulary::learn(&samples.concat(), 128, vec![])
            .unwrap()
            .to_json()
    );
    let meta: Value = serde_json::from_str(&v.to_json()).unwrap();
    let merges: Vec<[Token; 2]> = serde_json::from_value(meta["merges"].clone()).unwrap();
    samples.extend([(0..=255).collect(), vec![]]);
    for bytes in samples {
        let mut expected: Vec<Token> = bytes.iter().map(|&b| 256 + b as Token).collect();
        for (i, pair) in merges.iter().enumerate() {
            let mut out = vec![];
            let mut tail = expected.as_slice();
            while !tail.is_empty() {
                if tail.starts_with(pair) {
                    out.push(2048 + i as Token);
                    tail = &tail[2..];
                } else {
                    out.push(tail[0]);
                    tail = &tail[1..];
                }
            }
            expected = out;
        }
        assert_eq!(v.tokenize(&bytes), expected);
        assert_eq!(decode_text(&encode_text(&bytes, &v), &v).unwrap(), bytes);
    }
}
