use describe::Value;
use halo_contract::{
    Callers, Capability, Command, Given, LogSeen, Op, Open, Opened, Servers, Terms,
};

use super::{IN_ORDER, PACK, can, warning};

const ALL_BESIDE: &str = "It can act in any app of this network as this computer, connect to any other computer, which then learns this one's internet address, and put files from there on this network, where everyone in it can read them.";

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
fn placing_a_program_by_its_powers_names_asks_for_all_that_comes_with_them_too() {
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
                "It can run commands there in a sandbox that can read any folder of yours, and whatever other apps keep there, such as the keys of AI accounts. The commands can use the internet and your home network, and on some computers the servers there.",
                ALL_BESIDE,
                "The computer keeps what it logs there, up to 50 MB. Others read that only once you let them.",
                "The computer is key 2.",
            ]
        );
    }
}

fn placing_within(gives: Open<Given>) -> Op {
    Op::PlaceWithin {
        node: vec![7; 2],
        program: "o/bell".into(),
        gives,
        callers: Callers::Named(Vec::new()),
    }
}

#[test]
fn each_part_of_what_a_program_is_given_is_a_line_and_the_computer_is_last_by_whose_name_it_writes()
{
    let folder = |path: &str, writable| Opened {
        path: path.into(),
        writable,
    };
    let gives = Given {
        powers: vec![
            Capability::Workdir,
            Capability::Submit,
            Capability::Lane,
            Capability::Loopback,
            Capability::Confined,
            Capability::Abroad,
            Capability::Upload,
        ],
        targets: vec!["blobs".into(), "o/till".into()],
        folders: vec![folder("/srv/films", false), folder("/srv/cut", true)],
        servers: Open::of(&Servers::These(vec![
            "127.0.0.1:8080".into(),
            "127.0.0.1:9000".into(),
        ])),
    };
    let named = [
        (0, "o/bell"),
        (7, "/srv/films"),
        (8, "/srv/cut"),
        (9, "127.0.0.1:8080, 127.0.0.1:9000"),
        (10, "Blobs"),
        (11, "o/till"),
        (13, "key 2"),
    ];
    assert_eq!(
        in_english(&placing_within(Open::of(&gives)), &named),
        [
            "Put o/bell on your computer?",
            "It can run commands that write only in its own folder. They can use the internet, your home network and the servers on this computer.",
            "It can keep files in a folder of its own.",
            "It can put files from there on this network, where everyone in it can read them.",
            "It can connect to other computers, and they to it, directly.",
            "It can connect to computers outside this network, and they learn this computer's internet address.",
            "On a Mac, it can also see what your other programs were started with, which can hold passwords.",
            "Its commands can also read /srv/films.",
            "Its commands can also change what is in /srv/cut.",
            "It can talk to 127.0.0.1:8080, 127.0.0.1:9000 on this computer.",
            "It can act in Blobs, where this network keeps large files, as this computer.",
            "It can act in o/till as this computer.",
            "The computer keeps what it logs there, up to 50 MB. Others read that only once you let them.",
            "The computer is key 2, and what the app writes to this network carries its name.",
        ]
    );
}

#[test]
fn a_sandbox_says_whether_it_reads_every_folder() {
    let runs = |folders: &[(&str, bool)]| {
        let folders = folders.iter().map(|(path, writable)| Opened {
            path: (*path).into(),
            writable: *writable,
        });
        let gives = Given {
            powers: vec![Capability::Process],
            folders: folders.collect(),
            ..Given::default()
        };
        let mut card = in_english(&placing_within(Open::of(&gives)), &[(0, "o/bell")]);
        card.truncate(card.len() - 2);
        card.split_off(1)
    };
    let on_a_mac = "On a Mac, it can also see what your other programs were started with, which can hold passwords.";
    assert_eq!(
        runs(&[]),
        [
            "It can run commands there, shut in a sandbox. The commands can use the internet and your home network, and on some computers the servers there.",
            on_a_mac
        ]
    );
    assert_eq!(
        runs(&[("/", false)]),
        [
            "It can run commands there in a sandbox that can read any folder of yours, and whatever other apps keep there, such as the keys of AI accounts. The commands can use the internet and your home network, and on some computers the servers there.",
            on_a_mac,
        ]
    );
    let writes_everywhere = runs(&[("/", true)]);
    assert_eq!(
        writes_everywhere[2],
        "Its commands can also change what is in /."
    );
}

/// Whichever op gives it: both ways to say powers bring the same line, once, and a shell's own says as much.
#[test]
fn whoever_lets_a_program_run_commands_reads_what_a_sandbox_leaves_open_to_them_on_a_mac() {
    let on_a_mac = "On a Mac, it can also see what your other programs were started with, which can hold passwords.";
    let said = |powers: &[Capability]| {
        let powers = powers.to_vec();
        let given = Given {
            powers: powers.clone(),
            ..Given::default()
        };
        let place = Op::Place {
            node: vec![7; 2],
            program: "o/bell".into(),
            does: powers.clone(),
            callers: Callers::Named(Vec::new()),
        };
        let allow = Op::AllowProgram {
            node: vec![7; 2],
            program: "o/bell".into(),
            add: powers,
            remove: Vec::new(),
        };
        [placing_within(Open::of(&given)), place, allow].map(|op| {
            let card = in_english(&op, &[(0, "o/bell")]);
            card.iter().filter(|line| *line == on_a_mac).count()
        })
    };
    assert_eq!(said(&[Capability::Confined]), [1; 3]);
    assert_eq!(said(&[Capability::Process]), [1; 3]);
    assert_eq!(said(&[Capability::Process, Capability::Confined]), [1; 3]);
    assert_eq!(said(&[Capability::Shell, Capability::Confined]), [0; 3]);
    assert_eq!(said(&[Capability::Http, Capability::Workdir]), [0; 3]);
}

/// A yes to one op is no yes to what the next one would bring to life with it.
#[test]
fn what_no_power_of_the_same_op_opens_is_on_the_card_and_so_is_what_has_no_words() {
    let any_app = "It can talk to any app that runs there, such as an AI model or a database.";
    let cards = [
        (
            Given {
                servers: Open::of(&Servers::Every),
                ..Given::default()
            },
            any_app,
        ),
        (
            Given {
                powers: vec![Capability::Loopback],
                ..Given::default()
            },
            any_app,
        ),
        (
            Given {
                targets: vec!["o/till".into()],
                ..Given::default()
            },
            "It can act in o/till as this computer.",
        ),
        (
            Given {
                folders: vec![Opened {
                    path: "/srv".into(),
                    writable: false,
                }],
                ..Given::default()
            },
            "Its commands can also read /srv.",
        ),
        (
            Given {
                powers: vec![Capability::Other(200)],
                ..Given::default()
            },
            "It can do something this network has no words for yet.",
        ),
    ];
    for (gives, says) in cards {
        let card = in_english(&placing_within(Open::of(&gives)), &[(0, "o/bell")]);
        assert_eq!(card[1..card.len() - 2], [says], "{gives:?}");
        assert_eq!(card[card.len() - 1], "The computer is key 2.");
    }
    let of_a_later_version = {
        let mut bytes = Open::of(&Given::default()).bytes().to_vec();
        bytes.push(1);
        Open::carried(bytes)
    };
    let card = in_english(&placing_within(of_a_later_version), &[(0, "o/bell")]);
    assert_eq!(
        card[1],
        "It can do something this network has no words for yet."
    );
}

#[test]
fn taking_something_back_asks_nothing() {
    let takes = Op::TakeBack {
        node: vec![7; 2],
        program: "o/bell".into(),
        takes: Open::of(&Given {
            powers: vec![Capability::Submit],
            ..Given::default()
        }),
    };
    assert_eq!(lines(&takes), []);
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
            in_english(&op(callers), &[(0, "o/bell"), (2, "key 2")]),
            [asks, ALL_BESIDE, "The computer is key 2."]
        );
    }
    let by_its_owner = Op::PlaceOn {
        program: "o/bell".into(),
        node: vec![7; 2],
        folder: None,
    };
    assert_eq!(
        in_english(&by_its_owner, &[(0, "o/bell"), (2, "key 2")]),
        [
            "Put o/bell on your computer?",
            ALL_BESIDE,
            "The computer is key 2."
        ]
    );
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
fn letting_a_program_do_more_the_old_way_names_each_power_and_all_that_comes_with_it() {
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
            ALL_BESIDE,
            "The computer is key 2.",
        ]
    );
    for (language, each) in &said {
        assert_eq!(each.len(), english.len(), "{language}");
        let named = each[0].contains("o/bell") && each[4].contains("key 2");
        assert!(named, "{language}: {each:?}");
    }
    assert_eq!(lines(&op(Vec::new())), []);
    assert_eq!(
        in_english(&op(vec![Capability::Submit]), &[(0, "o/bell")])[1],
        ALL_BESIDE
    );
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
            "On a Mac, it can also see what your other programs were started with, which can hold passwords.",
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
            (4, "53, 443"),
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
        english[4],
        "It can't use the internet. On a Mac, other programs there can reach what it serves."
    );
    assert!(english[6].starts_with("Only the version it has now starts."));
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
        said[0].1[5],
        "On its own network, it can reach 192.168.1.9:22 and nothing else."
    );
    for ((language, mut each), (_, without)) in said.into_iter().zip(without) {
        assert!(each[5].contains("192.168.1.9:22"), "{language}: {each:?}");
        each.remove(5);
        assert_eq!(each, without, "{language}: nothing else differs");
    }
}

#[test]
fn each_power_has_words_of_its_own() {
    let powers = || IN_ORDER.into_iter().chain([Capability::Other(200)]);
    let mut worded = [&IN_ORDER[..], &[Capability::Submit]].concat();
    worded.sort();
    let mut all = Capability::ALL.to_vec();
    all.sort();
    assert_eq!(worded, all, "Submit is a card's last line");
    for (language, said) in PACK.in_each(|| powers().map(can).collect::<Vec<_>>()) {
        for (at, words) in said.iter().enumerate() {
            assert!(!said[at + 1..].contains(words), "{language}: {words}");
        }
    }
}
