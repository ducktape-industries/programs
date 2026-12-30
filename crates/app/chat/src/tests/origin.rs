//! The program's own path, run natively: the sender the host resolved, and the identity role's
//! profiles paged through chat. Each refusal leaves the store as it was.
use ::program::{Env, Origin};
use abi::open::Open;
use identity_role::mock::HostIdentity as _;
use identity_role::{KnownPage, Which};
use store::PageRows;

use super::*;
use crate::{Category, Kind, Known, Profile, Standing};

const ADA_KEY: [u8; 32] = [1; 32];
const LONE_KEY: [u8; 32] = [2; 32];

fn identity() -> Vec<Profile> {
    let profile = |number: u64, kind| Profile {
        number,
        name: format!("user{number}"),
        kind,
    };
    vec![
        profile(1, Kind::User),
        profile(2, Kind::User),
        profile(
            3,
            Kind::Program {
                script: None,
                manager: 1,
                category: Category::Agent,
                standing: Standing::Active,
            },
        ),
    ]
}

fn store() -> MockHost {
    let store = MockHost::default();
    store.identity(identity());
    store.sibling::<conversations::Conversations>(conversations::PROGRAM, &MockHost::default());
    store
}

fn env(origin: Origin, sender: Option<Principal>) -> Env {
    Env {
        time: 1000,
        origin,
        sender,
        ..MockHost::env(crate::PROGRAM)
    }
}

fn key(key: &[u8], account: Option<u64>) -> Env {
    Env {
        time: 1000,
        ..MockHost::env(crate::PROGRAM).signed(key, account)
    }
}

fn ada() -> Env {
    key(&ADA_KEY, Some(1))
}

fn root() -> Env {
    env(Origin::Root, Some(Principal::Root))
}

#[track_caller]
fn refused(store: &MockHost, env: Env, op: Op) -> String {
    let ctx = store.exec(env);
    store.refused(|| crate::Chat::execute(&ctx, op)).code
}

fn reads(store: &MockHost) -> ::program::QueryCtx {
    store.query(env(Origin::Root, None))
}

fn owner(store: &MockHost, id: &str) -> Principal {
    crate::state::channel(&reads(store), id).unwrap().owner
}

#[test]
fn a_write_acts_as_its_sender() {
    let store = store();
    crate::Chat::execute(&store.exec(ada()), create("a", PostPolicy::Open)).unwrap();
    assert_eq!(owner(&store, "a"), Principal::Account(1));
    let forge = env(Origin::Program("forge".into()), Some(FORGE));
    crate::Chat::execute(&store.exec(forge), create("forge:c", PostPolicy::Open)).unwrap();
    assert_eq!(owner(&store, "forge:c"), FORGE);
    crate::Chat::execute(&store.exec(root()), create("d", PostPolicy::Open)).unwrap();
    assert_eq!(owner(&store, "d"), Principal::Root);
}

fn every_op() -> Vec<Op> {
    let general = || "general".to_string();
    vec![
        create("room", PostPolicy::Open),
        Op::CreateDmChannel {
            counterpart: 1,
            name: "ada".into(),
        },
        Op::RenameChannel {
            channel_id: general(),
            name: "renamed".into(),
        },
        Op::SetChannelArchived {
            channel_id: general(),
            archived: true,
        },
        Op::SetPostPolicy {
            channel_id: general(),
            post_policy: PostPolicy::MembersOnly,
        },
        Op::SetChannelMeta {
            channel_id: general(),
            key: "rules".into(),
            value: "be brief".into(),
        },
        Op::Join {
            channel_id: general(),
            joined: true,
        },
        Op::SetMembership {
            channel_id: general(),
            principal: Principal::Account(3),
            member: true,
        },
    ]
}

#[test]
fn a_key_writes_only_once_it_holds_an_account() {
    let store = store();
    crate::Chat::execute(&store.exec(ada()), create("general", PostPolicy::Open)).unwrap();
    for op in every_op() {
        let why = format!("{op:?}");
        assert_eq!(
            refused(&store, key(&LONE_KEY, None), op),
            code::UNAUTHORIZED,
            "{why}"
        );
    }
    let bo = || key(&LONE_KEY, Some(2));
    crate::Chat::execute(&store.exec(bo()), create("bo", PostPolicy::Open)).unwrap();
    assert_eq!(owner(&store, "bo"), Principal::Account(2));
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    crate::Chat::execute(&store.exec(bo()), join).unwrap();
    let seat = ("general".to_owned(), Principal::Account(2));
    assert!(crate::state::MEMBERS.has(&reads(&store), &seat));
}

#[test]
fn the_roster_pages_through_the_identity_role() {
    const PAST_TWO: &[u8] = b"past account 2";
    let store = store();
    let two_at_once = |_: Env, asked: &[u8]| {
        let asked = abi::decode(asked).unwrap();
        let identity_role::Query::Find {
            which: Which::Every,
            page,
        } = asked
        else {
            panic!("the roster asks for everyone, not {asked:?}");
        };
        let (shown, next) = match page.after.as_deref() {
            None => (0..2, Some(PAST_TWO.to_vec())),
            Some(after) => {
                assert_eq!(after, PAST_TWO, "the role's own cursor comes back to it");
                (2..3, None)
            }
        };
        let known = identity().drain(shown).map(Known::from).collect::<Vec<_>>();
        let items = known.iter().map(Open::of).collect();
        let accounts = PageRows { items, next };
        let listed = KnownPage {
            accounts,
            all: None,
        };
        Ok(abi::encode(&identity_role::Reply::Listed(listed)))
    };
    let identity = MockHost::role(abi::role::IDENTITY);
    let mut held = store.borrow_mut();
    held.siblings.insert(identity, Box::new(two_at_once));
    drop(held);
    let page = |after: Option<Vec<u8>>| {
        let asked = Query::Accounts {
            page: PageRequest {
                after,
                limit: Some(2),
            },
        };
        let Reply::Accounts(page) = crate::Chat::query(&reads(&store), asked).unwrap() else {
            panic!("accounts answer accounts");
        };
        page
    };
    let first = page(None);
    let numbers = |rows: &[Profile]| rows.iter().map(|row| row.number).collect::<Vec<_>>();
    assert_eq!(numbers(&first.items), [1, 2]);
    assert_eq!(first.items[0].name, "user1");
    let rest = page(first.next);
    assert_eq!(numbers(&rest.items), [3]);
    assert!(matches!(
        rest.items[0].kind,
        Kind::Program { manager: 1, .. }
    ));
    assert_eq!(rest.next, None);
}
