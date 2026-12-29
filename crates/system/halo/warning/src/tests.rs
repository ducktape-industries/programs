use describe::Value;
use halo_contract::{Capability, Command, Op, over_a_computer};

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
fn the_card_of_a_command_shows_it_whole_and_all_that_limits_it() {
    let command = |sha256, connect| Command {
        file: "/home/ada/agy".into(),
        words: vec!["acp".into(), "two words".into()],
        parts: None,
        sha256,
        folder: "/home/ada/one".into(),
        connect,
    };
    let op = |command| Op::ApproveCommand {
        node: vec![7; 2],
        program: "o/acp".into(),
        name: "agy".into(),
        command,
    };
    let said = lines(&op(command(None, vec![53, 443])));
    let (language, english) = &said[0];
    assert_eq!(language, "en");
    assert_eq!(
        english,
        &[
            "Let o/acp start this command on your computer?",
            "/home/ada/agy acp \"two words\"",
            "It can write only in /home/ada/one, and read that folder, its own files and the system's.",
            "It can use the internet (port 53, 443) and send away what it reads. On a Mac, it can also reach that Mac and your home network at these ports, and other programs there can reach what it serves.",
            "It can do all this without asking you: o/acp starts it and answers its questions.",
            "Nothing starts yet. The computer first tells which version it has, and you are asked once more for that one.",
            "The computer is key 2.",
        ]
    );
    for (language, each) in &said {
        assert_eq!(each.len(), english.len(), "{language}");
        for (at, named) in [
            (0, "o/acp"),
            (1, "two words"),
            (2, "/home/ada/one"),
            (3, "53, 443"),
        ] {
            assert!(each[at].contains(named), "{language}: {each:?}");
        }
    }
    let reads_more = Command {
        parts: Some("/home/ada/letters".into()),
        ..command(None, vec![53, 443])
    };
    let more = lines(&op(reads_more));
    assert_eq!(
        more[0].1[3],
        "It can also read everything in /home/ada/letters."
    );
    for (language, each) in &more {
        assert_eq!(each.len(), english.len() + 1, "{language}");
        assert!(
            each[3].contains("/home/ada/letters"),
            "{language}: {each:?}"
        );
    }
    let known = lines(&op(command(Some([1; 32]), Vec::new())));
    let (_, english) = &known[0];
    assert_eq!(
        english[3],
        "It can't use the internet. On a Mac, other programs there can reach what it serves."
    );
    assert!(english[5].starts_with("Only the version it has now starts."));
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
