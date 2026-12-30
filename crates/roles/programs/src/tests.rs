//! Who may do what a name's holder may, told to whoever may not, and an id that names no program.
use identity_role::mock::HostIdentity;
use identity_role::{Kind, Profile};
use program::MockHost;

use crate::holder::who_may;
use crate::older::Older;
use crate::{Change, Entry, Holder, Op, Scheduled, Step, no_program};

const APP: &str = "o/task";
const FILLED: &str = "o/files";
const LIBRARY: u64 = 40;

fn told(sent_to: &str, holder: impl Into<Option<Holder>>) -> String {
    let host = MockHost::default();
    let profile = |number, kind| Profile {
        number,
        name: String::new(),
        kind,
    };
    host.identity(vec![
        profile(7, Kind::User),
        profile(9, Kind::User),
        profile(LIBRARY, Kind::System("o/library".into())),
    ]);
    let mut env = MockHost::env(sent_to);
    env.roles = MockHost::roles_with("files", FILLED);
    who_may(&host.query(env), sent_to, holder.into().as_ref(), "sets it")
}

const BY_THE_SCHEDULER: &str = "Book { when: ThisBlock, target: o/task, payload: this op's bytes }";

#[test]
fn a_name_the_vote_holds_is_asked_of_the_vote_whether_its_program_fills_a_role_or_none() {
    let by_role = told(FILLED, Holder::Vote);
    assert!(by_role.contains("as a vote of the role files"), "{by_role}");
    let by_the_scheduler = told(APP, Holder::Vote);
    let asked = by_the_scheduler.contains(BY_THE_SCHEDULER);
    assert!(asked, "{by_the_scheduler}");
    for says in [by_role, by_the_scheduler] {
        assert!(says.contains("only the validators' vote"), "{says}");
        assert!(!says.contains("Own"), "{says}");
    }
}

#[test]
fn a_name_an_account_holds_names_that_account_and_the_vote() {
    let says = told(APP, Holder::Account(7));
    assert!(says.contains("only account 7"), "{says}");
    assert!(says.contains(BY_THE_SCHEDULER), "{says}");
    assert!(says.ends_with("Ask account 7 to send this op"), "{says}");
    let says = told(FILLED, Holder::Accounts(vec![7, 9]));
    assert!(says.contains("one of the accounts 7, 9"), "{says}");
    assert!(says.contains("as a vote of the role files"), "{says}");
}

#[test]
fn an_account_nobody_signs_for_is_not_sent_to_be_asked() {
    let says = told(APP, Holder::Account(LIBRARY));
    assert!(says.contains("it is the program o/library's own"), "{says}");
    assert!(!says.contains("Ask account"), "{says}");
    assert!(says.ends_with("sends o/task this op as the vote"), "{says}");
    let says = told(APP, Holder::Accounts(vec![7, LIBRARY]));
    assert!(says.ends_with("Ask account 7 to send this op"), "{says}");
}

#[test]
fn a_name_nobody_is_seen_to_hold_is_not_said_to_be_the_votes() {
    for program in [APP, FILLED] {
        let says = told(program, None);
        assert!(says.contains("sees nobody who holds it"), "{says}");
        assert!(says.contains("lists the names that run"), "{says}");
        assert!(!says.contains("vote, which holds"), "{says}");
    }
    let says = told(FILLED, None);
    assert!(says.contains("as a vote of the role files"), "{says}");
}

#[test]
fn a_name_kept_for_a_key_with_no_account_yet_sends_nobody_to_ask_that_account() {
    for program in [APP, FILLED] {
        let says = told(program, Holder::Key(vec![5]));
        assert!(says.contains("there is none yet"), "{says}");
        assert!(!says.contains("Ask the first account"), "{says}");
        assert!(says.contains("Ask the person who manages each validator's computer, never the computer's own account,"), "{says}");
    }
    assert!(told(APP, Holder::Key(vec![5])).contains(BY_THE_SCHEDULER));
}

#[test]
fn an_id_that_names_no_program_is_told_the_ones_of_its_last_name_that_run() {
    let runs = ["crosspond", "o/chat", "p/chat"].map(|program| Entry {
        program: program.into(),
        code: abi::BlobId::Sha256([0; 32]),
        params: Vec::new(),
    });
    let says = |asked| no_program(asked, &runs);
    let none = "no program named o/rooms runs on this network";
    assert_eq!(says("o/rooms"), none);
    assert!(says("o/crosspond").ends_with("runs on this network, but crosspond does"));
    assert!(says("chat").ends_with("runs on this network, but o/chat and p/chat do"));
}

#[test]
fn an_op_from_before_schedule_is_read_as_what_it_does() {
    let step = |after: &[&str]| Step {
        change: Change::Remove(APP.into()),
        expected: None,
        after: after.iter().map(|name| (*name).to_owned()).collect(),
    };
    let read = |op: Older| Op::read(&abi::encode(&op));
    let alone = Older::OverIn {
        blocks: 60,
        change: step(&[]).change,
        expected: None,
    };
    let as_one = |changes| {
        Some(Op::Schedule {
            blocks: 60,
            changes,
        })
    };
    assert_eq!(read(alone), as_one(vec![step(&[])]));
    let several = vec![step(&[FILLED]), step(&[])];
    let together = Older::Together {
        blocks: 60,
        changes: several.clone(),
    };
    assert_eq!(read(together), as_one(several));
    let scheduled = Scheduled {
        height: 9,
        change: step(&[]).change,
    };
    let after = Older::After {
        scheduled: scheduled.clone(),
        expected: None,
        after: vec![FILLED.into()],
    };
    let at_a_block = Op::ScheduleOver {
        scheduled,
        expected: None,
    };
    assert_eq!(read(after), Some(at_a_block.clone()));
    assert_eq!(Op::read(&abi::encode(&at_a_block)), Some(at_a_block));
    assert_eq!(Op::read(&[200]), None);
}
