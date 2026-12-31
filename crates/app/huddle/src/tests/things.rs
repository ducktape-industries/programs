//! Calls at things that are no room: here the orders of a shop's own program, which knows nothing of
//! calls and answers the `resource` trait alone, on a network that may keep no rooms at all.
use std::cell::{Cell, RefCell};

use ::program::within::Sealed;
use ::program::{Error, MockChain, MockHost, Origin, Principal, Program, QueryCtx, code};
use calls_trait::Held;
use resource_trait::{
    Access, Address, Described, Label, Posting, Readers, Resource, Resources, To, What,
};

use super::heard::{access_changed, call, chain, send};
use super::places::{KEEPER, LOBBY, Rooms, TEAM, at, join, leave};
use super::{ADA, BO, CY, DEE, Line};
use crate::{Huddle, Op, PROGRAM, Place, Query, Reply, There, upgrade};

pub(super) const ORDERS: &str = "garage/orders";
/// Anyone reads it and writes at it, until it is shipped.
pub(super) const WINTER_TYRES: &str = "482";
/// ADA's own.
pub(super) const GIFT: &str = "483";
/// Of a shop abroad, whose numbers no link can name.
const ABROAD: &str = "fr/17";

thread_local! {
    static POSTING: RefCell<Posting> = const { RefCell::new(Posting::Anyone) };
    static READERS: RefCell<Readers> = const { RefCell::new(Readers::Anyone) };
    /// The shop's program answers nothing any more but that it is broken.
    static IS_BROKEN: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn opens() {
    POSTING.set(Posting::Anyone);
    READERS.set(Readers::Anyone);
    IS_BROKEN.set(false);
}

pub(super) fn breaks_down() {
    IS_BROKEN.set(true);
}

fn answers() -> Result<(), Error> {
    match IS_BROKEN.get() {
        true => Err(::program::not_found("the shop is broken")),
        false => Ok(()),
    }
}

pub(super) struct Orders;

impl Program for Orders {
    const NAME: &'static str = ORDERS;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Orders: resource_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Resources for Orders {
    fn access(_: &QueryCtx, _: &str, id: &str) -> Result<Option<Access>, Error> {
        answers()?;
        Ok(match id {
            WINTER_TYRES | ABROAD => Some(Access {
                posting: POSTING.with_borrow(Clone::clone),
                readers: READERS.with_borrow(Clone::clone),
                ..Access::OPEN
            }),
            GIFT => Some(Access {
                posting: Posting::Asked,
                readers: Readers::Peers(vec![ADA]),
                ..Access::OPEN
            }),
            _ => None,
        })
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        mut who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        let Some(access) = <Self as Resources>::access(ctx, kind, id)? else {
            return Ok(Vec::new());
        };
        let is_closed = to == To::Post && access.posting == Posting::Closed;
        who.retain(|one| !is_closed && one.account().is_some_and(|one| access.readers.admit(one)));
        Ok(who)
    }

    fn describe(_: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        answers()?;
        let What::Object { id, .. } = what else {
            return Ok(None);
        };
        let title = match id.as_str() {
            WINTER_TYRES => "Winter tyres",
            GIFT => "A gift for Cy",
            _ => return Ok(None),
        };
        Ok(Some(Described {
            at: the(&id),
            seq: None,
            label: Some(Label {
                title: title.into(),
                path: vec!["order".into(), id],
            }),
        }))
    }
}

pub(super) fn the(order: &str) -> Address {
    Address::of(Resource::new(ORDERS, "order", order))
}

pub(super) fn start_at(call: &str, order: &str, invited: &[u64]) -> Op {
    Op::StartAt {
        call: call.into(),
        at: the(order),
        invited: invited.to_vec(),
    }
}

fn shop() -> MockChain {
    opens();
    let mut chain = chain();
    chain.seat::<Orders>(ORDERS);
    chain
}

fn there(chain: &MockChain, who: u64, asked: Query) -> Option<There> {
    let who = Origin::Signed(who.to_be_bytes().to_vec());
    let Reply::There(there) = chain.query_as(who, PROGRAM, &asked).unwrap() else {
        panic!("a call at a thing is answered by where it is");
    };
    there
}

fn on_at(chain: &MockChain, who: u64, order: &str) -> Option<There> {
    there(chain, who, Query::OnAt { at: the(order) })
}

fn held_on(chain: &MockChain, who: u64, call: &str) -> Option<There> {
    there(chain, who, Query::HeldOn { call: call.into() })
}

/// How a screen of any program sees the order, by the trait `calls`.
fn held(chain: &MockChain, who: u64, order: &str) -> Option<Held> {
    let who = Origin::Signed(who.to_be_bytes().to_vec());
    let asked = calls_trait::Query::At {
        places: vec![the(order)],
    };
    let asked = Sealed::of::<calls_trait::Op>(&asked);
    let calls_trait::Reply::At(held) = chain.query_as(who, PROGRAM, &asked).unwrap();
    held[0].as_ref().and_then(|held| held.read())
}

#[test]
fn a_call_starts_at_any_programs_thing_and_whoever_may_write_there_walks_in() {
    let chain = shop();
    let offered = on_at(&chain, BO, WINTER_TYRES).expect("a call can be held at an order");
    assert_eq!((&offered.on, &offered.place), (&None, &None));
    assert!(offered.lets_in);
    assert_eq!(offered.label.unwrap().title, "Winter tyres");
    assert!(held(&chain, BO, WINTER_TYRES).unwrap().joined.is_empty());
    send(&chain, ADA, start_at("c1", WINTER_TYRES, &[])).unwrap();
    send(&chain, BO, join("c1")).unwrap();
    let seen = held(&chain, CY, WINTER_TYRES).unwrap();
    assert_eq!(seen.joined, [ADA, BO]);
    assert_eq!(seen.path.join("/"), "at/@garage/orders/order/482");
    let on = on_at(&chain, CY, WINTER_TYRES).unwrap().on.unwrap();
    assert_eq!((on.call.as_str(), on.caller, on.joined), ("c1", ADA, 2));
    let second = send(&chain, CY, start_at("c2", WINTER_TYRES, &[])).unwrap_err();
    assert_eq!(second.code, code::ALREADY_EXISTS);
    let led_from = held_on(&chain, CY, "c1").unwrap();
    assert_eq!(led_from.at, the(WINTER_TYRES));
    assert_eq!(led_from.label.unwrap().path, ["order", "482"]);
    let Reply::HeldAt(room) = (chain.query(PROGRAM, &Query::HeldAt { call: "c1".into() })).unwrap()
    else {
        panic!("HeldAt answers a room");
    };
    assert_eq!(room, None, "an order is no room");
    for account in [ADA, BO] {
        send(&chain, account, leave("c1")).unwrap();
    }
    assert!(held(&chain, CY, WINTER_TYRES).unwrap().joined.is_empty());
}

#[test]
fn one_who_may_not_read_a_thing_is_told_of_no_call_there_and_not_its_name() {
    let chain = shop();
    assert_eq!(on_at(&chain, BO, GIFT), None);
    let refused = send(&chain, BO, start_at("c1", GIFT, &[])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    send(&chain, ADA, start_at("c1", GIFT, &[CY])).unwrap();
    assert_eq!(held(&chain, BO, GIFT), None);
    assert_eq!(on_at(&chain, BO, GIFT), None);
    assert!(held(&chain, ADA, GIFT).is_some());
    let refused = send(&chain, BO, join("c1")).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    send(&chain, CY, join("c1")).unwrap();
    let from_outside = held_on(&chain, BO, "c1").unwrap();
    assert_eq!((from_outside.label, from_outside.lets_in), (None, false));
    let asked_in = held_on(&chain, CY, "c1").unwrap();
    assert_eq!((asked_in.label, asked_in.lets_in), (None, true));
    assert_eq!(
        held_on(&chain, ADA, "c1").unwrap().label.unwrap().title,
        "A gift for Cy"
    );
}

#[test]
fn a_thing_that_is_over_begins_no_call_and_the_one_on_there_goes_on() {
    let chain = shop();
    send(&chain, ADA, start_at("c1", WINTER_TYRES, &[])).unwrap();
    send(&chain, BO, join("c1")).unwrap();
    POSTING.set(Posting::Closed);
    access_changed(&chain, &the(WINTER_TYRES).resource);
    assert_eq!(call(&chain, "c1").joined, [ADA, BO]);
    send(&chain, CY, join("c1")).unwrap();
    assert_eq!(
        held(&chain, DEE, WINTER_TYRES).unwrap().joined,
        [ADA, BO, CY]
    );
    for account in [ADA, BO, CY] {
        send(&chain, account, leave("c1")).unwrap();
    }
    assert_eq!(held(&chain, DEE, WINTER_TYRES), None);
    let refused = send(&chain, ADA, start_at("c2", WINTER_TYRES, &[])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn whoever_a_thing_no_longer_lets_in_is_out_of_the_call_there() {
    for posting in [Posting::Asked, Posting::Closed] {
        let chain = shop();
        send(&chain, ADA, start_at("c1", WINTER_TYRES, &[])).unwrap();
        send(&chain, BO, join("c1")).unwrap();
        POSTING.set(posting);
        READERS.set(Readers::Peers(vec![ADA]));
        access_changed(&chain, &the(WINTER_TYRES).resource);
        assert_eq!(call(&chain, "c1").joined, [ADA]);
    }
}

#[test]
fn a_call_at_nothing_at_all_is_refused_and_offered_nowhere() {
    let chain = shop();
    assert_eq!(on_at(&chain, ADA, "nowhere"), None);
    let refused = send(&chain, ADA, start_at("c1", "nowhere", &[])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let unnamed = Address::of(Resource::new("", "", ""));
    assert_eq!(there(&chain, ADA, Query::OnAt { at: unnamed }), None);
}

#[test]
fn a_call_at_a_thing_whose_program_breaks_goes_on_and_whoever_was_rung_comes_in() {
    let chain = shop();
    send(&chain, ADA, start_at("c1", WINTER_TYRES, &[BO])).unwrap();
    breaks_down();
    for (account, lets_in) in [(BO, true), (CY, false)] {
        let led_from = held_on(&chain, account, "c1").expect("what is on is huddle's to say");
        assert_eq!((led_from.label, led_from.lets_in), (None, lets_in));
        assert_eq!(led_from.on.unwrap().caller, ADA);
    }
    assert_eq!(held(&chain, CY, WINTER_TYRES), None);
    let refused = send(&chain, CY, join("c1")).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    send(&chain, BO, join("c1")).unwrap();
    assert_eq!(call(&chain, "c1").joined, [ADA, BO]);
}

#[test]
fn a_thing_no_link_can_name_holds_no_call_and_offers_none() {
    let chain = shop();
    assert_eq!(held(&chain, ADA, ABROAD), None);
    assert_eq!(on_at(&chain, ADA, ABROAD), None);
    let refused = send(&chain, ADA, start_at("c1", ABROAD, &[])).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains(ABROAD), "{}", refused.message);
}

fn on_it(line: &Line, program: &str) -> Option<String> {
    let at = Address::of(Resource::new(program, "order", WINTER_TYRES));
    let answered = Huddle::query(&line.reads(), Query::OnAt { at }).unwrap();
    let Reply::There(there) = answered else {
        panic!("a call at a thing is answered by where it is");
    };
    there?.on.map(|on| on.call)
}

#[test]
fn a_thing_has_one_call_by_whichever_name_of_its_program_it_is_linked() {
    opens();
    let mut line = Line::default();
    line.store.sibling::<Orders>(ORDERS, &MockHost::default());
    line.store.renamed("garage/jobs", ORDERS);
    let by_its_old_name = Address::of(Resource::new("garage/jobs", "order", WINTER_TYRES));
    line.ok(
        ADA,
        Op::StartAt {
            call: "c1".into(),
            at: by_its_old_name,
            invited: vec![],
        },
    );
    for name in [ORDERS, "garage/jobs"] {
        assert_eq!(on_it(&line, name).as_deref(), Some("c1"));
    }
    assert_eq!(
        line.refused(BO, start_at("c2", WINTER_TYRES, &[])),
        code::ALREADY_EXISTS
    );
}

#[test]
fn an_upgrade_finds_the_calls_on_and_those_over_where_they_were_held() {
    super::places::SEATED.set(vec![BO]);
    let mut line = Line::default();
    line.store.sibling::<Rooms>(KEEPER, &MockHost::default());
    let (team, thread) = (at(TEAM, None), at(LOBBY, Some(7)));
    for (call, place) in [("over", &team), ("on", &team), ("aside", &thread)] {
        line.ok(BO, super::places::start_in(call, place));
        if call == "over" {
            line.ok(BO, leave(call));
        }
    }
    let ctx = line.store.exec(line.env());
    for (call, place) in [("over", &team), ("on", &team), ("aside", &thread)] {
        let held = crate::state::HELD.get(&ctx, &call.to_owned()).unwrap();
        crate::state::HELD.remove(&ctx, &call.to_owned());
        let spot = crate::state::spot(&held.expect("held at a room"));
        crate::state::ON.remove(&ctx, &spot);
        upgrade::PLACES.put(&ctx, &call.to_owned(), place);
        if call != "over" {
            let here = (place.channel.clone(), place.thread);
            upgrade::HERE.put(&ctx, &here, &call.to_owned());
        }
    }
    drop(ctx);
    moves::walked(|| line.store.exec(line.env()), upgrade::MOVES);
    let held_at = |call: &str| -> Option<Place> {
        let asked = Query::HeldAt { call: call.into() };
        match Huddle::query(&line.reads(), asked).unwrap() {
            Reply::HeldAt(place) => place,
            other => panic!("HeldAt answers a room, not {other:?}"),
        }
    };
    assert_eq!(held_at("over"), Some(team.clone()));
    assert_eq!(held_at("on"), Some(team.clone()));
    assert_eq!(held_at("aside"), Some(thread));
    assert_eq!(
        line.refused(ADA, super::places::start_in("c2", &team)),
        code::ALREADY_EXISTS
    );
}
