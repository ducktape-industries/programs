// The faces the program's own code brings: lent from a network's first block, or by the upgrade that
// first brings them, and never over a list the network set.

use std::borrow::Cow;
use std::path::PathBuf;

use ::program::section::MODULE;
use ::program::{BlobId, HashKind};
use programs_role::{Entry, Query as Asked, Reply as Answered};
use wasm_encoder::{CustomSection, Module};

use super::stand_ins::{face, held, lent, looks, the_vote_sets};
use super::*;
use crate::stand_ins::{FACES, lend_those_brought};
use crate::{Look, StandIn};

#[path = "../../program/faces.rs"]
mod faces;

const LOOKS: [(Look, &str); 6] = [
    (Look::Asleep, "asleep"),
    (Look::Working, "working"),
    (Look::WorkingOn, "working-on"),
    (Look::Asking, "asking"),
    (Look::Glad, "glad"),
    (Look::Stuck, "stuck"),
];

/// The programs role, which names one code for every program.
struct Roster;

impl ::program::Program for Roster {
    const NAME: &'static str = "programs";
    type Op = BlobId;
    type Query = Asked;
    type Reply = Answered;

    fn execute(ctx: &::program::ExecCtx, code: BlobId) -> Result<(), ::program::Error> {
        ctx.set(b"code", abi::encode(&code));
        Ok(())
    }

    fn query(ctx: &::program::QueryCtx, asked: Asked) -> Result<Answered, ::program::Error> {
        let Asked::Program(program) = asked else {
            panic!("{asked:?}");
        };
        let code = abi::decode(&ctx.get(b"code").expect("a code is named")).unwrap();
        Ok(Answered::Program {
            height: ctx.env().height,
            entry: Some(Entry {
                program,
                code,
                params: Vec::new(),
            }),
        })
    }
}

fn runs(store: &MockHost, code: Vec<u8>) {
    let kept = store.exec(MockHost::env("blobs"));
    let code = kept.blob_put(HashKind::Sha256, "program", code).unwrap();
    let roster = MockHost::default();
    store.sibling::<Roster>(MockHost::role(abi::role::PROGRAMS), &roster);
    Roster::execute(&roster.exec(MockHost::env("programs")), code).unwrap();
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/faces")
}

fn code_that_brings_them() -> Vec<u8> {
    let mut module = Module::new();
    module.section(&CustomSection {
        name: FACES.into(),
        data: Cow::Owned(faces::packed(&folder())),
    });
    module.finish()
}

pub(super) fn upgrading(store: &MockHost) -> ::program::ExecCtx {
    store.exec(MockHost::env(crate::PROGRAM))
}

fn listed(store: &MockHost) -> Vec<StandIn> {
    let page = PageRequest::first(100);
    match query(store, Query::StandIns { page }) {
        Reply::StandIns(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_network_lends_them_from_its_founding_on() {
    let store = memory();
    runs(&store, code_that_brings_them());
    Identity::init(&store.exec(root()), &[]).unwrap();
    let lent = listed(&store);
    assert_eq!(lent.len(), 64);
    assert_eq!(held(&store).len(), 64 * 7, "each once, and no two alike");

    let kept = store.query(MockHost::env(crate::PROGRAM));
    let bytes = |picture| kept.blob_get(picture).expect("a picture is held").body;
    for (at, face) in (1..).zip(&lent) {
        let drawn = |named: &str| {
            let file = folder().join(format!("{at:02}/{named}.webp"));
            std::fs::read(file).unwrap()
        };
        assert!(bytes(face.avatar) == drawn("avatar"), "{at}");
        let shown = face.looks.iter().map(|shown| shown.look);
        assert!(shown.eq(LOOKS.map(|(look, _)| look)), "{at}");
        for (shown, (look, named)) in face.looks.iter().zip(LOOKS) {
            assert!(bytes(shown.picture) == drawn(named), "{at} {look:?}");
        }
    }

    let alice = create(&store, ALICE, "Alice");
    let bot = create_agent(&store, ALICE, "Bot");
    for account in [alice, bot] {
        let theirs = &lent[(account % 64) as usize];
        let worn = face(&store, account);
        assert_eq!(worn.avatar, Some(theirs.avatar));
        assert_eq!(looks(&worn), theirs.looks);
    }
}

#[test]
fn they_are_let_go_as_the_network_sets_a_list_of_its_own() {
    let store = memory();
    runs(&store, code_that_brings_them());
    Identity::init(&store.exec(root()), &[]).unwrap();
    let brought = listed(&store);
    let swan = lent(&store, "swan");
    the_vote_sets(&store, &[&swan]);
    let kept = store.query(MockHost::env(crate::PROGRAM));
    for face in &brought {
        assert_eq!(kept.blob_stat(face.avatar), None);
        for shown in &face.looks {
            assert_eq!(kept.blob_stat(shown.picture), None);
        }
    }
}

#[test]
fn an_upgrade_lends_them_where_none_were_ever_set() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    runs(&store, code_that_brings_them());
    moves::walked(|| upgrading(&store), crate::upgrade::MOVES);
    assert_eq!(listed(&store).len(), 64);
    assert_ne!(face(&store, alice).avatar, None);
}

#[test]
fn an_upgrade_that_lands_while_the_code_before_it_is_named_lends_them_a_run_later() {
    let store = memory();
    runs(&store, MODULE.to_vec());
    let again = lend_those_brought(&upgrading(&store), None).unwrap();
    assert!(again.is_some());
    runs(&store, code_that_brings_them());
    let over = lend_those_brought(&upgrading(&store), again).unwrap();
    assert_eq!((over, listed(&store).len()), (None, 64));
}

#[test]
fn a_code_that_brings_none_is_asked_twice_and_lends_none() {
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    runs(&store, MODULE.to_vec());
    let again = lend_those_brought(&upgrading(&store), None).unwrap();
    let over = lend_those_brought(&upgrading(&store), again).unwrap();
    assert_eq!((over, listed(&store)), (None, Vec::new()));
    assert_eq!(face(&store, alice).avatar, None);
}

#[test]
fn a_list_the_network_set_stays_as_it_is_an_empty_one_too() {
    let store = memory();
    runs(&store, code_that_brings_them());
    let swan = lent(&store, "swan");
    for set in [vec![&swan], Vec::new()] {
        the_vote_sets(&store, &set);
        let before = held(&store);
        let over = lend_those_brought(&upgrading(&store), None).unwrap();
        assert_eq!(over, None);
        assert!(listed(&store).iter().eq(set));
        assert_eq!(held(&store), before);
    }
}

#[test]
fn the_program_carries_them_in_the_section_it_reads() {
    let program = include_str!("../../program/src/lib.rs");
    assert!(program.contains(&format!("link_section = \"{FACES}\"")));
}
