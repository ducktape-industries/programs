//! Who may do what a name's holder may, told to whoever may not.
use identity_contract::mock::HostIdentity;
use identity_contract::{Kind, Profile};
use program::MockHost;

use crate::{Holder, who_may};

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

#[test]
fn a_name_the_vote_holds_is_asked_of_the_vote_where_a_vote_reaches_the_program() {
    let says = told(FILLED, Holder::Vote);
    assert!(says.contains("only the validators' vote"), "{says}");
    assert!(says.contains("as a vote of the role files"), "{says}");
}

#[test]
fn a_name_the_vote_holds_that_fills_no_role_is_handed_on_first() {
    let says = told(APP, Holder::Vote);
    assert!(says.contains("no vote reaches o/task"), "{says}");
    assert!(says.contains("programs Own"), "{says}");
    assert!(!says.contains("or the validators' vote"), "{says}");
}

#[test]
fn a_name_an_account_holds_names_that_account_and_the_vote_only_where_it_reaches() {
    let says = told(APP, Holder::Account(7));
    assert!(says.contains("only account 7"), "{says}");
    assert!(!says.contains("vote"), "{says}");
    let says = told(FILLED, Holder::Accounts(vec![7, 9]));
    assert!(says.contains("one of the accounts 7, 9"), "{says}");
    assert!(says.contains("as a vote of the role files"), "{says}");
}

#[test]
fn an_account_nobody_signs_for_is_not_sent_to_be_asked() {
    let says = told(APP, Holder::Account(LIBRARY));
    assert!(says.contains("it is the program o/library's own"), "{says}");
    assert!(!says.contains("Ask account"), "{says}");
    let says = told(APP, Holder::Accounts(vec![7, LIBRARY]));
    assert!(says.contains("Ask account 7 "), "{says}");
}

#[test]
fn a_name_nobody_is_seen_to_hold_is_not_said_to_be_the_votes() {
    for program in [APP, FILLED] {
        let says = told(program, None);
        assert!(says.contains("sees nobody who holds it"), "{says}");
        assert!(says.contains("list the names that run"), "{says}");
        assert!(!says.contains("programs Own"), "{says}");
        assert!(!says.contains("vote holds"), "{says}");
    }
    let says = told(FILLED, None);
    assert!(says.contains("as a vote of the role files"), "{says}");
}

#[test]
fn a_name_kept_for_a_key_with_no_account_yet_sends_nobody_to_ask_that_account() {
    for program in [APP, FILLED] {
        let says = told(program, Holder::Key(vec![5]));
        assert!(
            says.contains("there is none yet") || says.contains("There is none yet"),
            "{says}"
        );
        assert!(!says.contains("Ask the first account"), "{says}");
        assert!(says.contains("Ask each validator"), "{says}");
    }
    assert!(told(APP, Holder::Key(vec![5])).contains("programs Own"));
}
