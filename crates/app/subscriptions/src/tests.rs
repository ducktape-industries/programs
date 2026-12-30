//! subscriptions on a `MockChain`: what a stand-in forge announces handed, one frame each in the
//! same block, to every stand-in subscribed to its address, above it or to a related address.
use ::program::within::Sealed;
use ::program::{
    Error, ExecCtx, MockChain, MockHost, Origin, Program, ProgramId, QueryCtx, Reply as Wanted,
    Work, code,
};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSerialize};
use store::{Item, PageRows};

use crate::*;

const KEY: &[u8] = b"ada-key";
const FORGE: &str = "forge";
const FORGE_ONCE: &str = "forge-once";
const TASK: &str = "task";
const WAKE: &str = "wake";
const GONE: &str = "gone";
const CHANGE: &str = "forge/programs/change/7";
const CHECK: &str = "forge/programs/commit/abc/check/lint";
const ADA: AccountNumber = 11;
const BO: AccountNumber = 12;
const CY: AccountNumber = 13;

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Stand {
    Send(Op),
    Heard(Announcement),
    Refuse,
}

const HEARD: Item<Vec<Announcement>> = Item::new("heard");
const REFUSING: Item<bool> = Item::new("refusing");

struct Standin;

impl Program for Standin {
    const NAME: &'static str = "standin";
    type Op = Stand;
    type Query = ();
    type Reply = Vec<Announcement>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Standin: subscriber_trait));

    fn execute(ctx: &ExecCtx, op: Stand) -> Result<(), Error> {
        match op {
            Stand::Send(op) => {
                ctx.emit(PROGRAM, &op, Wanted::None);
                Ok(())
            }
            Stand::Heard(activity) => {
                ctx.sent_by(PROGRAM)?;
                hears(ctx, activity)
            }
            Stand::Refuse => {
                REFUSING.put(ctx, &true);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announcement>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl subscriber_trait::Subscriber for Standin {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        hears(ctx, activity)
    }
}

fn hears(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    if REFUSING.get(ctx)?.unwrap_or(false) {
        return Err(::program::invalid("not now"));
    }
    let mut heard = HEARD.get(ctx)?.unwrap_or_default();
    heard.push(activity);
    HEARD.put(ctx, &heard);
    Ok(())
}

struct Programs;

impl Program for Programs {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = ::program::roster::Read;
    type Reply = ::program::roster::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Err(::program::invalid("the programs stand-in takes no op"))
    }

    fn query(
        ctx: &QueryCtx,
        query: ::program::roster::Read,
    ) -> Result<::program::roster::Reply, Error> {
        let ::program::roster::Read::Program(asked) = query else {
            return Err(::program::invalid(
                "subscriptions asks no code what it says",
            ));
        };
        let program = match asked.as_str() {
            GONE => None,
            FORGE_ONCE => Some(FORGE.to_owned()),
            _ => Some(asked),
        };
        Ok(::program::roster::Reply::Program {
            height: ctx.env().height,
            entry: program.map(|program| abi::kernel::programs::Entry {
                program,
                code: abi::BlobId::Sha256([0; 32]),
                params: Vec::new(),
            }),
        })
    }
}

struct World {
    chain: MockChain,
}

fn world() -> World {
    let mut chain = MockChain::founded(MockHost::roles_with(crate::ROLE, PROGRAM));
    chain.seat::<Programs>("programs");
    chain.seat::<Subscriptions>(PROGRAM);
    chain.register(PROGRAM, 40);
    for (program, number) in [(FORGE, 41), (TASK, 42), (WAKE, 43), (GONE, 44)] {
        chain.seat::<Standin>(program);
        chain.register(program, number);
    }
    chain.hold(KEY, 1);
    for account in [ADA, BO, CY] {
        chain.hold(vec![account as u8], account);
    }
    identity_contract::mock::answer_identity(&chain);
    chain.at(2, 2_000);
    World { chain }
}

fn announced(address: &str, related: &[&str]) -> Announced {
    Announced {
        addresses: vec![address.into()],
        kind: "merged".into(),
        by: Some(1),
        text: "change 7 merged into main".into(),
        settles: true,
        asks: true,
        closed: true,
        related: related.iter().map(|named| (*named).to_owned()).collect(),
        event: vec![7],
    }
}

impl World {
    fn send(&self, from: &str, op: Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Signed(KEY.to_vec()), from, &Stand::Send(op))
    }

    fn subscribe(&self, from: &str, address: &str) {
        let subscribe = Op::Subscribe {
            address: address.into(),
            deliver: vec![1],
        };
        self.send(from, subscribe).unwrap();
    }

    fn asks(&self, from: &str, op: subscriptions_trait::Op) -> Result<Vec<u8>, Error> {
        let sealed = Sealed::of::<subscriptions_trait::Op>(&op);
        self.chain
            .submit(Origin::Program(from.into()), PROGRAM, &sealed)
    }

    fn fills(&mut self, role: &str, program: &str) {
        self.chain.give_role(role, program);
    }

    fn is_heard(&self, address: &str, by: Option<&str>) -> bool {
        let by = by.map(ProgramId::from);
        let address = address.to_owned();
        let asked = subscriptions_trait::Query::IsHeard { address, by };
        let sealed = Sealed::of::<subscriptions_trait::Op>(&asked);
        match self.chain.query(PROGRAM, &sealed).unwrap() {
            subscriptions_trait::Reply::IsHeard(is_heard) => is_heard,
            other => panic!("IsHeard was answered {other:?}"),
        }
    }

    fn announce(&self, address: &str, related: &[&str]) -> Result<Vec<u8>, Error> {
        self.send(FORGE, Op::Announce(announced(address, related)))
    }

    fn did(&self, by: AccountNumber, text: &str, readers: Option<&[AccountNumber]>) {
        let announced = Announced {
            by: Some(by),
            text: text.into(),
            ..announced(CHANGE, &[])
        };
        let op = match readers {
            Some(readers) => Op::AnnounceTo {
                announced,
                readers: readers.to_vec(),
            },
            None => Op::Announce(announced),
        };
        self.send(FORGE, op).unwrap();
    }

    fn newest_by_the_trait(
        &self,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> PageRows<Open<subscriptions_trait::Newest>> {
        let key = reader.map_or_else(Vec::new, |reader| vec![reader as u8]);
        let asked =
            Sealed::of::<subscriptions_trait::Op>(&subscriptions_trait::Query::Newest { page });
        let answer = self.chain.query_as(Origin::Signed(key), PROGRAM, &asked);
        let subscriptions_trait::Reply::Newest(page) = answer.unwrap() else {
            panic!("Newest answers Newest");
        };
        page
    }

    fn newest_page(
        &self,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> (Vec<(AccountNumber, String)>, Option<Vec<u8>>) {
        let key = reader.map_or_else(Vec::new, |reader| vec![reader as u8]);
        let page_asked = page.clone();
        let asked = Query::Newest { page };
        let answer = self.chain.query_as(Origin::Signed(key), PROGRAM, &asked);
        let Reply::Newest(page) = answer.unwrap() else {
            panic!("Newest answers Newest");
        };
        let by_trait = self.newest_by_the_trait(reader, page_asked);
        assert_eq!((&by_trait.items, &by_trait.next), (&page.items, &page.next));
        let rows = page.items.iter().map(|row| row.read().unwrap());
        (rows.map(|row| (row.by, row.text)).collect(), page.next)
    }

    fn newest(&self, reader: Option<AccountNumber>) -> Vec<(AccountNumber, String)> {
        self.newest_page(reader, PageRequest::default()).0
    }

    fn heard(&self, program: &str) -> Vec<Announcement> {
        self.chain.query(program, &()).unwrap()
    }

    fn refuses(&self, program: &str) {
        self.chain
            .submit(Origin::Signed(KEY.to_vec()), program, &Stand::Refuse)
            .unwrap();
    }

    fn subscribers(&self, address: &str) -> Vec<String> {
        let asked = Query::Subscribers {
            address: address.into(),
            page: PageRequest::default(),
        };
        let Reply::Subscribers(page) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Subscribers answers Subscribers");
        };
        page.items
    }

    fn went(&self, went: Went, address: &str) {
        let announced = went.at(address.into(), "a build".into());
        self.send(FORGE, Op::Announce(announced)).unwrap();
    }

    fn asked_of(&self) -> Vec<Asks> {
        let page = PageRequest::default();
        let Reply::Asks(page) = self.chain.query(PROGRAM, &Query::Asks { page }).unwrap() else {
            panic!("Asks answers Asks");
        };
        page.items.iter().map(|asks| asks.read().unwrap()).collect()
    }

    fn undelivered(&self, subscriber: &str) -> Vec<Undelivered> {
        let asked = Query::Undelivered {
            subscriber: subscriber.into(),
            page: PageRequest {
                after: None,
                limit: Some(20),
            },
        };
        let Reply::Undelivered(page) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Undelivered answers Undelivered");
        };
        page.items
    }
}

#[test]
fn an_activity_reaches_each_program_subscribed_at_or_above_its_address_once_in_its_own_block() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.subscribe(TASK, "forge/programs");
    world.subscribe(WAKE, FORGE);
    world.announce(CHANGE, &[]).unwrap();
    let heard = world.heard(TASK);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].addresses, [CHANGE]);
    assert_eq!(heard[0].kind, "merged");
    assert_eq!(heard[0].height, 2);
    assert_eq!(heard[0].event, vec![7]);
    assert_eq!(world.heard(WAKE).len(), 1);
}

#[test]
fn an_activity_reaches_the_subscribers_of_each_address_it_names_as_related() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.subscribe(WAKE, "forge/programs/change/8");
    world.announce(CHECK, &[CHANGE]).unwrap();
    let heard = world.heard(TASK);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].addresses, [CHECK]);
    assert_eq!(heard[0].related, vec![CHANGE.to_owned()]);
    assert!(world.heard(WAKE).is_empty());
}

#[test]
fn a_subscription_written_under_a_programs_former_name_hears_it_under_its_current_one() {
    let world = world();
    world.subscribe(TASK, "forge-once/programs/change/7");
    world.announce(CHANGE, &[]).unwrap();
    let heard = world.heard(TASK);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].addresses, [CHANGE]);
}

#[test]
fn a_subscription_goes_on_when_its_subscriber_or_its_addresss_program_is_renamed() {
    let mut world = world();
    world.subscribe(TASK, "forge/programs");
    world.announce(CHANGE, &[]).unwrap();
    for (from, to, account) in [(FORGE, "o/forge", 51), (TASK, "o/task", 52)] {
        world.chain.seat::<Standin>(to);
        world.chain.register(to, account);
        world.chain.host(PROGRAM).borrow_mut().work = Work::default();
        world.chain.rename(from, to).unwrap();
        assert_eq!(world.chain.host(PROGRAM).borrow().work.scanned, 0);
    }
    let now = "@o/forge/programs/change/7";
    let again = Op::Announce(announced(now, &[]));
    world.send("o/forge", again).unwrap();
    let heard = world.heard("o/task");
    assert_eq!(heard.last().unwrap().addresses, [now]);
    assert_eq!(world.subscribers("@o/forge/programs"), ["o/task"]);
}

#[test]
fn a_program_announces_only_at_its_own_addresses() {
    let world = world();
    let foreign = world.send(TASK, Op::Announce(announced(CHANGE, &[])));
    assert!(foreign.is_err());
    let foreign_related = world.announce(CHECK, &["task/1700"]);
    assert!(foreign_related.is_err());
    assert!(world.announce("forge programs", &[]).is_err());
}

#[test]
fn a_subscribers_refusal_is_kept_undelivered_and_fails_neither_the_announcer_nor_the_others() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.subscribe(WAKE, CHANGE);
    world.refuses(TASK);
    world.announce(CHANGE, &[]).unwrap();
    assert!(world.heard(TASK).is_empty());
    assert_eq!(world.heard(WAKE).len(), 1);
    let undelivered = world.undelivered(TASK);
    assert_eq!(undelivered.len(), 1);
    assert_eq!(undelivered[0].activity.addresses, [CHANGE]);
    assert!(undelivered[0].refusal.contains("not now"));
    assert!(world.undelivered(WAKE).is_empty());
}

#[test]
fn a_program_that_no_longer_runs_loses_its_subscriptions_at_the_first_activity_it_would_hear() {
    let world = world();
    let elsewhere = "forge/core";
    for address in [CHANGE, "forge/programs", elsewhere] {
        world.subscribe(GONE, address);
    }
    world.subscribe(TASK, CHANGE);
    world.refuses(GONE);
    world.announce(CHANGE, &[]).unwrap();
    assert_eq!(world.heard(TASK).len(), 1);
    assert_eq!(world.subscribers(CHANGE), [TASK]);
    assert!(world.subscribers("forge/programs").is_empty());
    assert_eq!(world.subscribers(elsewhere), [GONE], "nothing came there");
    assert!(world.undelivered(GONE).is_empty(), "nobody will read them");
}

#[test]
fn an_account_that_subscribes_is_told_where_an_agent_is_woken_from() {
    let world = world();
    let subscribe = Op::Subscribe {
        address: CHANGE.into(),
        deliver: vec![1],
    };
    let refused = world
        .chain
        .submit(Origin::Signed(KEY.to_vec()), PROGRAM, &subscribe)
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(
        refused
            .message
            .ends_with("is in the guide of the program that runs it"),
        "{refused:?}"
    );
    assert!(world.subscribers(CHANGE).is_empty());
}

#[test]
fn a_program_that_subscribed_by_the_trait_hears_by_the_trait_beside_one_that_named_an_op_of_its_own()
 {
    use subscriptions_trait::{Hears, Op as Asked, Place};

    let world = world();
    let address = "forge/programs".to_owned();
    assert!(!world.is_heard(&address, None));
    let hears = Hears::All;
    let at = Place::from(address.clone());
    let subscribe = Asked::Subscribe {
        at: at.clone(),
        hears,
    };
    world.asks(TASK, subscribe).unwrap();
    world.subscribe(WAKE, &address);
    assert!(world.is_heard(&address, None));
    assert!(world.is_heard(&address, Some(TASK)));
    assert!(!world.is_heard(&address, Some(FORGE)));
    assert!(!world.is_heard(CHANGE, None));
    let announce = |n: u8| Asked::Announce {
        announced: Announced {
            event: vec![n],
            ..announced(CHANGE, &[])
        },
        readers: None,
    };
    world.asks(FORGE, announce(1)).unwrap();
    let events = |program: &str| -> Vec<Vec<u8>> {
        let heard = world.heard(program).into_iter();
        heard.map(|activity| activity.event).collect()
    };
    assert_eq!(events(TASK), [[1]]);
    assert_eq!(events(WAKE), [[1]]);
    world.asks(TASK, Asked::Unsubscribe { at }).unwrap();
    world.asks(FORGE, announce(2)).unwrap();
    assert_eq!(events(TASK), [[1]]);
    assert_eq!(events(WAKE), [vec![1], vec![2]]);
    let refused = world.asks(TASK, announce(3)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_program_subscribed_at_a_role_hears_whichever_program_fills_it() {
    use subscriptions_trait::{Hears, Op as Asked, Place};

    const ROLE: &str = "lib/keeper";
    let mut world = world();
    let at = Place::Role {
        role: ROLE.into(),
        tail: vec!["programs".into()],
    };
    let below = |program: &str| format!("{program}/programs/change/7");
    let says = |world: &World, program: &str, related: bool, n: u8| {
        let (heard, elsewhere) = (below(program), format!("{program}/elsewhere"));
        let announced = match related {
            true => announced(&elsewhere, &[&heard]),
            false => announced(&heard, &[]),
        };
        let event = vec![n];
        let announced = Announced { event, ..announced };
        let readers = None;
        world
            .asks(program, Asked::Announce { announced, readers })
            .unwrap();
    };
    let hears = |world: &World| -> Vec<Vec<u8>> {
        let heard = world.heard(TASK).into_iter();
        heard.map(|activity| activity.event).collect()
    };

    world.subscribe(TASK, "forge/programs");
    let subscribe = Asked::Subscribe {
        at: at.clone(),
        hears: Hears::All,
    };
    world.asks(TASK, subscribe.clone()).unwrap();
    says(&world, WAKE, false, 0);
    assert!(hears(&world).is_empty(), "nobody fills the role yet");

    world.fills(ROLE, FORGE);
    world.asks(TASK, subscribe).unwrap();
    says(&world, FORGE, false, 1);
    says(&world, FORGE, true, 2);
    assert_eq!(hears(&world), [[1], [2]], "each once");
    assert!(world.is_heard("forge/programs", Some(TASK)));
    assert_eq!(world.subscribers("forge/programs"), [TASK]);

    world.fills(ROLE, WAKE);
    assert!(!world.is_heard("forge/programs", None));
    says(&world, FORGE, false, 3);
    says(&world, WAKE, false, 4);
    assert_eq!(hears(&world), [[1], [2], [4]], "the role passed on");

    world.asks(TASK, Asked::Unsubscribe { at }).unwrap();
    says(&world, WAKE, false, 5);
    assert_eq!(hears(&world), [[1], [2], [4]]);
}

#[test]
fn a_program_subscribed_at_a_role_for_what_anyone_may_read_is_not_handed_the_rest() {
    use subscriptions_trait::{Hears, Op as Asked, Place};

    let mut world = world();
    world.fills("keeper", FORGE);
    let role = "keeper".to_owned();
    let tail = Vec::new();
    let at = Place::Role { role, tail };
    let hears = Hears::WhatAnyoneMayRead;
    world.asks(TASK, Asked::Subscribe { at, hears }).unwrap();
    world.did(ADA, "told to some", Some(&[BO]));
    world.did(ADA, "told to all", None);
    let heard = world.heard(TASK).into_iter().map(|activity| activity.text);
    assert_eq!(heard.collect::<Vec<_>>(), ["told to all"]);
}

#[test]
fn an_unsubscribed_program_is_handed_nothing_more() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world
        .send(
            TASK,
            Op::Unsubscribe {
                address: CHANGE.into(),
            },
        )
        .unwrap();
    world.announce(CHANGE, &[]).unwrap();
    assert!(world.heard(TASK).is_empty());
}

#[test]
fn an_activity_at_several_addresses_is_handed_once_to_a_program_subscribed_to_more_than_one() {
    let world = world();
    let other = "forge/programs/change/8";
    world.subscribe(TASK, CHANGE);
    world.subscribe(TASK, other);
    world.subscribe(WAKE, other);
    let both = Announced {
        addresses: vec![CHANGE.into(), other.into()],
        ..announced(CHANGE, &[])
    };
    world.send(FORGE, Op::Announce(both)).unwrap();
    assert_eq!(world.heard(TASK).len(), 1);
    assert_eq!(world.heard(WAKE)[0].addresses, [CHANGE, other]);
    let foreign = Announced {
        addresses: vec![CHANGE.into(), "task/1700".into()],
        ..announced(CHANGE, &[])
    };
    assert!(world.send(FORGE, Op::Announce(foreign)).is_err());
    let nowhere = Announced {
        addresses: Vec::new(),
        ..announced(CHANGE, &[])
    };
    assert!(world.send(FORGE, Op::Announce(nowhere)).is_err());
}

#[test]
fn a_program_that_asked_for_what_anyone_may_read_is_not_handed_what_only_some_may() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    let to_public = || Op::SubscribeToPublic {
        address: CHANGE.into(),
        deliver: vec![1],
    };
    world.send(WAKE, to_public()).unwrap();
    let to_some = || Op::AnnounceTo {
        announced: announced(CHANGE, &[]),
        readers: vec![ADA],
    };
    world.send(FORGE, to_some()).unwrap();
    assert_eq!((world.heard(TASK).len(), world.heard(WAKE).len()), (1, 0));
    world.announce(CHANGE, &[]).unwrap();
    assert_eq!((world.heard(TASK).len(), world.heard(WAKE).len()), (2, 1));
    world.subscribe(WAKE, "forge/programs");
    world.send(FORGE, to_some()).unwrap();
    assert_eq!(world.heard(WAKE).len(), 2);
    let not_above = Op::Unsubscribe {
        address: "forge/programs".into(),
    };
    world.send(WAKE, not_above).unwrap();
    world.subscribe(WAKE, CHANGE);
    world.send(FORGE, to_some()).unwrap();
    assert_eq!(world.heard(WAKE).len(), 3);
}

#[test]
fn the_newest_activity_of_each_account_stands_in_place_of_its_last_heard_or_not() {
    let world = world();
    let caused = |by: Option<u64>, text: &str| {
        let announced = Announced {
            by,
            text: text.into(),
            ..announced(CHANGE, &[])
        };
        world.send(FORGE, Op::Announce(announced)).unwrap();
    };
    let newest = |limit: u64| {
        let asked = Query::Newest {
            page: PageRequest::first(limit),
        };
        let Reply::Newest(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Newest answers Newest");
        };
        let said: Vec<(u64, String)> = page
            .items
            .into_iter()
            .map(|row| {
                let row = row.read().unwrap();
                (row.by, row.text)
            })
            .collect();
        (said, page.next.is_some())
    };
    caused(Some(1), "opened");
    caused(Some(2), "reviewed");
    caused(None, "checked");
    world.subscribe(TASK, CHANGE);
    caused(Some(1), "merged");
    let said = |by: u64, text: &str| (by, text.to_owned());
    assert_eq!(
        newest(9),
        (vec![said(1, "merged"), said(2, "reviewed")], false)
    );
    assert_eq!(newest(1), (vec![said(1, "merged")], true));
    assert_eq!(world.heard(TASK).len(), 1);
}

fn said<const N: usize>(rows: [(AccountNumber, &str); N]) -> Vec<(AccountNumber, String)> {
    rows.map(|(by, text)| (by, text.to_owned())).to_vec()
}

#[test]
fn what_only_some_may_read_is_the_newest_to_them_alone_and_the_last_open_one_stands_for_the_rest() {
    let world = world();
    world.did(ADA, "reviewed", None);
    world.did(BO, "opened", None);
    world.did(ADA, "wrote to bo", Some(&[ADA, BO]));
    world.did(CY, "wrote to bo", Some(&[CY, BO]));
    let to_bo = [(CY, "wrote to bo"), (ADA, "wrote to bo"), (BO, "opened")];
    assert_eq!(world.newest(Some(BO)), said(to_bo));
    let to_ada = [(ADA, "wrote to bo"), (BO, "opened")];
    assert_eq!(world.newest(Some(ADA)), said(to_ada));
    let to_cy = [(CY, "wrote to bo"), (BO, "opened"), (ADA, "reviewed")];
    assert_eq!(world.newest(Some(CY)), said(to_cy));
    let to_a_stranger = [(BO, "opened"), (ADA, "reviewed")];
    assert_eq!(world.newest(None), said(to_a_stranger));

    world.did(ADA, "merged", None);
    let after_an_open_one = [(ADA, "merged"), (CY, "wrote to bo"), (BO, "opened")];
    assert_eq!(world.newest(Some(BO)), said(after_an_open_one));
    assert_eq!(world.newest(None), said([(ADA, "merged"), (BO, "opened")]));
}

#[test]
fn pages_of_the_newest_hold_what_one_page_does_and_show_no_gap_where_something_is_unsaid() {
    let world = world();
    for by in 21..=26 {
        world.did(by, "opened", None);
    }
    for by in [21, 24, 26] {
        world.did(by, "wrote to bo", Some(&[by, BO]));
    }
    for reader in [None, Some(BO)] {
        let mut walked = Vec::new();
        let mut page = PageRequest::first(2);
        loop {
            let (rows, next) = world.newest_page(reader, page);
            assert_eq!(rows.len(), 2, "{reader:?} is told of no row left out");
            walked.extend(rows);
            match next {
                Some(next) => page = PageRequest::resume(Some(next), 2),
                None => break,
            }
        }
        assert_eq!(walked, world.newest(reader));
        assert_eq!(walked.len(), 6);
    }
}

#[test]
fn an_activity_with_no_readers_is_handed_on_and_is_no_ones_newest() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.did(ADA, "opened", None);
    world.did(ADA, "put a file for a message", Some(&[]));
    for reader in [None, Some(ADA)] {
        assert_eq!(world.newest(reader), said([(ADA, "opened")]));
    }
    assert_eq!(world.heard(TASK).len(), 2);
}

#[test]
fn a_refusal_of_what_only_some_may_read_says_nothing_of_what_it_was() {
    let world = world();
    world.subscribe(TASK, CHANGE);
    world.refuses(TASK);
    world.did(ADA, "wrote to bo", Some(&[ADA, BO]));
    world.did(ADA, "merged", None);
    let undelivered = world.undelivered(TASK);
    let kept: Vec<_> = (undelivered.iter())
        .map(|refused| {
            let activity = &refused.activity;
            let is_said = !activity.event.is_empty();
            let at = activity.addresses.len();
            (activity.by, activity.text.as_str(), at, is_said)
        })
        .collect();
    assert_eq!(kept, [(None, "", 0, false), (Some(ADA), "merged", 1, true)]);
    assert!(undelivered[0].refusal.contains("not now"));
}

#[test]
fn the_newest_activity_carries_its_blocks_time_and_one_kept_before_that_reads_without() {
    #[derive(BorshSerialize)]
    struct KeptBefore {
        by: AccountNumber,
        n: u64,
        height: u64,
        address: String,
        kind: String,
        text: String,
        event: Vec<u8>,
    }
    let world = world();
    world.announce(CHANGE, &[]).unwrap();
    world.chain.at(3, 3_500);
    world.announce(CHANGE, &[]).unwrap();
    let page = PageRequest::default();
    let asked = world.chain.query(PROGRAM, &Query::Newest { page });
    let Reply::Newest(page) = asked.unwrap() else {
        panic!("Newest answers Newest");
    };
    let newest = page.items[0].read().unwrap();
    assert_eq!((newest.height, newest.time.0), (3, Some(3_500)));

    let before = KeptBefore {
        by: newest.by,
        n: newest.n,
        height: newest.height,
        address: newest.address.clone(),
        kind: newest.kind.clone(),
        text: newest.text.clone(),
        event: newest.event.clone(),
    };
    let read: Newest = abi::decode(&abi::encode(&before)).unwrap();
    assert_eq!(read.time.0, None);
    assert_eq!((read.n, read.event), (newest.n, newest.event));
}

#[test]
fn the_ops_and_queries_are_the_roles_own() {
    let announce = announced(CHANGE, &[]);
    let pairs = [
        (
            abi::encode(&Op::Subscribe {
                address: CHANGE.into(),
                deliver: vec![1],
            }),
            abi::encode(&subscriptions_contract::Op::Subscribe {
                address: CHANGE.into(),
                deliver: vec![1],
            }),
        ),
        (
            abi::encode(&Op::Unsubscribe {
                address: CHANGE.into(),
            }),
            abi::encode(&subscriptions_contract::Op::Unsubscribe {
                address: CHANGE.into(),
            }),
        ),
        (
            abi::encode(&Op::Announce(announce.clone())),
            abi::encode(&subscriptions_contract::Op::Announce(announce)),
        ),
        (
            abi::encode(&Query::Undelivered {
                subscriber: TASK.into(),
                page: PageRequest::default(),
            }),
            abi::encode(&subscriptions_contract::Query::Undelivered {
                subscriber: TASK.into(),
                page: PageRequest::default(),
            }),
        ),
    ];
    for (ours, the_roles) in pairs {
        assert_eq!(ours, the_roles);
    }
}

#[test]
fn what_was_asked_of_a_program_adds_up_by_how_it_went() {
    let mut world = world();
    let went = |went: Went, n: u8| world.went(went, &format!("forge/build/{n}"));
    went(Went::Ended, 9);
    assert_eq!(world.asked_of(), [], "nothing was asked of it yet");
    went(Went::Asked, 1);
    went(Went::Asked, 2);
    went(Went::Asked, 3);
    went(Went::Started, 1);
    went(Went::Ended, 1);
    went(Went::Errored, 2);
    went(Went::Withdrawn, 3);
    went(Went::Ended, 1);
    went(Went::Ended, 9);
    world.announce(CHANGE, &[]).unwrap();
    let went = Tally {
        asked: 3,
        started: 1,
        ended: 1,
        errored: 1,
        withdrawn: 1,
    };
    let of = |program: &str| Asks {
        program: program.into(),
        went,
    };
    assert_eq!(world.asked_of(), [of(FORGE)]);
    world.chain.seat::<Standin>("o/forge");
    world.chain.register("o/forge", 51);
    world.chain.rename(FORGE, "o/forge").unwrap();
    assert_eq!(world.asked_of(), [of("o/forge")]);
}
