//! A route through a linked network's relay: asked over a link now or once there is one, set by the
//! peer's own answer alone, and said why where nothing came of it.
use std::cell::RefCell;
use std::future::Future;

use crosspond_trait::{Delivery, Known, LINKED_KIND, Packet as Sent, Which};
use subscriber_trait::Announcement;

use super::*;

const PEER: NetworkId = [4; 32];
const SEAT: &str = "renamed";
const OWN: AccountNumber = 77;
const LATER: LinkId = LINK + 1;

thread_local! {
    static SENT: RefCell<Vec<Sent>> = RefCell::default();
    static OPEN: RefCell<Vec<LinkId>> = RefCell::default();
    static TAKES_NOTHING: Cell<bool> = const { Cell::new(false) };
    static BASE: RefCell<Option<String>> = RefCell::default();
    static PLACED: RefCell<Vec<Key>> = RefCell::default();
}

struct Computers;

impl Program for Computers {
    const NAME: &'static str = "halo";
    type Op = ();
    type Query = halo_role::Query;
    type Reply = halo_role::Reply;

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        let halo_role::Query::Slots {
            program,
            node: Some(node),
            ..
        } = query
        else {
            panic!("{query:?}")
        };
        assert_eq!(program, SEAT);
        let is_placed = PLACED.with_borrow(|on| on.iter().any(|key| node == key.to_vec()));
        let placement = halo_role::Placement {
            id: 1,
            node,
            program,
            code: abi::BlobId::Sha256([0; 32]),
            grants: Vec::new(),
            folder: None,
            by: OWNER,
            since: 1,
        };
        let terms = halo_role::Terms::default();
        let slot = Open::of(&halo_role::Working { placement, terms });
        Ok(halo_role::Reply::Slots {
            slots: is_placed.then_some(slot).into_iter().collect(),
            next: None,
        })
    }
}

struct Links;

impl Program for Links {
    const NAME: &'static str = "bridge";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Links: crosspond_trait));
    type Op = Delivery;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, delivery: Delivery) -> Result<(), Error> {
        let told = SENT.with_borrow(|sent| sent[delivery.seq as usize - 1].told.clone());
        let op = [told.unwrap(), abi::encode(&delivery)].concat();
        ctx.emit_raw(SEAT, op, program::Reply::Wanted);
        Ok(())
    }

    fn reply(_: &ExecCtx, _: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        assert!(matches!(outcome, Outcome::Applied { .. }), "{outcome:?}");
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl StandIn for Links {
    fn takes(_: &ExecCtx, op: crosspond_trait::Op) -> Result<u64, Error> {
        let crosspond_trait::Op::Send(packet) = op else {
            panic!("{op:?}")
        };
        if TAKES_NOTHING.get() {
            return Err(program::wrong_state("that link takes no packet now"));
        }
        SENT.with_borrow_mut(|sent| {
            sent.push(packet);
            Ok(sent.len() as u64)
        })
    }

    fn linked(_: &QueryCtx, link: LinkId, _: Option<String>) -> Result<Option<Linked>, Error> {
        let is_open = OPEN.with_borrow(|open| open.contains(&link));
        Ok(is_open.then(|| mock::linked(mock::confirmed(PEER, "peer", 3), None)))
    }

    fn found(_: &QueryCtx, which: Which) -> Vec<LinkId> {
        match which {
            Which::To(PEER) => OPEN.with_borrow(Clone::clone),
            _ => Vec::new(),
        }
    }
}

struct Bell;

impl Program for Bell {
    const NAME: &'static str = "bell";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Bell: subscriptions_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl subscriptions_trait::Subscriptions for Bell {
    fn announce(
        _: &ExecCtx,
        _: subscriptions_trait::Announced,
        _: Option<Vec<u64>>,
    ) -> Result<(), Error> {
        Ok(())
    }

    fn subscribe(
        _: &ExecCtx,
        at: subscriptions_trait::Place,
        _: subscriptions_trait::Hears,
    ) -> Result<(), Error> {
        let links = vec![crosspond_trait::LINK.to_owned()];
        assert_eq!(
            at,
            subscriptions_trait::Place::at_role::<crosspond_trait::Op>(links)
        );
        Ok(())
    }

    fn unsubscribe(_: &ExecCtx, _: subscriptions_trait::Place) -> Result<(), Error> {
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<program::ProgramId>) -> Result<bool, Error> {
        Ok(false)
    }

    subscriptions_trait::nobody_did_anything!();
}

struct Web;

impl Program for Web {
    const NAME: &'static str = "web";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Web: egress_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl egress_trait::Egress for Web {
    fn request(
        _: &Ctx,
        _: egress_trait::Request,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(Ok(()))
    }

    fn base(_: &QueryCtx, service: &str) -> Result<Option<String>, Error> {
        assert_eq!(service, "push-relay");
        Ok(BASE.with_borrow(Clone::clone))
    }
}

fn founded(open: &[LinkId]) -> MockChain {
    SENT.take();
    TAKES_NOTHING.set(false);
    PLACED.take();
    OPEN.set(open.to_vec());
    let roles = MockHost::roles_and(env().roles, subscriptions_trait::NAME, Bell::NAME);
    let mut chain = MockChain::founded(roles);
    chain.seat_awaiting::<Push>(SEAT);
    chain.seat::<Roster>(Roster::NAME);
    chain.seat::<Links>(Links::NAME);
    chain.seat::<Bell>(Bell::NAME);
    chain.seat::<Computers>(Computers::NAME);
    chain.register(SEAT, OWN);
    chain.hold([2; 32], OWNER);
    chain.hold([3; 32], GUEST);
    identity_role::mock::answer_identity(&chain);
    chain
}

fn by_the_holder(chain: &MockChain, op: Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(vec![2; 32]), SEAT, &op)
}

fn through(chain: &MockChain, key: Key) {
    let network = PEER;
    by_the_holder(chain, Op::RouteThrough { network, key }).unwrap();
}

fn asked(chain: &MockChain) -> Option<RouteAsked> {
    match chain.query(SEAT, &Query::RouteAsked).unwrap() {
        Reply::RouteAsked(asked) => asked.map(|asked: Open<RouteAsked>| asked.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn stands(chain: &MockChain) -> Option<Asking> {
    asked(chain).map(|asked| asked.stands)
}

fn routed(chain: &MockChain) -> Option<Routed> {
    match chain.query(SEAT, &Query::Routed).unwrap() {
        Reply::Routed(route) => route.map(|route: Open<Routed>| route.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn waking(chain: &MockChain) -> Option<Waking> {
    match chain.query(SEAT, &Query::Waking).unwrap() {
        Reply::Waking(way) => way.map(|way: Open<Waking>| way.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

/// What each packet said the key is, and over which link.
fn told() -> Vec<(LinkId, Option<Key>)> {
    let said = |sent: &Sent| {
        assert_eq!(sent.role, ROLE);
        assert_eq!(sent.account, OWN);
        let Op::Delegated { key } = abi::decode(&sent.op).unwrap() else {
            panic!("{sent:?}")
        };
        (sent.to, key)
    };
    SENT.with_borrow(|sent| sent.iter().map(said).collect())
}

fn answers(chain: &MockChain, to: LinkId, seq: u64, said: &RelaySaid) {
    let result = Ok(abi::encode(said));
    let delivery = Delivery { to, seq, result };
    chain.submit(Origin::Root, Links::NAME, &delivery).unwrap();
}

fn is_linked(chain: &MockChain, link: LinkId, network: NetworkId) {
    OPEN.with_borrow_mut(|open| open.push(link));
    let heard = Announcement {
        n: 1,
        addresses: vec![crosspond_trait::announced_at(&Links::NAME.to_owned(), link).unwrap()],
        kind: LINKED_KIND.into(),
        by: None,
        height: 7,
        text: "linked".into(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&Known { link, network }),
    };
    let role = Origin::Program(Bell::NAME.into());
    chain.submit(role, SEAT, &Op::Announced(heard)).unwrap();
}

fn over(link: LinkId, key: Key) -> Routed {
    Routed {
        link: Some(link),
        key,
        relay: relay(),
    }
}

#[test]
fn a_route_through_a_linked_network_is_the_relay_its_push_answers() {
    let chain = founded(&[LINK]);
    let op = Op::RouteThrough {
        network: PEER,
        key: KEY,
    };
    let guest = Origin::Signed(vec![3; 32]);
    assert!(chain.submit(guest, SEAT, &op).is_err());
    assert_eq!(asked(&chain), None);
    through(&chain, KEY);
    assert_eq!(told(), [(LINK, Some(KEY))]);
    let waits = Asking::ForItsAnswer { link: LINK, seq: 1 };
    assert_eq!(stands(&chain), Some(waits));
    assert_eq!(routed(&chain), None);
    answers(&chain, LINK, 1, &Ok(Open::from(relay())));
    assert_eq!(asked(&chain), None);
    assert_eq!(routed(&chain), Some(over(LINK, KEY)));
    assert_eq!(told().len(), 1);
}

#[test]
fn asked_before_a_link_is_open_it_is_asked_over_the_first_to_that_network() {
    let chain = founded(&[]);
    through(&chain, KEY);
    assert!(by_the_holder(&chain, Op::AskOver { link: LINK }).is_err());
    assert_eq!(stands(&chain), Some(Asking::ForALink));
    is_linked(&chain, LINK, [9; 32]);
    assert_eq!(told(), []);
    is_linked(&chain, LATER, PEER);
    assert_eq!(told(), [(LATER, Some(KEY))]);
    is_linked(&chain, LATER + 1, PEER);
    assert_eq!(told().len(), 1);
    answers(&chain, LATER, 1, &Ok(Open::from(relay())));
    assert_eq!(routed(&chain), Some(over(LATER, KEY)));
}

#[test]
fn an_asking_that_came_to_nothing_says_why_and_leaves_the_route_that_stood() {
    let chain = founded(&[LINK]);
    let here = Routed {
        link: None,
        ..over(LINK, KEY)
    };
    let route = Some(here.clone());
    by_the_holder(&chain, Op::SetRoute { route }).unwrap();
    let ended = |why: &str| Some(Asking::Ended { why: why.into() });
    through(&chain, KEY);
    answers(&chain, LINK, 1, &Err("it keeps no sender".into()));
    assert_eq!(stands(&chain), ended("it keeps no sender"));
    let taken_back = [(LINK, Some(KEY)), (LINK, None)];
    assert_eq!(told(), taken_back, "it kept the key as it was told");
    through(&chain, KEY);
    let refusal = abi::Refusal::new("unauthorized", "link 3 takes no push");
    let delivery = Delivery {
        to: LINK,
        seq: 3,
        result: Err(refusal),
    };
    chain.submit(Origin::Root, Links::NAME, &delivery).unwrap();
    assert_eq!(stands(&chain), ended("link 3 takes no push"));
    assert_eq!(told().len(), 3, "it was told nothing it could keep");
    TAKES_NOTHING.set(true);
    through(&chain, KEY);
    assert_eq!(stands(&chain), ended("that link takes no packet now"));
    assert_eq!(routed(&chain), Some(here));
}

#[test]
fn a_new_key_that_came_to_nothing_leaves_the_link_to_the_one_the_route_has() {
    let chain = founded(&[LINK]);
    let newer: Key = [43; 32];
    through(&chain, KEY);
    answers(&chain, LINK, 1, &Ok(Open::from(relay())));
    through(&chain, newer);
    answers(&chain, LINK, 2, &Err("it keeps no sender".into()));
    let said = [(LINK, Some(KEY)), (LINK, Some(newer)), (LINK, Some(KEY))];
    assert_eq!(told(), said);
    assert_eq!(routed(&chain), Some(over(LINK, KEY)));
}

fn wakes(through: Option<NetworkId>) -> Option<Waking> {
    Some(Waking {
        key: KEY,
        through,
        limit_reached: Later(None),
    })
}

#[test]
fn notices_wake_a_phone_while_the_route_is_open_and_its_sender_runs() {
    let chain = founded(&[LINK]);
    PLACED.set(vec![KEY]);
    assert_eq!(waking(&chain), None);
    through(&chain, KEY);
    assert_eq!(waking(&chain), None, "it has no route yet");
    answers(&chain, LINK, 1, &Ok(Open::from(relay())));
    let through = Some(PEER);
    assert_eq!(waking(&chain), wakes(through));
    PLACED.set(Vec::new());
    assert_eq!(waking(&chain), None, "nothing sends there any more");
    PLACED.set(vec![KEY]);
    OPEN.set(Vec::new());
    assert_eq!(waking(&chain), None, "its link is closed");
    let here = Routed {
        link: None,
        ..over(LINK, KEY)
    };
    let route = Some(here);
    by_the_holder(&chain, Op::SetRoute { route }).unwrap();
    let through = None;
    assert_eq!(waking(&chain), wakes(through));
}

#[test]
fn an_answer_counts_only_for_the_asking_that_stands() {
    let chain = founded(&[LINK]);
    let newer: Key = [43; 32];
    through(&chain, KEY);
    through(&chain, newer);
    answers(&chain, LINK, 1, &Ok(Open::from(relay())));
    assert_eq!(routed(&chain), None);
    let here = Routed {
        link: None,
        ..over(LINK, KEY)
    };
    let route = Some(here.clone());
    by_the_holder(&chain, Op::SetRoute { route }).unwrap();
    assert_eq!(asked(&chain), None);
    let said = [(LINK, Some(KEY)), (LINK, Some(newer)), (LINK, None)];
    assert_eq!(told(), said);
    answers(&chain, LINK, 2, &Ok(Open::from(relay())));
    assert_eq!(routed(&chain), Some(here));
}

#[test]
fn a_network_says_its_own_senders_relay_by_the_url_others_reach_it_at() {
    let host = setup();
    host.sibling::<Web>(Web::NAME, &MockHost::default());
    let roles = MockHost::roles_and(env().roles, egress_trait::NAME, Web::NAME);
    let ctx = host.exec(Env { roles, ..env() });
    assert!(crate::through::relay_to_say(&ctx).is_err());
    ROUTED.put(&ctx, &over(LINK, KEY));
    assert!(crate::through::relay_to_say(&ctx).is_err());
    let named = Routed {
        link: None,
        relay: RelayAt {
            at: "push-relay".into(),
            ..relay()
        },
        ..over(LINK, KEY)
    };
    ROUTED.put(&ctx, &named);
    BASE.set(None);
    assert!(crate::through::relay_to_say(&ctx).is_err());
    BASE.set(Some("https://push.example.org".into()));
    let said = crate::through::relay_to_say(&ctx).unwrap();
    assert_eq!(said.read(), Some(relay()));
}
