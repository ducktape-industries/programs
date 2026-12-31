//! What a program may start on a computer: one command, by the signature of the person who answers for that
//! computer and nobody else's, in a row the computer reads itself, and gone with the slot it was approved for.

use crate::tables::{APPROVED, APPROVED_PLACES};
use ::program::{Error, MockChain, MockHost, Program as _, code};
use abi::carrier::halo;
use abi::role::halo::{Approved, ApprovedPlace};
use conformance::heard_to_change;
use identity_role::mock::HostIdentity as _;

use super::may::{owned, row, said};
use super::older::agent;
use super::slots::{
    OPERATOR, OPERATOR_KEY, OUTSIDER, all_of, as_node, describe, granting, nobody_new, place,
    placement, places, renaming, took,
};
use super::{STRANGER, as_key, enacted, key, owned_by, owner_key};
use crate::{ApprovedCommand, Capability, Command, Halo, Op, PROGRAM, Query, Removed, Reply};

const NODE: u8 = 20;
const ACP: &str = "acp";
const COMMAND: [Capability; 1] = [Capability::Command];
const SCOUT: u64 = 80;
const PUP: u64 = 81;

/// A computer where nothing runs yet, on a network that lets acp ask for commands.
fn offered() -> MockChain {
    let chain = owned();
    describe(&chain, NODE, Capability::ALL.to_vec()).unwrap();
    enacted(&chain, &granting(ACP, Some(row(&COMMAND)))).unwrap();
    chain
}

fn agy() -> Command {
    Command {
        file: "/home/ada/.local/bin/agy".into(),
        words: vec!["acp".into(), "--quiet".into()],
        parts: None,
        sha256: Some([9; 32]),
        folder: "/home/ada/에이전트 one".into(),
        connect: vec![53, 443],
    }
}

fn approving(program: &str, name: &str, command: Command) -> Op {
    Op::ApproveCommand {
        node: key(NODE),
        program: program.into(),
        name: name.into(),
        command,
    }
}

fn reaching(program: &str, reaches: &str) -> Op {
    Op::ApproveCommandThatReaches {
        node: key(NODE),
        program: program.into(),
        name: "agy".into(),
        command: agy(),
        reaches: reaches.into(),
    }
}

/// The place the computer reads for `program`'s agy.
fn place_of(chain: &MockChain, program: &str) -> Option<ApprovedPlace> {
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let row = (key(NODE), program.to_owned(), "agy".to_owned());
    let place = APPROVED_PLACES.get(&ctx, &row).unwrap();
    place.map(|place| place.read().unwrap())
}

fn approves(chain: &MockChain, by: u8, command: Command) -> Result<Removed, Error> {
    took(chain, by, &approving(ACP, "agy", command))
}

fn taking_back(name: &str) -> Op {
    Op::TakeBackCommand {
        node: key(NODE),
        program: ACP.into(),
        name: name.into(),
    }
}

fn takes_back(chain: &MockChain, by: u8, name: &str) -> Result<(), Error> {
    let op = taking_back(name);
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

type After = Option<(String, String)>;

fn listed(chain: &MockChain, after: After, limit: u32) -> (Vec<ApprovedCommand>, After) {
    let asked = Query::Commands {
        node: key(NODE),
        after,
        limit: Some(limit),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Commands { commands, next, .. } => {
            let commands = commands.iter().map(|command| command.read().unwrap());
            (commands.collect(), next)
        }
        other => panic!("Commands answers what was approved, not {other:?}"),
    }
}

/// Each command approved there: the program, its name and who approved it.
fn approved(chain: &MockChain) -> Vec<(String, String, u64)> {
    let (commands, _) = listed(chain, None, 10);
    let each = commands.into_iter();
    each.map(|command| (command.program, command.name, command.by))
        .collect()
}

fn agys(program: &str, by: u64) -> Vec<(String, String, u64)> {
    vec![(program.into(), "agy".into(), by)]
}

#[test]
fn a_person_approves_a_command_and_the_computer_reads_it_as_they_signed_it() {
    let chain = offered();
    let ended = approves(&chain, OPERATOR_KEY, agy()).unwrap();
    assert_eq!(ended, all_of(&[]));
    assert_eq!(said(&chain), [(ACP.to_owned(), COMMAND.to_vec())]);
    let with_no_more = places(&chain, OPERATOR_KEY, NODE, ACP, &[], nobody_new());
    with_no_more.expect("the approval lets it start commands");
    assert_eq!(placement(&chain, 0).unwrap().grants, COMMAND);
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let row = (key(NODE), ACP.to_owned(), "agy".to_owned());
    let Command {
        file,
        words,
        parts,
        sha256,
        folder,
        connect,
    } = agy();
    let as_the_computer_reads_it = Approved {
        file,
        words,
        parts,
        sha256,
        folder,
        connect,
        by: OPERATOR,
    };
    assert_eq!(
        APPROVED.get(&ctx, &row).unwrap(),
        Some(as_the_computer_reads_it)
    );
    let updated = Command {
        sha256: Some([8; 32]),
        ..agy()
    };
    approves(&chain, OPERATOR_KEY, updated.clone()).unwrap();
    let (now, _) = listed(&chain, None, 10);
    assert_eq!(now.len(), 1, "the newer approval takes the older's place");
    assert_eq!(now[0].command, updated);
}

#[test]
fn a_place_stands_with_its_approval_alone_and_moves_with_it() {
    let chain = offered();
    let nas = ApprovedPlace {
        ip: [192, 168, 1, 9],
        port: 22,
    };
    let approves_reaching = |program: &str| {
        let op = reaching(program, "192.168.1.9:22");
        took(&chain, OPERATOR_KEY, &op).unwrap()
    };
    assert_eq!(approves_reaching(ACP), all_of(&[]));
    assert_eq!(place_of(&chain, ACP), Some(nas));
    let said = || listed(&chain, None, 10).0.remove(0).reaches.0;
    assert_eq!(said(), Some("192.168.1.9:22".into()));
    approves(&chain, OPERATOR_KEY, agy()).unwrap();
    assert_eq!((place_of(&chain, ACP), said()), (None, None));
    approves_reaching(ACP);
    takes_back(&chain, OPERATOR_KEY, "agy").unwrap();
    assert_eq!(place_of(&chain, ACP), None);
    approves_reaching(ACP);
    let renamed = "ducktape-industries/acp";
    renaming(&chain, ACP, renamed).unwrap();
    assert_eq!(place_of(&chain, ACP), None);
    assert_eq!(place_of(&chain, renamed), Some(nas));
    assert_eq!(said(), Some("192.168.1.9:22".into()));
}

#[test]
fn a_place_is_an_address_and_a_port_written_the_one_way_a_card_shows_it() {
    let chain = offered();
    for other in [
        "",
        "nas.local:22",
        "192.168.1.9",
        "192.168.1.9:0",
        "192.168.1.9:022",
        "192.168.001.9:22",
        " 192.168.1.9:22",
        "[fd00::9]:22",
        "192.168.1.0/24:22",
        "203.0.114.7:22",
        "127.0.0.1:22",
        "0.0.0.0:22",
        "224.0.0.1:22",
        "172.32.0.1:22",
        "100.128.0.7:22",
    ] {
        let refused = took(&chain, OPERATOR_KEY, &reaching(ACP, other)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{other:?}");
        assert!(refused.message.contains("192.168.1.9:22"), "{refused}");
    }
    assert_eq!((approved(&chain), said(&chain)), (Vec::new(), Vec::new()));
    for private in [
        "10.0.0.9:22",
        "172.31.0.9:22",
        "100.64.0.7:22",
        "100.127.0.7:22",
    ] {
        took(&chain, OPERATOR_KEY, &reaching(ACP, private)).unwrap();
    }
}

#[test]
fn an_approval_is_told_from_a_later_one_that_says_the_same() {
    let chain = offered();
    let at = || listed(&chain, None, 10).0[0].at;
    approves(&chain, OPERATOR_KEY, agy()).unwrap();
    let first = chain.env(PROGRAM);
    assert_eq!(at(), first.height);
    chain.at(first.height + 5, first.time);
    let renamed = "ducktape-industries/acp";
    renaming(&chain, ACP, renamed).unwrap();
    assert_eq!(at(), first.height, "a new name is no new approval");
    let again = approving(renamed, "agy", agy());
    took(&chain, OPERATOR_KEY, &again).unwrap();
    assert_eq!(at(), first.height + 5);
}

#[test]
fn only_the_person_who_answers_for_a_computer_approves_a_command_there() {
    let chain = offered();
    agent(&chain, SCOUT, PUP);
    agent(&chain, PUP, OPERATOR);
    chain.hold(key(owner_key(PUP)), PUP);
    owned_by(&chain, NODE, SCOUT);
    let theirs = format!("Ask account {OPERATOR} to send this op");
    for other in [owner_key(SCOUT), owner_key(PUP), OUTSIDER] {
        let refused = approves(&chain, other, agy()).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{other}");
        assert!(refused.message.ends_with(&theirs), "{refused}");
    }
    enacted(&chain, &approving(ACP, "agy", agy())).unwrap_err();
    assert_eq!((approved(&chain), said(&chain)), (Vec::new(), Vec::new()));
    approves(&chain, OPERATOR_KEY, agy()).unwrap();
    assert_eq!(approved(&chain), agys(ACP, OPERATOR));
    place(&chain, owner_key(SCOUT), NODE, ACP).unwrap();
    assert_eq!(placement(&chain, 0).unwrap().grants, COMMAND);
}

#[test]
fn nobody_approves_a_command_on_a_computer_no_person_answers_for() {
    let chain = offered();
    agent(&chain, SCOUT, SCOUT);
    owned_by(&chain, NODE, SCOUT);
    for by in [owner_key(SCOUT), OPERATOR_KEY] {
        let refused = approves(&chain, by, agy()).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let why = format!("No person manages account {SCOUT}");
        assert!(refused.message.contains(&why), "{refused}");
    }
}

#[test]
fn an_approved_command_ends_with_its_programs_slot_and_no_later_one_brings_it_back() {
    let ends: [fn(&MockChain); 5] = [
        |chain| {
            let unplace = Op::Unplace { id: 0 };
            chain
                .submit(as_key(OPERATOR_KEY), PROGRAM, &unplace)
                .unwrap();
        },
        |chain| as_node(chain, NODE, halo::Act::Unplace { id: 0 }).unwrap(),
        |chain| {
            as_node(chain, NODE, halo::Act::Unplace { id: 0 }).unwrap();
            enacted(chain, &granting(ACP, None)).unwrap();
            enacted(chain, &granting(ACP, Some(row(&COMMAND)))).unwrap();
        },
        |chain| {
            chain.submit(as_key(NODE), PROGRAM, &Op::Leave).unwrap();
            owned_by(chain, NODE, OPERATOR);
        },
        |chain| {
            owned_by(chain, NODE, STRANGER);
            owned_by(chain, NODE, OPERATOR);
        },
    ];
    for (at, end) in ends.into_iter().enumerate() {
        let chain = offered();
        approves(&chain, OPERATOR_KEY, agy()).unwrap();
        place(&chain, OPERATOR_KEY, NODE, ACP).unwrap();
        assert_eq!(approved(&chain), agys(ACP, OPERATOR));
        end(&chain);
        assert_eq!(approved(&chain), [], "{at}");
        describe(&chain, NODE, Capability::ALL.to_vec()).unwrap();
        place(&chain, OPERATOR_KEY, NODE, ACP).unwrap();
        assert_eq!(approved(&chain), [], "{at}");
    }
}

#[test]
fn a_command_is_taken_back_by_its_computers_owner_or_the_person_behind_it_and_alone() {
    let chain = offered();
    agent(&chain, SCOUT, OPERATOR);
    owned_by(&chain, NODE, SCOUT);
    let both = |chain: &MockChain| {
        for name in ["agy", "claude"] {
            took(chain, OPERATOR_KEY, &approving(ACP, name, agy())).unwrap();
        }
    };
    for by in [owner_key(SCOUT), OPERATOR_KEY] {
        both(&chain);
        let refused = takes_back(&chain, OUTSIDER, "claude").unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert_eq!(approved(&chain).len(), 2);
        takes_back(&chain, by, "claude").unwrap();
        takes_back(&chain, by, "claude").expect("taking back what is gone changes nothing");
        assert_eq!(approved(&chain), agys(ACP, OPERATOR));
        assert_eq!(said(&chain), [(ACP.to_owned(), COMMAND.to_vec())]);
    }
}

#[test]
fn nobody_approves_a_command_as_a_person_and_whoever_they_entrusted_may_take_one_back() {
    let chain = offered();
    approves(&chain, OPERATOR_KEY, agy()).unwrap();
    let host = chain.host(PROGRAM);
    let as_the_owner = host.sent_for(OPERATOR, STRANGER, chain.env(PROGRAM));
    let ctx = host.exec(as_the_owner);
    let another = approving(ACP, "claude", agy());
    let refused = host.refused(|| Halo::execute(&ctx, another));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.contains("in person"), "{refused}");
    assert_eq!(approved(&chain), agys(ACP, OPERATOR));
    Halo::execute(&ctx, taking_back("agy")).unwrap();
    assert_eq!(approved(&chain), []);
}

#[test]
fn a_command_that_a_card_could_not_show_whole_is_approved_by_nobody() {
    let chain = offered();
    let hides = [
        Command {
            file: "agy".into(),
            ..agy()
        },
        Command {
            file: "/home/ada/bin/../../eve/agy".into(),
            ..agy()
        },
        Command {
            folder: "/home/ada/".into(),
            ..agy()
        },
        Command {
            folder: "/".into(),
            ..agy()
        },
        Command {
            parts: Some("/home//ada".into()),
            ..agy()
        },
        Command {
            file: "/home/ada/\u{202e}yga".into(),
            ..agy()
        },
        Command {
            words: vec!["acp\n".into()],
            ..agy()
        },
        Command {
            words: vec!["--\u{200b}yolo".into()],
            ..agy()
        },
        Command {
            connect: vec![443, 0],
            ..agy()
        },
    ];
    for command in hides {
        let refused = approves(&chain, OPERATOR_KEY, command.clone()).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{command:?}");
    }
    for name in ["", "a".repeat(65).as_str(), "a\u{7}"] {
        let named = approving(ACP, name, agy());
        let refused = took(&chain, OPERATOR_KEY, &named).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{name:?}");
    }
    assert_eq!((approved(&chain), said(&chain)), (Vec::new(), Vec::new()));
    let quoted = Command {
        words: vec!["it's".into(), "\"안녕\"".into(), String::new()],
        ..agy()
    };
    approves(&chain, OPERATOR_KEY, quoted.clone()).unwrap();
    let shown = r#"/home/ada/.local/bin/agy "it's" "\"안녕\"" """#;
    assert_eq!(quoted.line(), shown);
}

#[test]
fn a_program_that_is_renamed_takes_along_what_was_approved_for_it() {
    let chain = offered();
    let renamed = "ducktape-industries/acp";
    approves(&chain, OPERATOR_KEY, agy()).unwrap();
    renaming(&chain, ACP, renamed).unwrap();
    assert_eq!(approved(&chain), agys(renamed, OPERATOR));
    let command = approving("chat", "agy", agy());
    let refused = took(&chain, OPERATOR_KEY, &command).unwrap_err();
    assert_eq!(
        refused.code,
        code::NOT_FOUND,
        "the vote lets chat run nowhere"
    );
}

#[test]
fn what_was_approved_on_a_computer_is_read_a_page_at_a_time() {
    let chain = offered();
    for name in ["claude", "agy", "codex"] {
        took(&chain, OPERATOR_KEY, &approving(ACP, name, agy())).unwrap();
    }
    let mut after = None;
    let mut names = Vec::new();
    loop {
        let (page, next) = listed(&chain, after, 1);
        names.extend(page.into_iter().map(|command| command.name));
        after = next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(names, ["agy", "claude", "codex"]);
}

#[test]
fn a_computer_that_follows_its_commands_hears_of_each_approved() {
    let chain = offered();
    let asked = Query::Commands {
        node: key(NODE),
        after: None,
        limit: None,
    };
    heard_to_change::<Halo>(chain.host(PROGRAM), &chain.env(PROGRAM), &asked, || {
        approves(&chain, OPERATOR_KEY, agy()).unwrap();
    });
}

#[test]
fn when_code_stops_asking_to_run_commands_even_one_approved_before_placement_ends() {
    let chain = offered();
    approves(&chain, OPERATOR_KEY, agy()).unwrap();
    assert_eq!(approved(&chain), agys(ACP, OPERATOR));
    let asks = ::program::requires::StatedHalo {
        grants: Vec::new(),
        optional: Vec::new(),
        targets: Vec::new(),
    };
    let code = abi::BlobId::Sha256(super::may::code_that_states(&chain, asks));
    let entry = programs_role::Entry {
        program: ACP.into(),
        code,
        params: Vec::new(),
    };
    super::surplus::lands(10, programs_role::Change::Set(entry), None);
    chain.at(11, 0);
    enacted(&chain, &super::may::beside(ACP, &[Capability::Http])).unwrap();
    assert!(approved(&chain).is_empty());
    assert!(said(&chain).is_empty());
}
