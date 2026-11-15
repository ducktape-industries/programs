use ::program::Roles;
use abi::role::identity::FOREIGN;

use super::*;

const CROSSPOND: &str = "crosspond";

fn roles() -> Roles {
    MockHost::roles_with(abi::role::CROSSPOND, CROSSPOND)
}

fn as_crosspond() -> Env {
    Env {
        roles: roles(),
        ..env(Origin::Program(CROSSPOND.into()), None, 100)
    }
}

fn issue(store: &MockHost, link: u64, account: u64, name: &str) -> u64 {
    let op = Op::Foreign {
        link,
        account,
        name: name.into(),
    };
    run(store, &as_crosspond(), op).unwrap()
}

fn asked(store: &MockHost, query: Query) -> Reply {
    let env = Env {
        roles: roles(),
        ..env(Origin::Root, None, 100)
    };
    Identity::query(&store.query(env), query).unwrap()
}

fn named(
    store: &MockHost,
    link: u64,
    name: &str,
    after: Option<u64>,
    limit: u32,
) -> (Vec<u64>, Option<u64>) {
    let query = Query::ForeignNamed {
        link,
        name: name.into(),
        after,
        limit,
    };
    match asked(store, query) {
        Reply::Numbers { numbers, next } => (numbers, next),
        other => panic!("{other:?}"),
    }
}

#[test]
fn only_the_crosspond_role_issues_a_foreign_account() {
    let store = memory();
    let op = Op::Foreign {
        link: 1,
        account: 18,
        name: "eddy".into(),
    };
    assert_eq!(
        refused(&store, &root(), op.clone()).code,
        code::UNAUTHORIZED
    );
    let other = Env {
        roles: roles(),
        ..env(Origin::Program("chat".into()), None, 100)
    };
    assert_eq!(refused(&store, &other, op).code, code::UNAUTHORIZED);
}

#[test]
fn a_user_over_a_link_gets_one_account_from_foreign_up_and_keeps_it() {
    let store = memory();
    let eddy = issue(&store, 1, 18, "eddy");
    assert_eq!(eddy, FOREIGN | 1);
    assert_eq!(issue(&store, 1, 18, "eddy"), eddy);
    assert_eq!(issue(&store, 2, 18, "eddy"), FOREIGN | 2);
    let of = Query::OfForeign {
        link: 1,
        account: 18,
    };
    assert_eq!(asked(&store, of), Reply::Number(Some(eddy)));
    let account = get(&store, eddy);
    assert_eq!(
        account.control,
        Control::Foreign {
            link: 1,
            account: 18
        }
    );
    assert_eq!(account.card.name, "eddy");
}

#[test]
fn foreign_named_follows_the_name_the_packets_carry_a_page_at_a_time() {
    let store = memory();
    let first = issue(&store, 1, 18, "sam");
    let second = issue(&store, 1, 19, "sam");
    issue(&store, 2, 20, "sam");
    assert_eq!(named(&store, 1, "sam", None, 1), (vec![first], Some(first)));
    assert_eq!(
        named(&store, 1, "sam", Some(first), 1),
        (vec![second], None)
    );
    issue(&store, 1, 18, "samuel");
    assert_eq!(named(&store, 1, "sam", None, 8), (vec![second], None));
    assert_eq!(named(&store, 1, "samuel", None, 8), (vec![first], None));
    assert_eq!(get(&store, first).card.name, "samuel");
}

#[test]
fn only_crosspond_runs_a_foreign_account_and_it_holds_no_keys_or_name_of_its_own() {
    let store = memory();
    let eddy = issue(&store, 1, 18, "eddy");
    let runs = |program: &str| Query::Runs {
        program: program.into(),
        account: eddy,
    };
    assert_eq!(asked(&store, runs(CROSSPOND)), Reply::Number(Some(eddy)));
    let root = Env {
        roles: roles(),
        ..env(Origin::Root, None, 100)
    };
    let refused_run = Identity::query(&store.query(root), runs("chat")).unwrap_err();
    assert_eq!(refused_run.code, code::UNAUTHORIZED);
    let itself = Env {
        roles: roles(),
        ..env(
            Origin::Program(CROSSPOND.into()),
            Some(Principal::Account(eddy)),
            100,
        )
    };
    let rename = Op::SetName {
        account: eddy,
        name: "boss".into(),
    };
    assert_eq!(refused(&store, &itself, rename).code, code::WRONG_STATE);
}

#[test]
fn a_node_reads_a_key_s_a_program_s_and_a_link_user_s_account_as_carrier_reads() {
    use abi::carrier::{self, identity};
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let forge = account_of(&store, "forge");
    let eddy = issue(&store, 1, 18, "eddy");
    let read = |read| {
        let env = Env {
            roles: roles(),
            ..env(Origin::Root, None, 100)
        };
        Identity::read(&store.query(env), carrier::Read::Identity(read)).unwrap()
    };
    let account = |number| carrier::Answer::Identity(identity::Answer::Account(number));
    assert_eq!(
        read(identity::Read::Account(ALICE.to_vec())),
        account(Some(alice))
    );
    assert_eq!(read(identity::Read::Account(BOB.to_vec())), account(None));
    assert_eq!(
        read(identity::Read::OfProgram("forge".into())),
        account(Some(forge))
    );
    let foreign = |link| identity::Read::OfForeign { link, account: 18 };
    assert_eq!(read(foreign(1)), account(Some(eddy)));
    assert_eq!(read(foreign(3)), account(None));
}
