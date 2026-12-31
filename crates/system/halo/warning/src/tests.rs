use describe::Value;
use halo_contract::{Callers, Capability, Command, LogSeen, Op, Terms, over_a_computer};

use super::{PACK, can, warning};

fn lines(op: &Op) -> Vec<(String, Vec<String>)> {
    let shown = |part: &Value| match part {
        Value::Text(text) => text.clone(),
        Value::Program(program) => program.clone(),
        Value::Key(key) => format!("key {}", key.len()),
        Value::Account(account) => format!("account {account}"),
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

/// The card's lines in English, once each language is seen to say as many and to name `named` in them.
fn in_english(op: &Op, named: &[(usize, &str)]) -> Vec<String> {
    let said = lines(op);
    let brought = PACK.in_each(|| ()).len();
    assert_eq!(said.len(), brought, "a card in each language of the pack");
    let (language, english) = said[0].clone();
    assert_eq!(language, "en");
    for (language, each) in &said {
        assert_eq!(each.len(), english.len(), "{language}");
        for (at, named) in named {
            assert!(each[*at].contains(named), "{language}: {each:?}");
        }
    }
    english
}

#[test]
fn placing_a_program_asks_for_it_whom_it_answers_and_all_it_does_at_once() {
    let op = |callers| Op::Place {
        node: vec![7; 2],
        program: "o/bell".into(),
        does: vec![
            Capability::Http,
            Capability::Submit,
            Capability::Shell,
            Capability::Process,
        ],
        callers,
    };
    let its_owner = op(Callers::Named(Vec::new()));
    let some = op(Callers::Named(vec![15, 66]));
    let everyone = op(Callers::Everyone);
    let people = [(0, "o/bell"), (0, "account 15, account 66")];
    for (op, named, asks) in [
        (its_owner, &people[..1], "Put o/bell on your computer?"),
        (
            some,
            &people[..],
            "Let account 15, account 66 use o/bell on your computer?",
        ),
        (
            everyone,
            &people[..1],
            "Let everyone in this network use o/bell on your computer?",
        ),
    ] {
        assert_eq!(
            in_english(&op, named),
            [
                asks,
                "It can use the internet.",
                "It can run any command there as you, and read whatever other apps keep there, such as the keys of AI accounts.",
                "It can run commands there in a sandbox that can read any folder of yours, and whatever other apps keep there, such as the keys of AI accounts.",
                "The computer keeps what it logs there, up to 50 MB. Others read that only once you let them.",
                "The computer is key 2.",
            ]
        );
    }
}

#[test]
fn a_reader_of_every_log_is_let_in_by_name_and_lines_the_owner_saw_ask_nothing_more() {
    let lines_seen = Op::AnswerLogAsk {
        node: vec![7; 2],
        ask: 12,
        lets: Some(LogSeen {
            before: 9,
            lines: 8,
            sha256: [7; 32],
        }),
    };
    let readers = |add, remove| Op::ChangeLogReaders {
        node: vec![7; 2],
        add,
        remove,
    };
    let everyone =
        "What is read is then there for everyone in this network to see, and can't be deleted.";
    assert_eq!(
        in_english(
            &readers(vec![21, 66], Vec::new()),
            &[(0, "account 21, account 66"), (3, "key 2")]
        ),
        [
            "Let account 21, account 66 read the logs of the apps on your computer?",
            "This goes for the log of every app there, until you take it back on the computer's page.",
            everyone,
            "The computer is key 2.",
        ]
    );
    let on_a_page_of_its_own = [lines_seen, readers(Vec::new(), vec![21])];
    for op in on_a_page_of_its_own {
        assert_eq!(lines(&op), [], "{op:?}");
    }
}

#[test]
fn the_korean_command_grant_says_an_approved_command_can_run_again_without_asking() {
    let op = Op::Place {
        node: vec![7; 2],
        program: "o/bell".into(),
        does: vec![Capability::Command],
        callers: Callers::Named(Vec::new()),
    };
    let korean = lines(&op)
        .into_iter()
        .find(|(language, _)| language == "ko");
    let (_, card) = korean.unwrap();
    assert!(card[1].contains("승인한 명령은 다시 묻지 않고 실행합니다."));
}

#[test]
fn placing_a_program_the_old_way_names_whom_it_lets_in_too() {
    let op = |callers| Op::PlaceFor {
        node: vec![7; 2],
        program: "o/bell".into(),
        callers,
    };
    let the_owners =
        "Let your agents, and whoever you lent your computers to, use o/bell on your computer?";
    let named = "Let account 15, account 66 use o/bell on your computer?";
    for (callers, asks) in [(Some(vec![15, 66]), named), (None, the_owners)] {
        assert_eq!(
            in_english(&op(callers), &[(0, "o/bell"), (1, "key 2")]),
            [asks, "The computer is key 2."]
        );
    }
}

#[test]
fn letting_the_network_place_and_lending_every_computer_say_whom_they_let_in() {
    let attach = |attached| Op::Attach {
        node: vec![7; 2],
        attached,
    };
    let lend = |add, remove| Op::LendTo { add, remove };
    assert_eq!(
        in_english(&attach(true), &[(1, "key 2")]),
        [
            "Let whoever runs this network put programs on your computer, for everyone to use?",
            "The computer is key 2."
        ]
    );
    assert_eq!(
        in_english(&lend(vec![15], Vec::new()), &[]),
        [
            "Let account 15, and their agents, use every program that works for you on your computers?"
        ]
    );
    for lets_nobody_in in [attach(false), lend(Vec::new(), vec![15])] {
        assert_eq!(lines(&lets_nobody_in), []);
    }
}

#[test]
fn opening_a_computer_says_that_it_goes_for_all_that_is_there_and_all_that_comes() {
    let op = |open| Op::OpenMachine {
        node: vec![7; 2],
        open,
    };
    assert_eq!(
        in_english(&op(true), &[(3, "key 2")]),
        [
            "Let everyone in this network use your computer?",
            "This goes for every program on it, and for each you put there later.",
            "Where one of them can run commands, everyone can have it run some.",
            "The computer is key 2.",
        ]
    );
    assert_eq!(lines(&op(false)), []);
}

#[test]
fn whoever_a_slots_terms_let_in_is_named_and_nobody_is_asked_to_take_one_off() {
    let change = |add_callers| Op::ChangeTerms {
        id: 5,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers,
        remove_callers: vec![21],
    };
    let terms = |callers| Op::Terms {
        id: 5,
        terms: Some(Terms {
            callers,
            ..Terms::default()
        }),
    };
    for lets_in in [change(vec![66]), terms(Some(vec![66]))] {
        assert_eq!(
            in_english(&lets_in, &[(0, "account 66"), (0, "5")]),
            ["Let account 66 use the program in slot 5 of your computer?"]
        );
    }
    assert_eq!(
        in_english(&terms(None), &[(0, "5")]),
        ["Let everyone in this network use the program in slot 5 of your computer?"]
    );
    for takes_off in [change(Vec::new()), terms(Some(Vec::new()))] {
        assert_eq!(lines(&takes_off), []);
    }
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
            "It can run any command there as you, and read whatever other apps keep there, such as the keys of AI accounts.",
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
fn the_card_of_a_command_that_reaches_a_place_names_that_place() {
    let command = Command {
        file: "/home/ada/aside/bin/aside".into(),
        words: Vec::new(),
        parts: None,
        sha256: None,
        folder: "/home/ada/aside/home".into(),
        connect: Vec::new(),
    };
    let without = lines(&Op::ApproveCommand {
        node: vec![7; 2],
        program: "o/acp".into(),
        name: "aside".into(),
        command: command.clone(),
    });
    let said = lines(&Op::ApproveCommandThatReaches {
        node: vec![7; 2],
        program: "o/acp".into(),
        name: "aside".into(),
        command,
        reaches: "192.168.1.9:22".into(),
    });
    assert_eq!(
        said[0].1[4],
        "On its own network, it can reach 192.168.1.9:22 and nothing else."
    );
    for ((language, mut each), (_, without)) in said.into_iter().zip(without) {
        assert!(each[4].contains("192.168.1.9:22"), "{language}: {each:?}");
        each.remove(4);
        assert_eq!(each, without, "{language}: nothing else differs");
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
