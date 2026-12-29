use describe::Value;
use halo_contract::{Capability, Op, over_a_computer};

use super::{PACK, can, warning};

fn lines(op: &Op) -> Vec<(String, Vec<String>)> {
    let shown = |part: &Value| match part {
        Value::Text(text) => text.clone(),
        Value::Program(program) => program.clone(),
        Value::Key(key) => format!("key {}", key.len()),
        other => panic!("{other:?}"),
    };
    let line = |line: &Value| match line {
        Value::List(parts) => parts.iter().map(shown).collect::<String>(),
        other => panic!("{other:?}"),
    };
    let said = warning(op).fields.into_iter().map(|field| {
        let Value::List(lines) = &field.value else {
            panic!("a warning is a list of lines, not {:?}", field.value);
        };
        (field.label.to_string(), lines.iter().map(line).collect())
    });
    said.collect()
}

#[test]
fn the_card_names_the_program_and_each_power_and_nothing_that_is_none() {
    let op = |add| Op::AllowProgram {
        node: vec![7; 2],
        program: "o/bell".into(),
        add,
        remove: vec![Capability::Screen],
    };
    let asks = op(vec![
        Capability::Http,
        Capability::Submit,
        Capability::Shell,
    ]);
    let said = lines(&asks);
    let brought = PACK.in_each(|| ()).len();
    assert_eq!(said.len(), brought, "a card in each language of the pack");
    let (language, english) = &said[0];
    assert_eq!(language, "en");
    assert_eq!(
        english,
        &[
            "Let o/bell do this on your computer?",
            "It can use the internet.",
            "It can run any command there, as you.",
            "The computer is key 2.",
        ]
    );
    for (language, each) in &said {
        assert_eq!(each.len(), english.len(), "{language}");
        let named = each[0].contains("o/bell") && each[3].contains("key 2");
        assert!(named, "{language}: {each:?}");
    }
    for speaks_to_the_network in [vec![], vec![Capability::Submit, Capability::Lane]] {
        assert_eq!(lines(&op(speaks_to_the_network)), []);
    }
}

#[test]
fn each_power_over_a_computer_has_words_of_its_own() {
    let powers = || {
        let all = Capability::ALL.into_iter();
        let over = all.filter(|grant| over_a_computer(*grant));
        over.chain([Capability::Other(200)])
    };
    for (language, said) in PACK.in_each(|| powers().map(can).collect::<Vec<_>>()) {
        for (at, words) in said.iter().enumerate() {
            assert!(!said[at + 1..].contains(words), "{language}: {words}");
        }
    }
}
