//! What the identity role is asked, answered from the rows the older questions are answered from.
use ::program::{BlobId, HashKind};
use abi::open::Open;
use identity_contract::{
    Asker, Change, Ground, Known, KnownPage, Look, Nature, ReadsFor, Reference, Shown, Sort, Which,
};

use super::foreign::{asked, issue};
use super::*;

const FORGE: &str = "forge";

fn who(store: &MockHost, are: Vec<Reference>) -> Vec<Option<Known>> {
    match asked(store, Query::Who { are }) {
        Reply::Known(known) => (known.iter())
            .map(|known| known.as_ref().map(|known| known.read().unwrap()))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn known(store: &MockHost, account: u64) -> Known {
    let mut known = who(store, vec![Reference::Account(account)]);
    known.remove(0).expect("the account exists")
}

fn found(store: &MockHost, which: Which) -> (Vec<u64>, Option<u64>) {
    let mut numbers = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(1),
        };
        let which = which.clone();
        let Reply::Listed(KnownPage { accounts, all }) = asked(store, Query::Find { which, page })
        else {
            panic!("Find answers a list");
        };
        numbers.extend(
            accounts
                .items
                .iter()
                .map(|known| known.read().unwrap().number),
        );
        after = accounts.next;
        if after.is_none() {
            return (numbers, all);
        }
    }
}

fn read_for(store: &MockHost, asker: Asker) -> ReadsFor {
    match query(store, Query::ReadFor { asker }) {
        Reply::ReadFor(told) => told.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn picture(store: &MockHost, body: &[u8]) -> BlobId {
    let ctx = store.exec(root());
    ctx.blob_put(HashKind::Sha256, "picture", body.to_vec())
        .unwrap()
}

#[test]
fn the_program_answers_what_the_role_is_asked() {
    conformance::answers::<identity_role::Contract, Identity>();
}

#[test]
fn an_account_is_told_alike_whichever_way_it_is_named() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let forge = account_of(&store, FORGE);
    let eddy = issue(&store, 1, 18, "eddy");
    let named = who(
        &store,
        vec![
            Reference::Key(ALICE.to_vec()),
            Reference::Name("alice".into()),
            Reference::Program(FORGE.into()),
            Reference::Linked {
                link: 1,
                account: 18,
            },
            Reference::Key(BOB.to_vec()),
            Reference::Program("nothing".into()),
            Reference::Linked {
                link: 2,
                account: 18,
            },
            Reference::Account(99),
        ],
    );
    let expected = [alice, alice, forge, eddy].map(|number| Some(known(&store, number)));
    assert_eq!(named[..4], expected);
    assert_eq!(named[4..], [None, None, None, None]);
    assert_eq!(known(&store, eddy).called(), "there/eddy");
    assert_eq!(known(&store, forge).nature(), Some(Nature::Program));
}

#[test]
fn an_account_says_how_it_stands_whom_it_answers_and_what_left_it() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let scout = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, scout, BOT).unwrap();
    let active = known(&store, scout);
    assert_eq!(active.keys, 1);
    assert_eq!(active.departures, 0);
    assert_eq!(active.answers, Some(Ownership::Anyone));
    assert_eq!(known(&store, alice).answers, None);
    let agent = |standing| Some(Nature::Agent { standing });
    assert_eq!(active.nature(), agent(Standing::Active));

    let narrow = Op::SetOwnership {
        account: scout,
        ownership: Ownership::Owner,
    };
    run(&store, &signed(&store, ALICE), narrow).unwrap();
    let drop = Op::RemoveKey {
        account: scout,
        key: BOT.to_vec(),
    };
    run(&store, &signed(&store, ALICE), drop).unwrap();
    let suspend = Op::Suspend { account: scout };
    run(&store, &signed(&store, ALICE), suspend).unwrap();
    let suspended = known(&store, scout);
    assert_eq!(suspended.keys, 0);
    assert_eq!(suspended.departures, 1);
    assert_eq!(suspended.answers, Some(Ownership::Owner));
    assert_eq!(suspended.standing, Standing::Suspended);
    assert_eq!(suspended.nature(), agent(Standing::Suspended));

    run(
        &store,
        &signed(&store, ALICE),
        Op::Revoke { account: scout },
    )
    .unwrap();
    assert!(known(&store, scout).revoked());
}

#[test]
fn each_list_holds_its_own_accounts_and_goes_on_where_a_page_ended() {
    let store = super::finding::founded();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let scout = create_agent(&store, ALICE, "Scout");
    let scribe = create_agent(&store, ALICE, "Scribe");
    let eddy = issue(&store, 1, 18, "eddy");
    let forge = account_of(&store, FORGE);
    let script = Script {
        calls: FORGE.into(),
        config: String::new(),
    };
    let runs = Op::SetScript {
        account: scout,
        script: Some(script),
    };
    run(&store, &signed(&store, ALICE), runs).unwrap();
    let block = Op::Block {
        account: bob,
        blocked: true,
    };
    run(&store, &signed(&store, ALICE), block).unwrap();

    let (every, all) = found(&store, Which::Every);
    assert_eq!(all, None);
    for number in [alice, bob, scout, scribe, eddy, forge] {
        assert!(every.contains(&number), "{number} of {every:?}");
    }
    let named = |starts: &str, programs| Which::Named {
        starts: starts.into(),
        programs,
    };
    let linked = |link, name: Option<&str>| Which::Linked {
        link,
        name: name.map(str::to_owned),
    };
    let cases = [
        (Which::Of(Sort::Agent), vec![scout, scribe], Some(2)),
        (named("sc", false), vec![scout, scribe], None),
        (named(FORGE, false), vec![], None),
        (named(FORGE, true), vec![forge], None),
        (Which::ManagedBy(alice), vec![scout, scribe], None),
        (Which::ManagedBy(bob), vec![], None),
        (Which::RunBy(FORGE.into()), vec![scout], None),
        (linked(1, None), vec![eddy], None),
        (linked(1, Some("eddy")), vec![eddy], None),
        (linked(1, Some("edward")), vec![], None),
        (linked(2, None), vec![], None),
        (Which::BlockedBy(alice), vec![bob], None),
        (Which::BlockedBy(bob), vec![], None),
    ];
    for (which, numbers, all) in cases {
        assert_eq!(found(&store, which.clone()), (numbers, all), "{which:?}");
    }
}

#[test]
fn what_an_account_shows_is_changed_by_one_op_whole_or_not_at_all() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let (face, glad) = (picture(&store, b"face"), picture(&store, b"glad"));
    let look = |picture| Change::Look {
        look: Look::Glad,
        picture,
    };
    let set = |changes| Op::SetAccount {
        account: alice,
        changes,
    };
    let all = vec![
        Change::Name("Alicia".into()),
        Change::Avatar(Some(face)),
        Change::Bio(Some("bakes".into())),
        Change::Status(Some("away".into())),
        look(Some(glad)),
    ];
    let by_another = refused(&store, &signed(&store, BOB), set(all.clone()));
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    run(&store, &signed(&store, ALICE), set(all)).unwrap();
    let shown = known(&store, alice);
    assert_eq!(shown.name, "Alicia");
    assert_eq!(shown.avatar, Some(face));
    assert_eq!(shown.bio.as_deref(), Some("bakes"));
    assert_eq!(shown.status.unwrap().text, "away");
    let looks: Vec<Shown> = shown.looks.iter().filter_map(Open::read).collect();
    let glad = Shown {
        look: Look::Glad,
        picture: glad,
    };
    assert_eq!(looks, [glad]);

    let nameless = vec![Change::Bio(None), Change::Name("  ".into())];
    refused(&store, &signed(&store, ALICE), set(nameless));
    assert_eq!(known(&store, alice).bio.as_deref(), Some("bakes"));

    let some = vec![Change::Status(None), look(None)];
    run(&store, &signed(&store, ALICE), set(some)).unwrap();
    let shown = known(&store, alice);
    assert_eq!((shown.status, shown.looks), (None, Vec::new()));
    assert_eq!((shown.name.as_str(), shown.avatar), ("Alicia", Some(face)));
}

#[test]
fn whoever_asks_a_program_is_read_for_as_the_account_that_acts_and_else_as_nobody() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let scout = create_agent(&store, ALICE, "Scout");
    add_agent_key(&store, ALICE, scout, BOT).unwrap();
    let forge = account_of(&store, FORGE);
    let script = Script {
        calls: FORGE.into(),
        config: String::new(),
    };
    let runs = Op::SetScript {
        account: scout,
        script: Some(script),
    };
    run(&store, &signed(&store, ALICE), runs).unwrap();
    let key = |key: &[u8]| Asker::Key(key.to_vec());
    let program = |account| Asker::Program {
        program: FORGE.into(),
        account,
    };
    let cases = [
        (key(ALICE), ReadsFor::Account(alice)),
        (key(BOT), ReadsFor::Account(scout)),
        (key(BOB), ReadsFor::Nobody),
        (program(None), ReadsFor::Account(forge)),
        (program(Some(scout)), ReadsFor::Account(scout)),
        (program(Some(alice)), ReadsFor::Nobody),
    ];
    for (asker, expected) in cases {
        assert_eq!(read_for(&store, asker.clone()), expected, "{asker:?}");
    }
    let suspend = Op::Suspend { account: scout };
    run(&store, &signed(&store, ALICE), suspend).unwrap();
    assert_eq!(read_for(&store, key(BOT)), ReadsFor::Nobody);
    assert_eq!(read_for(&store, program(Some(scout))), ReadsFor::Nobody);
}

#[test]
fn an_agent_acts_as_itself_and_whoever_it_is_under() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let bob = create(&store, BOB, "Bob");
    let scout = create_agent(&store, ALICE, "Scout");
    let under = |by| {
        let asked = Query::ActsAs {
            among: vec![bob, alice, scout],
            on: Ground::Under(by),
        };
        match query(&store, asked) {
            Reply::MayActFor(accounts) => accounts,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(under(scout), [alice, scout]);
    assert_eq!(under(alice), [alice]);
    let suspend = Op::Suspend { account: scout };
    run(&store, &signed(&store, ALICE), suspend).unwrap();
    assert_eq!(under(scout), [0; 0]);
}
