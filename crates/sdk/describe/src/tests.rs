use super::*;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Op {
    Say(String),
    Pay { to: u64, amount: u128 },
}

fn describe(op: &Op) -> Description {
    match op {
        Op::Say(text) => Description {
            title: format!("Say · {text}"),
            fields: vec![field("text", Value::text(text))],
        },
        Op::Pay { to, amount } => Description {
            title: "Pay".into(),
            fields: vec![
                field("to", Value::Account(*to)),
                field(
                    "amount",
                    Value::Amount {
                        value: *amount,
                        decimals: 2,
                    },
                ),
                field(
                    "parts",
                    Value::List(vec![Value::bytes(&[7; 100]), Value::Time(1)]),
                ),
            ],
        },
    }
}

fn by_trait(op: &[u8]) -> Option<Description> {
    (op == [0xff]).then(|| Description {
        title: "Asked by a trait".into(),
        fields: Vec::new(),
    })
}

fn counts(op: &Op) -> bool {
    matches!(op, Op::Pay { .. })
}

#[test]
fn an_op_a_program_takes_by_a_trait_is_told_too() {
    let told = answer(&[0xff], describe, counts, by_trait, Said::tell).unwrap();
    assert_eq!(Said::told(&told), by_trait(&[0xff]).map(Said::from));
}

#[test]
fn an_op_round_trips_to_its_description() {
    let op = Op::Pay {
        to: 3,
        amount: 1250,
    };
    let said = borsh::to_vec(&op).unwrap();
    let told = answer(&said, describe, exports::none_counts, by_trait, Said::tell).unwrap();
    assert_eq!(Said::told(&told), Some(describe(&op).into()));
    let first = answer(&said, describe, counts, by_trait, exports::first).unwrap();
    assert_eq!(Description::decode(&first), Some(describe(&op)));
    assert_eq!(answer(&[9], describe, counts, by_trait, Said::tell), None);
    let mut long = borsh::to_vec(&Op::Say("hi".into())).unwrap();
    long.push(0);
    assert_eq!(answer(&long, describe, counts, by_trait, Said::tell), None);
}

#[test]
fn an_op_counts_as_its_program_says_and_a_module_built_before_that_says_none_does() {
    #[derive(BorshSerialize)]
    struct ToldBefore {
        title: String,
        fields: Vec<Vec<u8>>,
    }
    let tell = |op: Op| {
        let op = borsh::to_vec(&op).unwrap();
        let told = answer(&op, describe, counts, by_trait, Said::tell).unwrap();
        Said::told(&told).unwrap().counts
    };
    assert!(tell(Op::Pay { to: 3, amount: 1 }));
    assert!(!tell(Op::Say("hi".into())));
    let before = abi::encode(&ToldBefore {
        title: "Pay".into(),
        fields: Vec::new(),
    });
    assert!(!Said::told(&before).unwrap().counts);
}

#[test]
fn a_reader_shows_a_later_kind_as_the_first_kinds_say_it_beside_the_fields_around_it() {
    #[derive(BorshSerialize)]
    struct LaterField {
        label: String,
        value: Value,
        later: Option<Vec<u8>>,
        note: u64,
    }
    #[derive(BorshSerialize)]
    struct LaterTold {
        title: String,
        fields: Vec<Vec<u8>>,
        counts: bool,
        note: u64,
    }
    let field_of = |label: &str, value: Value, later: Option<Vec<u8>>| {
        abi::encode(&LaterField {
            label: label.into(),
            value,
            later,
            note: 7,
        })
    };
    let runs = Value::List(vec![Value::Program("chat".into()), Value::bytes(&[1, 2])]);
    let known = Some(abi::encode(&Value::Account(4)));
    let told = abi::encode(&LaterTold {
        title: "Pay".into(),
        fields: vec![
            field_of("to", Value::Account(3), None),
            field_of("runs", runs.clone(), Some(vec![200, 1, 2, 3])),
            field_of("by", Value::text("ada"), known),
        ],
        counts: true,
        note: 9,
    });
    let expected = Description {
        title: "Pay".into(),
        fields: vec![
            field("to", Value::Account(3)),
            field("runs", runs),
            field("by", Value::Account(4)),
        ],
    };
    let expected = Said {
        description: expected,
        counts: true,
    };
    assert_eq!(Said::told(&told), Some(expected));
}

#[test]
fn bytes_keep_their_length_and_a_short_preview() {
    assert_eq!(
        Value::bytes(&[1, 2]),
        Value::Bytes {
            len: 2,
            preview: vec![1, 2]
        }
    );
    let mut long = vec![7; 100];
    long[98] = 8;
    assert_eq!(
        Value::bytes(&long),
        Value::Bytes {
            len: 100,
            preview: [vec![7; 8], vec![8, 7]].concat()
        }
    );
}

#[test]
fn a_description_nests_lists_only_so_deep() {
    let nest = |depth: u32| {
        let mut value = Value::Time(1);
        for _ in 0..depth {
            value = Value::List(vec![value]);
        }
        Description {
            title: "t".into(),
            fields: vec![field("f", value)],
        }
    };
    let ok = nest(MAX_DEPTH);
    assert_eq!(Description::decode(&borsh::to_vec(&ok).unwrap()), Some(ok));
    assert_eq!(
        Description::decode(&borsh::to_vec(&nest(MAX_DEPTH + 1)).unwrap()),
        None
    );
    let mut bomb = vec![1, 0, 0, 0, b't', 1, 0, 0, 0, 1, 0, 0, 0, b'f'];
    for _ in 0..1 << 16 {
        bomb.extend([8, 1, 0, 0, 0]);
    }
    assert_eq!(Description::decode(&bomb), None);
    let ok = nest(MAX_DEPTH);
    assert_eq!(Description::decode(&borsh::to_vec(&ok).unwrap()), Some(ok));
}

#[allow(dead_code)]
#[derive(BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum Retired {
    Say(String),
    Pay { to: u64, amount: u128 } = 2,
    Tip(u64),
}

#[allow(dead_code)]
#[derive(BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum KindWithItsFirstTagRetired {
    Later = 1,
}

#[allow(dead_code)]
#[derive(BorshSchema)]
enum CarriesAKindWithTagZeroRetired {
    Plain,
    Kinded(KindWithItsFirstTagRetired),
    Last { kind: KindWithItsFirstTagRetired },
}

#[test]
fn variants_read_in_tag_order() {
    assert_eq!(variants::<Op>(), ["Say", "Pay"]);
}

#[test]
fn a_retired_tag_reads_as_a_dash_between_the_variants_around_it() {
    assert_eq!(variants::<Retired>(), ["Say", "-", "Pay", "Tip"]);
}

#[test]
fn a_live_variant_carrying_an_enum_whose_tag_zero_is_retired_still_reads_by_name() {
    assert_eq!(
        variants::<CarriesAKindWithTagZeroRetired>(),
        ["Plain", "Kinded", "Last"]
    );
}

fn engine() -> wasmtime::Engine {
    let mut config = wasmtime::Config::new();
    config.consume_fuel(true);
    wasmtime::Engine::new(&config).unwrap()
}

fn module(wat: &str) -> Vec<u8> {
    wat::parse_str(wat).unwrap()
}

fn answering(data: &str, body: &str) -> Vec<u8> {
    module(&format!(
        r#"(module
            (memory (export "memory") 1)
            (data (i32.const 1024) "{data}")
            (func (export "alloc") (param i32) (result i32) i32.const 0)
            (func (export "describe") (param i32 i32) (result i64) {body}))"#
    ))
}

const HI: &str = "\\02\\00\\00\\00hi\\00\\00\\00\\00";

#[test]
fn a_section_is_read_out_of_a_program_and_run() {
    let engine = engine();
    let section = answering(HI, "i64.const 0x4000000000a");
    let mut program = module("(module)");
    let name = SECTION.as_bytes();
    let mut body = vec![name.len() as u8];
    body.extend_from_slice(name);
    body.extend_from_slice(&section);
    program.push(0);
    let mut size = body.len();
    while size >= 0x80 {
        program.push((size as u8 & 0x7f) | 0x80);
        size >>= 7;
    }
    program.push(size as u8);
    program.extend_from_slice(&body);
    assert_eq!(crate::section(&program, SECTION), Some(&section[..]));
    assert_eq!(crate::section(&program, WARNING_SECTION), None);
    assert_eq!(crate::section(&module("(module)"), SECTION), None);
    assert_eq!(crate::section(b"not wasm", SECTION), None);

    let compiled = host::compile(&engine, &section).unwrap();
    let said = host::run(&engine, &compiled, &[1, 2, 3]).unwrap();
    assert_eq!(said.description.title, "hi");
}

#[test]
fn a_module_is_asked_to_tell_and_only_one_built_before_that_to_describe() {
    let engine = engine();
    let told = module(
        r#"(module
            (memory (export "memory") 1)
            (data (i32.const 1024) "\02\00\00\00hi\00\00\00\00")
            (func (export "alloc") (param i32) (result i32) i32.const 4096)
            (func (export "tell") (param i32 i32) (result i64) i64.const 0x4000000000a)
            (func (export "describe") (param i32 i32) (result i64) i64.const 0))"#,
    );
    let compiled = host::compile(&engine, &told).unwrap();
    let said = host::run(&engine, &compiled, &[1, 2, 3]).unwrap();
    assert_eq!(said.description.title, "hi");
}

#[test]
fn a_long_sentence_of_a_warning_is_shown_to_its_end() {
    let sentence = "Mac에서는 집 네트워크에도 접속할 수 있습니다. ".repeat(20);
    let warned = Description::warning([("ko", vec![say![Value::Account(7), sentence.as_str()]])]);
    let Value::List(lines) = &warned.fields[0].value else {
        panic!("{warned:?}");
    };
    let [Value::List(parts)] = lines.as_slice() else {
        panic!("{lines:?}");
    };
    let [Value::Account(7), words @ ..] = parts.as_slice() else {
        panic!("{parts:?}");
    };
    let shown = words.iter().map(|part| match part {
        Value::Text(text) => text.chars().take(SHOWN).collect::<String>(),
        other => panic!("{other:?}"),
    });
    assert_eq!(shown.collect::<String>(), sentence);
}

#[test]
fn a_warning_says_what_happens_then_what_follows_in_each_language_by_its_tag() {
    let warned = Description::warning([
        (
            "en",
            vec![
                around(format!("{DRAWN} goes"), &[Value::Account(7)]),
                say!["For good."],
            ],
        ),
        ("ko", vec![say![Value::Account(7), " 계정이 사라집니다"]]),
    ]);
    let line = |parts: Vec<Value>| Value::List(parts);
    assert_eq!(
        warned.fields,
        [
            field(
                "en",
                Value::List(vec![
                    line(vec![Value::Account(7), Value::text(" goes")]),
                    line(vec![Value::text("For good.")]),
                ])
            ),
            field(
                "ko",
                Value::List(vec![line(vec![
                    Value::Account(7),
                    Value::text(" 계정이 사라집니다"),
                ])])
            ),
        ]
    );
    let sent = borsh::to_vec(&warned).unwrap();
    assert_eq!(borsh::from_slice::<Description>(&sent).unwrap(), warned);
    let said = Said::from(warned);
    assert_eq!(Said::told(&said.clone().tell()), Some(said));
}

#[test]
fn a_hostile_section_describes_nothing() {
    let engine = engine();
    let runs = |section: Vec<u8>| {
        host::compile(&engine, &section)
            .and_then(|compiled| host::run(&engine, &compiled, &[1, 2, 3]))
    };
    assert_eq!(runs(answering("", "(loop (br 0)) i64.const 0")), None);
    let huge = module(
        r#"(module
            (memory (export "memory") 1)
            (func (export "alloc") (param i32) (result i32)
                (drop (memory.grow (i32.const 4096))) i32.const 0)
            (func (export "describe") (param i32 i32) (result i64) i64.const 0))"#,
    );
    assert_eq!(runs(huge), None);
    let declared = module(
        r#"(module (memory (export "memory") 2000)
            (func (export "alloc") (param i32) (result i32) i32.const 0)
            (func (export "describe") (param i32 i32) (result i64) i64.const 0))"#,
    );
    assert_eq!(runs(declared), None);
    assert_eq!(runs(answering(HI, "i64.const 0xffff00000010")), None);
    assert_eq!(runs(answering(HI, "i64.const 0x40000100000")), None);
    assert_eq!(runs(answering("\\ff\\ff", "i64.const 0x40000000002")), None);
    assert_eq!(runs(answering(HI, "i64.const 0x4000000000b")), None);
    assert_eq!(runs(answering("", "unreachable")), None);
    let importing = module(
        r#"(module (import "env" "f" (func))
            (memory (export "memory") 1)
            (func (export "alloc") (param i32) (result i32) i32.const 0)
            (func (export "describe") (param i32 i32) (result i64) i64.const 0))"#,
    );
    assert!(host::compile(&engine, &importing).is_none());
    assert!(host::compile(&engine, b"(module)").is_none());
    assert_eq!(
        runs(module("(module (memory (export \"memory\") 1))")),
        None
    );
    let free = wasmtime::Engine::default();
    let compiled = host::compile(&free, &answering(HI, "i64.const 0x4000000000a")).unwrap();
    assert_eq!(host::run(&free, &compiled, &[]), None);
}

fn carrying(fields: Vec<Field>) -> Description {
    Description {
        title: "Ask".into(),
        fields,
    }
}

fn close(to: To) -> Value {
    Value::Op { to, op: vec![7] }
}

#[test]
fn a_carried_op_is_read_in_its_programs_words_in_the_fields_place() {
    let asked = carrying(vec![
        field("why", Value::text("spring")),
        field("op", close(To::Role("halo".into()))),
        field("then", close(To::Program("chat".into()))),
        field("signers", Value::count(2)),
    ]);
    assert_eq!(
        asked.carried(),
        Some((&To::Role("halo".into()), &[7][..])),
        "one op is asked for, however many are carried"
    );
    let said = Description {
        title: "Close lane · chat".into(),
        fields: vec![field("lane", Value::text("chat"))],
    };
    let read = asked.unfolded(Some(said));
    assert_eq!(read.title, "Ask · Close lane · chat");
    assert_eq!(
        read.fields,
        [
            field("why", Value::text("spring")),
            field("lane", Value::text("chat")),
            field("then", Value::bytes(&[7])),
            field("signers", Value::count(2)),
        ]
    );
}

#[test]
fn a_reader_that_does_not_know_a_carried_op_shows_its_bytes() {
    let asked = carrying(vec![field("op", close(To::Role("halo".into())))]);
    let said = Said::from(asked.clone());
    assert_eq!(Said::told(&said.clone().tell()), Some(said));
    let bytes = carrying(vec![field("op", Value::bytes(&[7]))]);
    assert_eq!(Description::decode(&abi::encode(&asked)), Some(bytes));
}

#[test]
fn a_reader_that_does_not_know_an_item_shows_what_the_op_says_of_it() {
    let item = |said: &str| Value::Item {
        program: "o/chat".into(),
        path: vec!["9f2c".into()],
        said: said.into(),
    };
    let rooms = || Value::List(vec![item("#9f2c"), Value::text("DM")]);
    let asked = carrying(vec![field("in", item("#9f2c")), field("rooms", rooms())]);
    let said = Said::from(asked.clone());
    assert_eq!(Said::told(&said.clone().tell()), Some(said));
    let first = Description::decode(&abi::encode(&asked)).unwrap();
    assert_eq!(
        first.fields,
        [
            field("in", Value::text("#9f2c")),
            field(
                "rooms",
                Value::List(vec![Value::text("#9f2c"), Value::text("DM")])
            ),
        ]
    );
}

#[test]
fn an_op_inside_the_words_of_a_carried_one_is_its_bytes() {
    let to = || To::Program("chat".into());
    let said = Description {
        title: "Again".into(),
        fields: vec![
            field("op", close(to())),
            field("ops", Value::List(vec![close(to())])),
        ],
    };
    let read = carrying(vec![field("op", close(to()))]).unfolded(Some(said));
    assert_eq!(read.title, "Ask · Again");
    assert_eq!(
        read.fields,
        [
            field("op", Value::bytes(&[7])),
            field("ops", Value::List(vec![Value::bytes(&[7])])),
        ]
    );
}
