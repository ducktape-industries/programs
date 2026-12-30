// A program renamed in place: the kernel moves its account to the new id, and the ids identity
// stores (scripts, whom an account answers) are read as the ones their programs run under now.

use super::*;

pub(super) fn register(store: &MockHost, program: &str) {
    let ask = abi::kernel::identity::Ask::RegisterProgram {
        program: program.into(),
    };
    kernel(store, ask).unwrap();
}

pub(super) fn rename(from: &str, to: &str) -> abi::kernel::identity::Ask {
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

fn named_by(agents: u64) -> (MockHost, u64, Vec<u64>) {
    let store = memory();
    let manager = create(&store, ALICE, "Alice");
    register(&store, "harness");
    let alice = signed(&store, ALICE);
    let agents = (0..agents).map(|_| {
        let agent = create_agent(&store, ALICE, "Scout");
        run(&store, &alice, run_by(agent, Some("harness"))).unwrap();
        let narrowed = Op::SetOwnership {
            account: agent,
            ownership: Ownership::Listed(vec![Party::Program("harness".into())]),
        };
        run(&store, &alice, narrowed).unwrap();
        agent
    });
    let agents = agents.collect();
    (store, manager, agents)
}

pub(super) fn follow(store: &MockHost, from: &str, to: &str) {
    kernel(store, rename(from, to)).unwrap();
    Identity::renamed(&store.exec(root()), from, to).unwrap();
}

#[test]
fn a_rename_is_the_same_work_however_many_accounts_name_the_program() {
    let rename_with = |agents| {
        let (store, _, _) = named_by(agents);
        store.borrow_mut().work = ::program::Work::default();
        follow(&store, "harness", "o/harness");
        store.borrow().work
    };
    assert_eq!(rename_with(1), rename_with(40));
}

#[test]
fn a_script_and_whom_an_account_answers_read_as_the_id_a_renamed_program_runs_under() {
    let (store, manager, agents) = named_by(2);
    let calls = |account: Account| match account.control {
        Control::Program { script, .. } => script.map(|script| script.calls),
        other => panic!("{other:?}"),
    };
    for (from, to) in [("harness", "o/harness"), ("o/harness", "p/harness")] {
        follow(&store, from, to);
        let managed = Query::Managed {
            by: manager,
            page: PageRequest {
                after: None,
                limit: Some(9),
            },
        };
        let listed = match query(&store, managed) {
            Reply::Accounts(accounts) => accounts.items,
            other => panic!("{other:?}"),
        };
        assert_eq!(listed.len(), agents.len());
        for account in listed {
            assert_eq!(calls(account).as_deref(), Some(to));
        }
        for agent in &agents {
            assert_eq!(calls(get(&store, *agent)).as_deref(), Some(to));
            assert_eq!(runs(&store, to, *agent).unwrap(), Some(*agent));
            assert!(runs(&store, from, *agent).is_err());
            let answers = match query(&store, Query::Answers { account: *agent }) {
                Reply::Answers(Some(Ownership::Listed(parties))) => parties,
                other => panic!("{other:?}"),
            };
            assert!(answers.contains(&Party::Program(to.into())), "{answers:?}");
            assert!(
                !answers.contains(&Party::Program(from.into())),
                "{answers:?}"
            );
        }
    }
}

#[test]
fn a_party_is_the_same_program_under_every_id_it_had() {
    let (store, _, agents) = named_by(1);
    follow(&store, "harness", "o/harness");
    let answered = |program: &str, answered| {
        let op = Op::AnswerParty {
            account: agents[0],
            party: Party::Program(program.into()),
            answered,
        };
        run(&store, &signed(&store, ALICE), op).unwrap();
        match query(&store, Query::Answers { account: agents[0] }) {
            Reply::Answers(Some(answers)) => answers,
            other => panic!("{other:?}"),
        }
    };
    let renamed = || Ownership::Listed(vec![Party::Program("o/harness".into())]);
    assert_eq!(answered("harness", true), renamed());
    assert_eq!(answered("o/harness", true), renamed());
    assert_eq!(answered("harness", false), Ownership::Owner);
}
