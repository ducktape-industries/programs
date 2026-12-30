//! The recorded versions of the trait, each grown only at its end, and the newest the types here; and a
//! shop that shows its posters outside: whoever holds a poster's key reads that poster and nothing
//! else, and identity alone tells the shop of a key.
use std::path::Path;

use access_contract::{Query as Lists, Readable, Reply as Told};
use identity_contract::ResourceAddress;
use identity_contract::mock::{HostIdentity as _, Roster};
use program::implements::{Called, Implements};
use program::within::{Within, record};
use program::{Env, MockHost, Program, Roles, code};

use super::*;
use crate as shareable_trait;

const SHOP: &str = "acme/shop";
const LINK: [u8; 32] = [5; 32];
const ALICE: AccountNumber = 7;
const BOB: AccountNumber = 8;

struct Shop;

impl Program for Shop {
    const NAME: &'static str = SHOP;
    type Op = u64;
    type Query = u64;
    type Reply = u64;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Shop: shareable_trait));

    fn execute(_: &ExecCtx, _: u64) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, _: u64) -> Result<u64, Error> {
        Ok(0)
    }
}

fn is_a_poster(kind: &str, id: &str) -> bool {
    kind == "poster" && id == "12"
}

impl Shareable for Shop {
    fn may_open(
        _: &QueryCtx,
        kind: &str,
        id: &str,
        who: Option<AccountNumber>,
    ) -> Result<bool, Error> {
        Ok(is_a_poster(kind, id) && who != Some(BOB))
    }

    fn shown(
        _: &QueryCtx,
        kind: &str,
        id: &str,
        after: Option<&[u8]>,
    ) -> Result<Option<Shown>, Error> {
        let part = match after {
            None => Shown {
                next: Some(vec![1]),
                ..Shown::text("Summer sale", "Everything goes.")
            },
            Some(_) => Shown::text("Summer sale", "Until Sunday."),
        };
        Ok(is_a_poster(kind, id).then_some(part))
    }

    fn file(
        _: &QueryCtx,
        kind: &str,
        id: &str,
        file: &str,
        offset: u64,
    ) -> Result<Option<Part>, Error> {
        let drawing = Part {
            of: vec![9],
            bytes: vec![offset as u8],
            ends: true,
        };
        Ok((is_a_poster(kind, id) && file == "drawing").then_some(drawing))
    }
}

fn the(program: &str, id: &str) -> ResourceAddress {
    ResourceAddress {
        program: program.into(),
        kind: "poster".into(),
        id: id.into(),
    }
}

fn letting(place: ResourceAddress) -> MockHost {
    let host = MockHost::default();
    host.identity_letting(Roster::users([ALICE, BOB]), [(LINK.to_vec(), place)]);
    host
}

fn by_a_stranger(key: [u8; 32], roles: Roles) -> Env {
    Env {
        roles,
        ..MockHost::env(SHOP).signed(key, None)
    }
}

/// The roles of a network whose access role nobody fills, as most leave it.
fn without_lists() -> Roles {
    let roles = MockHost::roles();
    let filled = roles.iter().filter(|(role, _)| *role != abi::role::ACCESS);
    filled
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect()
}

fn answered(host: &MockHost, env: Env, query: &Query) -> Reply {
    let asked = Called::by_anyone(NAME, query);
    program::query::<Shop>(&host.query(env), &asked).unwrap();
    abi::decode(&host.take_response()).unwrap()
}

fn shown(host: &MockHost, env: Env, after: Option<Vec<u8>>) -> Option<Shown> {
    match answered(host, env, &Query::Shown { after }) {
        Reply::Shown(shown) => shown.map(|shown| shown.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn file(host: &MockHost, env: Env) -> Option<Part> {
    let asked = Query::File {
        file: "drawing".into(),
        offset: 3,
    };
    match answered(host, env, &asked) {
        Reply::File(part) => part.map(|part| part.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}

#[test]
fn whoever_holds_a_key_reads_the_thing_it_is_for_part_by_part_and_its_files() {
    let host = letting(the(SHOP, "12"));
    let holder = || by_a_stranger(LINK, without_lists());
    let first = shown(&host, holder(), None).unwrap();
    assert_eq!(
        (first.title.as_str(), first.text.as_str()),
        ("Summer sale", "Everything goes.")
    );
    let rest = shown(&host, holder(), first.next).unwrap();
    assert_eq!((rest.text.as_str(), rest.next), ("Until Sunday.", None));
    let drawing = file(&host, holder()).unwrap();
    assert_eq!((drawing.of, drawing.bytes), (vec![9], vec![3]));
}

#[test]
fn whoever_holds_a_key_is_told_from_nobody_and_never_passes_for_an_account() {
    let host = letting(the(SHOP, "12"));
    let reads = |key| {
        let ctx = host.query(by_a_stranger(key, without_lists()));
        ctx.reading().unwrap()
    };
    let holder = reads(LINK);
    let Reading::Ephemeral(held) = &holder else {
        panic!("{holder:?}");
    };
    assert_eq!(held.place, the(SHOP, "12"));
    assert_eq!(holder.account(), None);
    assert!(holder.sees(None));
    assert!(!holder.sees(Some(ALICE)));
    assert_eq!(reads([6; 32]), Reading::Account(None));
}

#[test]
fn a_key_that_opens_nothing_here_is_answered_none_whatever_the_reason() {
    let elsewhere = letting(the("acme/wiki", "12"));
    let taken_down = letting(the(SHOP, "13"));
    let of_a_poster = letting(the(SHOP, "12"));
    for (host, key) in [
        (&elsewhere, LINK),
        (&taken_down, LINK),
        (&of_a_poster, [6; 32]),
    ] {
        let env = || by_a_stranger(key, without_lists());
        assert_eq!(shown(host, env(), None), None);
        assert_eq!(file(host, env()), None);
    }
}

#[test]
fn a_program_whose_read_list_keeps_strangers_out_shows_them_nothing() {
    let host = letting(the(SHOP, "12"));
    let lists = |unread: Vec<ProgramId>| {
        let listed = move |_: Env, request: &[u8]| match abi::decode::<Lists>(request).unwrap() {
            Lists::Readable {
                reader: Reader::Key(key),
            } if key == LINK => Ok(abi::encode(&Told::Readable(Readable {
                account: None,
                unread: unread.clone(),
            }))),
            other => panic!("{other:?}"),
        };
        let access = MockHost::role(abi::role::ACCESS);
        host.borrow_mut().siblings.insert(access, Box::new(listed));
    };
    let holder = || by_a_stranger(LINK, MockHost::roles());
    lists(vec!["acme/wiki".into()]);
    assert!(shown(&host, holder(), None).is_some());
    lists(vec!["acme/wiki".into(), SHOP.into()]);
    assert_eq!(shown(&host, holder(), None), None);
    assert_eq!(file(&host, holder()), None);
}

#[test]
fn a_key_is_taken_for_what_is_shown_to_read_it_and_by_whoever_may_show_it() {
    let host = letting(the(SHOP, "12"));
    let identity = MockHost::role(abi::role::IDENTITY);
    let taken = |from: Env, id: &str, rights, by| {
        let opening = Op::Opening {
            kind: "poster".into(),
            id: id.into(),
            rights,
            by,
        };
        let payload = Called::sealed(NAME, &opening);
        host.attempt(|| program::execute::<Shop>(&host.exec(from), &payload))
    };
    let from_identity = || MockHost::env(SHOP).from_program(identity.clone(), None);
    let read = Rights::Read;
    taken(from_identity(), "12", read, Some(ALICE)).unwrap();
    taken(from_identity(), "12", read, None).unwrap();
    let more_than_reading = Rights::Other(1);
    let by_alice = MockHost::env(SHOP).signed([1; 32], Some(ALICE));
    for (from, id, rights, by, code) in [
        (from_identity(), "13", read, Some(ALICE), code::NOT_FOUND),
        (from_identity(), "13", read, None, code::NOT_FOUND),
        (from_identity(), "12", read, Some(BOB), code::UNAUTHORIZED),
        (
            from_identity(),
            "12",
            more_than_reading,
            None,
            code::UNAUTHORIZED,
        ),
        (by_alice, "12", read, Some(ALICE), code::UNAUTHORIZED),
    ] {
        assert_eq!(taken(from, id, rights, by).unwrap_err().code, code);
    }
}

#[test]
fn a_client_written_from_the_guide_asks_identity_by_the_tags_it_has() {
    let guide = include_str!("../README.md");
    let asked = identity_contract::Query::Opens { key: vec![1; 32] };
    let told = identity_contract::Reply::Opens(None);
    let asks = format!("being the public key: tag {},", abi::encode(&asked)[0]);
    let answers = format!("The answer is tag {} ", abi::encode(&told)[0]);
    assert!(guide.contains(&asks), "{asks}");
    assert!(guide.contains(&answers), "{answers}");
}
