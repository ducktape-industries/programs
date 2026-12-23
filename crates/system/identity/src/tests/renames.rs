// A program renamed in place: the kernel moves its account to the new id, and Migrate rewrites the
// ids identity stores (scripts, whom an account answers) by the programs role's renames.

use programs_contract::mock::Renamer;

use super::*;

fn register(store: &MockHost, program: &str) {
    let ask = abi::kernel::identity::Ask::RegisterProgram {
        program: program.into(),
    };
    kernel(store, ask).unwrap();
}

fn rename(from: &str, to: &str) -> abi::kernel::identity::Ask {
    abi::kernel::identity::Ask::RenameProgram {
        from: from.into(),
        to: to.into(),
    }
}

fn of_program(store: &MockHost, program: &str) -> Option<u64> {
    let asked = Query::OfProgram {
        program: program.into(),
    };
    match query(store, asked) {
        Reply::Number(number) => number,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_system_moves_a_programs_account_to_its_new_id() {
    let store = memory();
    register(&store, "harness");
    let number = of_program(&store, "harness").unwrap();
    kernel(&store, rename("harness", "o/harness")).unwrap();
    assert_eq!(of_program(&store, "o/harness"), Some(number));
    assert_eq!(of_program(&store, "harness"), None);
    let account = get(&store, number);
    assert_eq!(
        account.control,
        Control::System {
            program: "o/harness".into()
        }
    );
    assert_eq!(account.card.name, "o/harness");
    kernel(&store, rename("harness", "o/harness")).unwrap();
    assert_eq!(of_program(&store, "o/harness"), Some(number), "a replay");
}

#[test]
fn a_rename_needs_an_account_to_move_and_a_free_new_id_and_keeps_a_name_set_since() {
    let store = memory();
    register(&store, "chat");
    register(&store, "files");
    let missing = kernel_refused(&store, rename("ghost", "o/ghost"));
    assert_eq!(missing.code, code::NOT_FOUND);
    let taken = kernel_refused(&store, rename("chat", "files"));
    assert_eq!(taken.code, code::ALREADY_EXISTS);
    let number = of_program(&store, "chat").unwrap();
    let named = Op::SetName {
        account: number,
        name: "Chat".into(),
    };
    run(&store, &root(), named).unwrap();
    kernel(&store, rename("chat", "o/chat")).unwrap();
    assert_eq!(get(&store, number).card.name, "Chat");
}

#[test]
fn migrate_rewrites_scripts_and_parties_by_the_programs_roles_renames() {
    let store = memory();
    let renamer = MockHost::default();
    store.sibling::<Renamer>(MockHost::role(abi::role::PROGRAMS), &renamer);
    let renames = vec![("harness".into(), "o/harness".into())];
    Renamer::execute(&renamer.exec(MockHost::env("programs")), renames).unwrap();
    create(&store, ALICE, "Alice");
    register(&store, "harness");
    let scout = create_agent(&store, ALICE, "Scout");
    let spare = create_agent(&store, ALICE, "Spare");
    for agent in [scout, spare] {
        run(
            &store,
            &signed(&store, ALICE),
            run_by(agent, Some("harness")),
        )
        .unwrap();
        let narrowed = Op::SetOwnership {
            account: agent,
            ownership: Ownership::Listed(vec![Party::Program("harness".into())]),
        };
        run(&store, &signed(&store, ALICE), narrowed).unwrap();
    }
    kernel(&store, rename("harness", "o/harness")).unwrap();
    let migrate = |first, last| Op::Migrate {
        height: 7,
        first,
        last,
    };
    let anyone = env(Origin::Signed(b"nobody".to_vec()), None, 100);
    let ahead = Op::Migrate {
        height: 8,
        first: None,
        last: None,
    };
    assert_eq!(refused(&store, &anyone, ahead).code, code::INVALID_INPUT);
    run(&store, &anyone, migrate(Some(scout), Some(scout))).unwrap();
    let calls = |agent| match get(&store, agent).control {
        Control::Program { script, .. } => script.map(|script| script.calls),
        other => panic!("{other:?}"),
    };
    let answers = |agent| match query(&store, Query::Answers { account: agent }) {
        Reply::Answers(answers) => answers,
        other => panic!("{other:?}"),
    };
    let answers_program = |agent, program: &str| {
        let party = Party::Program(program.into());
        matches!(answers(agent), Some(Ownership::Listed(parties)) if parties.contains(&party))
    };
    assert_eq!(calls(scout), Some("o/harness".into()));
    assert!(answers_program(scout, "o/harness"));
    assert!(!answers_program(scout, "harness"));
    assert_eq!(calls(spare), Some("harness".into()), "outside the range");
    run(&store, &anyone, migrate(None, None)).unwrap();
    run(&store, &anyone, migrate(None, None)).unwrap();
    assert_eq!(calls(spare), Some("o/harness".into()));
    assert!(answers_program(spare, "o/harness"));
    assert_eq!(runs(&store, "o/harness", scout).unwrap(), Some(scout));
}

#[test]
fn a_rename_rewrites_only_the_accounts_naming_it_once_every_account_is_indexed() {
    let store = memory();
    create(&store, ALICE, "Alice");
    register(&store, "harness");
    register(&store, "files");
    let scout = create_agent(&store, ALICE, "Scout");
    let spare = create_agent(&store, ALICE, "Spare");
    let other = create_agent(&store, ALICE, "Other");
    let alice = signed(&store, ALICE);
    run(&store, &alice, run_by(scout, Some("harness"))).unwrap();
    run(&store, &alice, run_by(other, Some("files"))).unwrap();
    let narrowed = Op::SetOwnership {
        account: spare,
        ownership: Ownership::Listed(vec![Party::Program("harness".into())]),
    };
    run(&store, &alice, narrowed).unwrap();
    let step = || Identity::renamed(&store.exec(root()), "harness", "o/harness");
    let early = store.refused(step);
    assert_eq!(early.code, code::WRONG_STATE);
    let mut walks = 0;
    loop {
        walks += 1;
        Identity::execute(&store.exec(root()), Op::Index { limit: 2 }).unwrap();
        let done: bool = abi::decode(&store.take_output()).unwrap();
        if done {
            break;
        }
    }
    assert!(walks > 1, "the walk takes more than one batch");
    step().unwrap();
    let calls = |number| match get(&store, number).control {
        Control::Program { script, .. } => script.map(|script| script.calls),
        other => panic!("{other:?}"),
    };
    assert_eq!(calls(scout).as_deref(), Some("o/harness"));
    assert_eq!(calls(other).as_deref(), Some("files"));
    let answers = match query(&store, Query::Answers { account: spare }) {
        Reply::Answers(answers) => answers,
        other => panic!("{other:?}"),
    };
    assert!(format!("{answers:?}").contains("o/harness"), "{answers:?}");
    Identity::renamed(&store.exec(root()), "o/harness", "p/harness").unwrap();
    assert_eq!(
        calls(scout).as_deref(),
        Some("p/harness"),
        "a rename of the new id finds it"
    );
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let store = memory();
    create(&store, ALICE, "Alice");
    register(&store, "harness");
    let step = || Identity::renamed(&store.exec(root()), "harness", "o/harness");
    assert_eq!(store.refused(step).code, code::WRONG_STATE);
    moves::walked(|| store.exec(root()), crate::upgrade::MOVES);
    step().unwrap();
}
