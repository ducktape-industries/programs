use super::*;
use crate::{Place, Placed};
use ::program::Principal;
use resource_trait::{Access, Address, Described, Posting, Resource, Resources, To, What};
use std::cell::RefCell;

pub(super) const TEAM: &str = "team";
pub(super) const LOBBY: &str = "lobby";
const SHUT: &str = "shut";

/// Whoever keeps the rooms: a program of its own, which shares nothing with chat but the traits.
pub(super) const KEEPER: &str = "hall";

thread_local! {
    pub(super) static SEATED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct Rooms;

impl Program for Rooms {
    const NAME: &'static str = KEEPER;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Rooms: resource_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Resources for Rooms {
    fn access(_: &QueryCtx, _: &str, id: &str) -> Result<Option<Access>, Error> {
        let posting = match id {
            TEAM => Posting::Asked,
            LOBBY => Posting::Anyone,
            SHUT => Posting::Closed,
            _ => return Ok(None),
        };
        Ok(Some(Access {
            posting,
            ..Access::OPEN
        }))
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        _: To,
        mut who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        let posting = <Rooms as Resources>::access(ctx, kind, id)?.map(|access| access.posting);
        who.retain(|one| match posting {
            Some(Posting::Anyone) => true,
            Some(Posting::Asked) => {
                let owns = *one == Principal::Account(ADA);
                let seated = |seat: &u64| *one == Principal::Account(*seat);
                owns || SEATED.with_borrow(|seated_there| seated_there.iter().any(seated))
            }
            Some(Posting::Closed) | None => false,
        });
        Ok(who)
    }

    fn describe(_: &QueryCtx, _: What) -> Result<Option<Described>, Error> {
        Ok(None)
    }
}

fn line() -> Line {
    SEATED.set(vec![BO]);
    let line = Line::default();
    line.store.sibling::<Rooms>(KEEPER, &MockHost::default());
    line
}

pub(super) fn at(channel: &str, thread: Option<u64>) -> Place {
    Place {
        channel: channel.into(),
        thread,
    }
}

pub(super) fn start_in(call: &str, place: &Place) -> Op {
    Op::StartIn {
        call: call.into(),
        place: place.clone(),
        invited: vec![],
    }
}

pub(super) fn join(call: &str) -> Op {
    Op::Join { call: call.into() }
}

pub(super) fn leave(call: &str) -> Op {
    Op::Leave { call: call.into() }
}

fn in_place(line: &Line, place: &Place) -> Option<Placed> {
    let Reply::Placed(placed) = Huddle::query(
        &line.reads(),
        Query::InPlace {
            place: place.clone(),
        },
    )
    .unwrap() else {
        panic!("placed reply");
    };
    placed
}

fn label(line: &Line, call: &str) -> Option<String> {
    let paths = [vec!["call".to_owned(), call.to_owned()]];
    conformance::labels::read::<Huddle>(&line.store, line.env(), &paths, 1)
        .into_iter()
        .next()
        .and_then(|(_, label)| label)
}

#[test]
fn a_members_only_room_holds_one_live_call_that_its_members_join() {
    let mut line = line();
    let team = at(TEAM, None);
    assert_eq!(line.refused(CY, start_in("c1", &team)), code::UNAUTHORIZED);
    line.ok(BO, start_in("c1", &team));
    assert_eq!(
        in_place(&line, &team),
        Some(Placed {
            call: "c1".into(),
            caller: BO,
            joined: 1,
            started: 0,
        })
    );
    assert_eq!(
        line.refused(ADA, start_in("c2", &team)),
        code::ALREADY_EXISTS
    );
    assert_eq!(line.refused(CY, join("c1")), code::UNAUTHORIZED);
    line.ok(ADA, join("c1"));
    line.ok(ADA, join("c1"));
    assert_eq!(label(&line, "c1").as_deref(), Some("Huddle · live · 2"));
    line.now += 120;
    line.ok(ADA, leave("c1"));
    line.ok(BO, leave("c1"));
    assert_eq!(in_place(&line, &team), None);
    assert_eq!(label(&line, "c1").as_deref(), Some("Huddle · ended · 2m"));
    line.ok(ADA, start_in("c2", &team));
    assert_eq!(
        in_place(&line, &team).map(|placed| placed.call),
        Some("c2".to_owned())
    );
}

#[test]
fn a_call_holds_its_place_until_it_ends() {
    let mut line = line();
    let team = at(TEAM, None);
    line.ok(BO, start_in("c1", &team));
    line.now += 100_000;
    assert_eq!(
        in_place(&line, &team).map(|placed| placed.call),
        Some("c1".to_owned())
    );
    assert_eq!(
        line.refused(ADA, start_in("c2", &team)),
        code::ALREADY_EXISTS
    );
    line.ok(BO, Op::Leave { call: "c1".into() });
    assert!(label(&line, "c1").is_some_and(|label| label.starts_with("Huddle · ended · ")));
    line.ok(ADA, start_in("c2", &team));
    assert_eq!(
        in_place(&line, &team).map(|placed| placed.call),
        Some("c2".to_owned())
    );
}

#[test]
fn who_is_in_a_place_call_is_who_joined_and_has_not_left() {
    let mut line = line();
    let team = at(TEAM, None);
    line.ok(BO, start_in("c1", &team));
    line.ok(ADA, join("c1"));
    line.now += 100_000;
    assert_eq!(in_place(&line, &team).map(|placed| placed.joined), Some(2));
    assert_eq!(label(&line, "c1").as_deref(), Some("Huddle · live · 2"));
    line.ok(BO, Op::Leave { call: "c1".into() });
    assert_eq!(in_place(&line, &team).map(|placed| placed.joined), Some(1));
    line.ok(ADA, Op::Leave { call: "c1".into() });
    assert_eq!(in_place(&line, &team), None);
    line.ok(ADA, start_in("c2", &team));
}

#[test]
fn joining_through_a_place_counts_toward_the_calls_room() {
    let mut line = line();
    let lobby = at(LOBBY, None);
    line.ok(ADA, start_in("c1", &lobby));
    for account in 100..100 + MAX_PEOPLE as u64 - 1 {
        line.ok(account, join("c1"));
    }
    assert_eq!(line.refused(99, join("c1")), code::CAPACITY);
    line.ok(100, join("c1"));
}

#[test]
fn a_joiner_who_leaves_makes_room_for_a_new_one() {
    let mut line = line();
    let lobby = at(LOBBY, None);
    line.ok(ADA, start_in("c1", &lobby));
    for account in 100..100 + MAX_PEOPLE as u64 - 1 {
        line.ok(account, join("c1"));
    }
    assert_eq!(line.refused(99, join("c1")), code::CAPACITY);
    line.ok(100, Op::Leave { call: "c1".into() });
    line.ok(99, join("c1"));
    assert_eq!(
        in_place(&line, &lobby).map(|placed| placed.joined),
        Some(MAX_PEOPLE as u64)
    );
}

#[test]
fn threads_are_places_of_their_own_and_open_rooms_take_anyone() {
    let mut line = line();
    let lobby = at(LOBBY, None);
    let thread = at(LOBBY, Some(7));
    line.ok(CY, start_in("c1", &lobby));
    line.ok(CY, start_in("c2", &thread));
    let Reply::LiveChannels(live) = Huddle::query(
        &line.reads(),
        Query::InChannels {
            channels: vec![TEAM.into(), LOBBY.into(), "nowhere".into()],
        },
    )
    .unwrap() else {
        panic!("live channels reply");
    };
    assert_eq!(live, vec![LOBBY.to_owned()]);
    let room = |id: &str| rooms_trait::room(KEEPER, id);
    let of_a_page = Resource::new("ducktape-industries/pages", "page", LOBBY);
    let places = vec![
        Address::of(room(TEAM)),
        Address::of(room(LOBBY)),
        Address::of(room(LOBBY)).threaded(Some(7)),
        Address::of(of_a_page),
    ];
    let held = <Huddle as calls_trait::Calls>::at(&line.reads(), places).unwrap();
    let held: Vec<Option<calls_trait::Held>> =
        (held.iter()).map(|held| held.as_ref()?.read()).collect();
    let joined: Vec<Option<usize>> = (held.iter())
        .map(|held| held.as_ref().map(|held| held.joined.len()))
        .collect();
    assert_eq!(joined, [Some(0), Some(1), Some(1), None]);
    let opens_the_thread = held[2].as_ref().unwrap().path.join("/");
    assert_eq!(opens_the_thread, format!("place/{LOBBY}/7"));
    let Reply::HeldAt(held) =
        Huddle::query(&line.reads(), Query::HeldAt { call: "c2".into() }).unwrap()
    else {
        panic!("held at reply");
    };
    assert_eq!(held, Some(thread.clone()));
    line.ok(DEE, join("c2"));
    assert_eq!(
        in_place(&line, &thread).map(|placed| placed.joined),
        Some(2)
    );
    assert_eq!(
        line.refused(CY, start_in("c3", &at(SHUT, None))),
        code::UNAUTHORIZED
    );
    assert_eq!(
        line.refused(CY, start_in("c3", &at("nowhere", None))),
        code::UNAUTHORIZED
    );
}

#[test]
fn where_no_program_keeps_rooms_any_more_no_call_begins_in_one_and_the_one_on_there_still_ends() {
    let mut line = line();
    let lobby = at(LOBBY, None);
    line.ok(ADA, start_in("c1", &lobby));
    line.rooms = None;
    assert_eq!(in_place(&line, &lobby), None);
    assert_eq!(
        line.refused(BO, start_in("c2", &at(TEAM, None))),
        code::UNAUTHORIZED
    );
    line.ok(ADA, leave("c1"));
    let places = vec![Address::of(rooms_trait::room(KEEPER, LOBBY))];
    let held = <Huddle as calls_trait::Calls>::at(&line.reads(), places).unwrap();
    let held = held[0].as_ref().and_then(|held| held.read());
    assert_eq!(
        held.map(|held| held.joined),
        Some(vec![]),
        "a thing like any other"
    );
}

#[test]
fn a_call_held_nowhere_still_takes_only_those_asked() {
    let mut line = line();
    line.ok(
        ADA,
        Op::Start {
            call: "c1".into(),
            invited: vec![BO],
        },
    );
    assert_eq!(line.refused(CY, join("c1")), code::UNAUTHORIZED);
    line.ok(BO, join("c1"));
    let Reply::HeldAt(held) =
        Huddle::query(&line.reads(), Query::HeldAt { call: "c1".into() }).unwrap()
    else {
        panic!("held at reply");
    };
    assert_eq!(held, None);
}
