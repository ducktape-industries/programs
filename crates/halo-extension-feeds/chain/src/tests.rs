//! The feeds program on a MockChain, a computer's looks written by hand: an address is followed once
//! someone confirmed what came of it, what moved is told once and what was there before is not, a
//! source that stops says so, and each look is the computer's it was handed to.
use ::program::{
    AccountNumber, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item as Cell;
use store::ends::{LinkEnds, WaitEnd};
use store::labels::LinkPreviews;
use subscriptions_contract::{Announcement, Op as Subscriptions};

use crate::state::{HOLDS, LEAVING, THINGS};
use crate::*;

const NODE: [u8; 32] = [7; 32];
const SPARE: [u8; 32] = [8; 32];
const OWNER: &[u8] = b"owner-key";
const OTHER: &[u8] = b"other-key";
const ROOM: &str = "room";
const NEW_YEAR: u64 = 1_798_761_600_000;
const OPEN_DAY: u64 = 1_799_298_000_000;
const ISSUES: &str = "https://github.com/outline/outline/issues";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Hears {
    Send(Subscriptions),
    Heard(Announcement),
}

const HEARD: Cell<Vec<Announcement>> = Cell::new("heard");

/// Whoever hears of a feed or of one of its things.
struct Room;

impl Program for Room {
    const NAME: &'static str = ROOM;
    type Op = Hears;
    type Query = ();
    type Reply = Vec<Announcement>;

    fn execute(ctx: &ExecCtx, op: Hears) -> Result<(), Error> {
        match op {
            Hears::Send(op) => {
                ctx.emit(subscriptions::PROGRAM, &op, ::program::Reply::None);
                Ok(())
            }
            Hears::Heard(activity) => {
                let mut heard = HEARD.get(ctx)?.unwrap_or_default();
                heard.push(activity);
                HEARD.put(ctx, &heard);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announcement>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

struct HoldsEveryBlobAsCode;

impl Program for HoldsEveryBlobAsCode {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn query(_: &QueryCtx, _: blob::contract::Query) -> Result<blob::contract::Reply, Error> {
        let holding = blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: programs::CODE_KIND.into(),
            since: 1,
        };
        Ok(blob::contract::Reply::Held(Some(holding)))
    }
}

struct World {
    chain: MockChain,
    owner: AccountNumber,
    other: AccountNumber,
}

fn the_vote() -> Origin {
    Origin::Program("valset".into())
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn module() -> Vec<u8> {
    use ::program::section::{CUSTOM, MODULE};
    let name = b"ducktape.build";
    let mut body = vec![name.len() as u8];
    body.extend(name);
    let mut code = MODULE.to_vec();
    code.extend([1, 1, 0, CUSTOM, body.len() as u8]);
    code.extend(body);
    code
}

fn has_an_account(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain.submit(signed(key), identity::PROGRAM, &create);
    abi::decode(&made.unwrap()).unwrap()
}

fn world(placed_on: &[[u8; 32]]) -> World {
    let roles = MockHost::roles_with(subscriptions_contract::ROLE, subscriptions::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<programs::Programs>(programs::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<Room>(ROOM);
    chain.seat_awaiting::<Feeds>(PROGRAM);
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
    let owner = has_an_account(&chain, OWNER, "Owner");
    let other = has_an_account(&chain, OTHER, "Other");
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: "valset".into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    chain.kernel(identity::PROGRAM, register).unwrap();
    let runs = [PROGRAM, "valset", ROOM, subscriptions::PROGRAM];
    let genesis = programs::Genesis {
        programs: (runs.into_iter())
            .map(|program| programs::Entry {
                program: program.into(),
                code: chain.put_blob(programs::CODE_KIND, module()).unwrap(),
                params: Vec::new(),
            })
            .collect(),
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
    let granted = halo::Op::Grants {
        program: PROGRAM.into(),
        grants: Some(halo::Grants {
            grants: Vec::new(),
            targets: Vec::new(),
        }),
    };
    chain.submit(the_vote(), halo::PROGRAM, &granted).unwrap();
    for node in [NODE, SPARE] {
        let register = halo::Op::Register { owner };
        let by_itself = chain.submit(signed(&node), halo::PROGRAM, &register);
        by_itself.unwrap();
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        let attach = halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        };
        for op in [claim, attach] {
            chain.submit(signed(OWNER), halo::PROGRAM, &op).unwrap();
        }
    }
    for node in placed_on {
        let place = halo::Op::PlaceOn {
            node: node.to_vec(),
            program: PROGRAM.into(),
            folder: None,
        };
        chain.submit(the_vote(), halo::PROGRAM, &place).unwrap();
    }
    chain.at(10, NEW_YEAR);
    World {
        chain,
        owner,
        other,
    }
}

fn thing(id: &str, title: &str) -> Thing {
    Thing {
        id: id.into(),
        title: title.into(),
        ..Thing::default()
    }
}

fn on(at: u64, thing: Thing) -> Thing {
    Thing {
        at: Some(When::at(at)),
        ..thing
    }
}

fn closed(thing: Thing) -> Thing {
    Thing {
        state: "closed".into(),
        over: true,
        ..thing
    }
}

fn github() -> Recipe {
    let mut every = known::services().into_iter();
    every.find(|recipe| recipe.takes(ISSUES).is_some()).unwrap()
}

fn sample(things: Vec<Thing>) -> Got {
    let came = things.len() as u32;
    let sampled = things.into_iter().map(|thing| Sampled {
        thing,
        fields: Vec::new(),
    });
    let sample = Sample {
        host: "api.github.com".into(),
        things: sampled.collect(),
        came,
    };
    Got::Sample {
        recipe: Box::new(github()),
        sample,
    }
}

fn whole(things: Vec<Thing>) -> Got {
    Got::Things {
        things,
        end: Some(Reached::default()),
    }
}

fn no_answer() -> Got {
    Got::Failed(Why::NoAnswer {
        host: "github.com".into(),
        said: "it says 503".into(),
    })
}

fn no_state() -> Got {
    Got::Failed(Why::PartGone {
        host: "github.com".into(),
        part: Part::State,
    })
}

fn broke_off() -> Got {
    Got::Failed(Why::BrokeOff {
        node: NODE.to_vec(),
        said: "the run trapped".into(),
    })
}

impl World {
    fn submit(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(signed(key), PROGRAM, op)
    }

    fn refused(&self, key: &[u8], op: &Op) -> String {
        self.submit(key, op).unwrap_err().code
    }

    /// Lets time pass, and what was booked for it run.
    fn passes(&self, ms: u64) {
        let env = self.chain.env(PROGRAM);
        for height in 1..=4 {
            self.chain.at(env.height + height, env.time + ms);
        }
    }

    fn feed(&self, feed: FeedId) -> Option<Card> {
        match self.chain.query(PROGRAM, &Query::Feed { feed }).unwrap() {
            Reply::Feed(card) => card.map(|card| card.read().unwrap()),
            other => panic!("Feed answers a card: {other:?}"),
        }
    }

    fn state(&self, feed: FeedId) -> State {
        self.feed(feed).unwrap().feed.state
    }

    fn address(&self, feed: FeedId) -> Address {
        match self.feed(feed).unwrap().feed.source {
            Source::Read(address) => *address,
            Source::Brought => panic!("feed {feed} is brought"),
        }
    }

    fn look(&self, feed: FeedId) -> Option<Look> {
        self.feed(feed).unwrap().look
    }

    /// What the computer a feed waits for says it read.
    fn reads(&self, feed: FeedId, got: Got) {
        let look = self.look(feed).expect("a look in hand");
        let read = Op::Read {
            feed,
            look: look.n,
            got,
        };
        self.submit(&look.node, &read).unwrap();
    }

    fn reads_next(&self, feed: FeedId, got: Got) {
        self.passes(15 * MINUTE);
        self.reads(feed, got);
        self.passes(0);
    }

    fn tries(&self, key: &[u8]) -> FeedId {
        let try_it = Op::Try {
            address: ISSUES.into(),
            recipe: None,
        };
        abi::decode(&self.submit(key, &try_it).unwrap()).unwrap()
    }

    fn follows(&self, things: Vec<Thing>) -> FeedId {
        let feed = self.tries(OWNER);
        self.reads(feed, sample(things.clone()));
        self.confirms(feed);
        self.reads(feed, whole(things));
        self.passes(0);
        feed
    }

    fn confirms(&self, feed: FeedId) {
        let recipe = self.address(feed).recipe.unwrap();
        let confirm = Op::Confirm {
            feed,
            name: "Outline issues".into(),
            parts: recipe.parts,
            every: 15,
        };
        self.submit(OTHER, &confirm).unwrap();
    }

    fn hears(&self, path: &str) {
        let subscribe = Subscriptions::Subscribe {
            address: format!("@ducktape-industries/feeds/{path}"),
            deliver: vec![1],
        };
        let hears = Hears::Send(subscribe);
        self.chain.submit(signed(OWNER), ROOM, &hears).unwrap();
    }

    fn heard(&self) -> Vec<(String, String)> {
        let heard: Vec<Announcement> = self.chain.query(ROOM, &()).unwrap();
        let said = heard
            .into_iter()
            .map(|one| (one.addresses[0].clone(), one.text));
        said.map(|(address, text)| {
            let at = address.rsplit_once("feeds/").unwrap().1.to_owned();
            (at, text)
        })
        .collect()
    }

    fn things(&self, query: Query) -> Vec<String> {
        match self.chain.query(PROGRAM, &query).unwrap() {
            Reply::Things(page) => {
                let held = page.items.iter().filter_map(Open::read);
                held.map(|held| held.thing.id).collect()
            }
            other => panic!("things are answered a page: {other:?}"),
        }
    }

    fn holds(&self, node: [u8; 32]) -> u64 {
        let ctx = self.chain.host(PROGRAM).query(self.chain.env(PROGRAM));
        HOLDS.get(&ctx, &node.to_vec()).unwrap().unwrap_or(0)
    }

    fn takes_only(&self, slot: u64, callers: Vec<AccountNumber>) {
        let terms = halo::Op::Terms {
            id: slot,
            terms: Some(halo::Terms {
                labels: Vec::new(),
                reserved: false,
                callers: Some(callers),
            }),
        };
        let ruled = self.chain.submit(the_vote(), halo::PROGRAM, &terms);
        ruled.unwrap();
    }
}

fn said(at: &str, text: &str) -> (String, String) {
    (at.to_owned(), text.to_owned())
}

#[test]
fn an_address_is_followed_once_someone_confirms_what_came_of_it() {
    let world = world(&[NODE]);
    let feed = world.tries(OWNER);
    assert_eq!(world.state(feed), State::Reading);
    assert_eq!(world.look(feed).unwrap().is_for, LookFor::ASample);
    let confirm = Op::Confirm {
        feed,
        name: "Outline issues".into(),
        parts: Parts::default(),
        every: 15,
    };
    assert_eq!(world.refused(OWNER, &confirm), code::WRONG_STATE);

    world.reads(feed, sample(vec![thing("1", "Search is slow")]));
    assert_eq!(world.state(feed), State::Asked);
    assert_eq!(world.look(feed), None);
    let asked = world.chain.query(PROGRAM, &Query::Sample { feed }).unwrap();
    let Reply::Sample(Some(shown)) = asked else {
        panic!("a sample waits to be confirmed");
    };
    let shown = shown.read().unwrap();
    assert_eq!(shown.things[0].thing.title, "Search is slow");
    assert_eq!(world.refused(OWNER, &confirm), code::INVALID_INPUT);

    world.confirms(feed);
    let card = world.feed(feed).unwrap();
    assert_eq!(card.feed.name, "Outline issues");
    assert_eq!(card.feed.state, State::Following { trouble: None });
    assert_eq!(card.look.unwrap().is_for, LookFor::ItsBeginning);
    let address = world.address(feed);
    assert_eq!(address.by, world.owner);
    assert_eq!(address.confirmed.unwrap().by, world.other);
}

#[test]
fn all_that_was_there_as_a_feed_began_is_kept_and_told_to_nobody() {
    let world = world(&[NODE]);
    world.hears("1");
    let feed = world.follows(vec![
        thing("1", "Search is slow"),
        closed(thing("2", "Typo")),
    ]);
    let page = PageRequest::every();
    assert_eq!(world.things(Query::Things { feed, page }), ["2", "1"]);
    assert!(world.heard().is_empty());
}

#[test]
fn what_moves_is_told_once_and_what_was_there_before_is_not() {
    let world = world(&[NODE]);
    world.hears("1");
    let feed = world.follows(vec![
        thing("1", "Search is slow"),
        on(OPEN_DAY, thing("2", "Release")),
    ]);
    assert_eq!(world.look(feed), None);

    let long_ago = Thing {
        created: Some(When::at(NEW_YEAR - 40 * DAY)),
        ..thing("3", "An old one somebody wrote to")
    };
    let moved = vec![
        long_ago,
        closed(thing("1", "Search is slow")),
        on(OPEN_DAY + 60 * MINUTE, thing("2", "Release")),
        thing("4", "Export to PDF"),
    ];
    world.reads_next(feed, whole(moved.clone()));
    let told = vec![
        said("1/1", "Closed."),
        said("1/2", "Thu 7 Jan, now 06:00 UTC. It was 05:00 UTC."),
        said("1/4", "New."),
    ];
    assert_eq!(world.heard(), told);

    world.reads_next(feed, whole(moved));
    assert_eq!(world.heard(), told);
    let touched = Thing {
        words: "Any news?".into(),
        ..thing("4", "Export to PDF")
    };
    world.reads_next(feed, whole(vec![touched]));
    assert_eq!(world.heard(), told);
    let known = Query::Known {
        feed,
        ids: vec!["4".into(), "9".into()],
    };
    let Reply::Known(known) = world.chain.query(PROGRAM, &known).unwrap() else {
        panic!("Known answers each id");
    };
    let first = known[0].as_ref().and_then(Open::read);
    assert_eq!(first.unwrap().words, "Any news?");
    assert_eq!(known[1], None);
}

#[test]
fn more_moves_than_are_told_at_once_are_all_told_in_the_order_they_moved() {
    let world = world(&[NODE]);
    world.hears("1");
    let feed = world.follows(vec![thing("0", "The first")]);
    let new: Vec<Thing> = (1..=20).map(|n| thing(&n.to_string(), "New")).collect();
    world.reads_next(feed, whole(new));
    let at: Vec<String> = world.heard().into_iter().map(|(at, _)| at).collect();
    let each: Vec<String> = (2..=21).map(|n| format!("1/{n}")).collect();
    assert_eq!(at, each);
}

#[test]
fn a_source_that_does_not_answer_is_told_of_once_and_once_as_it_reads_again() {
    let world = world(&[NODE]);
    world.hears("1");
    let feed = world.follows(vec![thing("1", "Search is slow")]);
    world.reads_next(feed, no_answer());
    let State::Following { trouble: Some(_) } = world.state(feed) else {
        panic!("one look that failed is trouble, and no more");
    };
    assert!(world.heard().is_empty());

    world.reads_next(feed, no_answer());
    assert!(matches!(world.state(feed), State::Failing(_)));
    world.reads_next(feed, no_answer());
    let fails = said("1", "github.com does not answer: it says 503.");
    assert_eq!(world.heard(), std::slice::from_ref(&fails));

    world.reads_next(feed, whole(vec![thing("2", "Export to PDF")]));
    assert_eq!(world.state(feed), State::Following { trouble: None });
    let again = said("1", "It reads again.");
    assert_eq!(world.heard(), [fails, again, said("1/2", "New.")]);
}

#[test]
fn a_source_that_took_a_part_away_is_read_no_more_until_someone_acts() {
    let world = world(&[NODE]);
    world.hears("1");
    let feed = world.follows(vec![thing("1", "Search is slow")]);
    world.reads_next(feed, no_state());
    world.reads_next(feed, no_state());
    assert!(matches!(world.state(feed), State::Stopped(_)));
    assert_eq!(world.address(feed).next, None);
    let told = "github.com no longer sends State. Nothing has been taken in since, so nothing here is wrong.";
    assert_eq!(world.heard(), [said("1", told)]);
    world.passes(DAY);
    assert_eq!(world.look(feed), None);

    world.submit(OTHER, &Op::Look { feed }).unwrap();
    world.reads(feed, whole(vec![thing("1", "Search is slow")]));
    assert_eq!(world.state(feed), State::Following { trouble: None });
    world.passes(15 * MINUTE);
    assert_eq!(world.look(feed).unwrap().is_for, LookFor::WhatMoved);
}

#[test]
fn a_server_that_asks_to_wait_is_read_when_it_said_and_no_sooner() {
    let world = world(&[NODE]);
    let feed = world.follows(vec![thing("1", "Search is slow")]);
    let until = world.chain.env(PROGRAM).time + 180 * MINUTE;
    let wait = Got::Failed(Why::AskedToWait {
        host: "github.com".into(),
        until,
    });
    world.reads_next(feed, wait);
    assert_eq!(world.address(feed).next, Some(until));
    world.passes(60 * MINUTE);
    assert_eq!(world.look(feed), None);
    world.passes(120 * MINUTE);
    assert!(world.look(feed).is_some());
}

#[test]
fn a_look_its_computer_does_not_answer_goes_to_another_and_still_counts_as_its() {
    let world = world(&[NODE, SPARE]);
    let feed = world.follows(vec![thing("1", "Search is slow")]);
    world.passes(15 * MINUTE);
    let silent = world.look(feed).unwrap();
    assert_eq!(silent.node, NODE);
    world.passes(15 * MINUTE);
    let handed_on = world.look(feed).unwrap();
    assert_eq!(handed_on.node, SPARE);
    assert_eq!((world.holds(NODE), world.holds(SPARE)), (1, 1));
    world.reads(feed, whole(vec![thing("2", "Export to PDF")]));
    assert_eq!((world.holds(NODE), world.holds(SPARE)), (1, 0));

    let late = Op::Read {
        feed,
        look: silent.n,
        got: whole(vec![thing("3", "Too late")]),
    };
    world.submit(&NODE, &late).unwrap();
    assert_eq!(world.holds(NODE), 0);
    let page = PageRequest::every();
    assert_eq!(world.things(Query::Things { feed, page }), ["2", "1"]);
    assert_eq!(world.refused(&NODE, &late), code::NOT_FOUND);
}

#[test]
fn only_the_computer_a_look_was_handed_to_says_what_it_came_to() {
    let world = world(&[NODE]);
    let feed = world.tries(OWNER);
    let read = Op::Read {
        feed,
        look: world.look(feed).unwrap().n,
        got: sample(vec![thing("1", "Forged")]),
    };
    for key in [OWNER, &SPARE[..]] {
        assert_eq!(world.refused(key, &read), code::NOT_FOUND);
    }
}

#[test]
fn a_computer_that_breaks_off_stops_no_feed() {
    let world = world(&[NODE]);
    let had = vec![thing("1", "Search is slow")];
    let feed = world.follows(had.clone());
    world.hears("1");
    for _ in 0..3 {
        world.reads_next(feed, broke_off());
    }
    assert!(matches!(world.state(feed), State::Failing(_)));
    let told = "The computer that reads this broke off: the run trapped.";
    assert_eq!(world.heard(), [said("1", told)]);
    world.reads_next(feed, whole(had));
    assert_eq!(world.state(feed), State::Following { trouble: None });
}

#[test]
fn a_look_given_back_is_handed_out_again_at_once_and_counts_as_none() {
    let world = world(&[NODE]);
    let feed = world.tries(OWNER);
    let first = world.look(feed).unwrap();
    world.reads(feed, Got::GivenBack);
    let again = world.look(feed).unwrap();
    assert_eq!((again.n, again.is_for), (first.n + 1, LookFor::ASample));
    assert_eq!(world.state(feed), State::Reading);
    assert_eq!(world.holds(NODE), 1);

    world.reads(feed, sample(vec![thing("1", "Search is slow")]));
    assert_eq!(world.state(feed), State::Asked);
    assert_eq!(world.holds(NODE), 0);
}

#[test]
fn a_look_a_computer_left_goes_to_another_or_says_that_there_is_none() {
    let world = world(&[NODE, SPARE]);
    world.submit(&NODE, &Op::Hear).unwrap();
    let feed = world.tries(OWNER);
    for (slot, left) in [(0, Some(SPARE)), (1, None)] {
        let unplace = halo::Op::Unplace { id: slot };
        let gone = world.chain.submit(the_vote(), halo::PROGRAM, &unplace);
        gone.unwrap();
        world.passes(0);
        let node = world.look(feed).map(|look| look.node);
        assert_eq!(node, left.map(|node| node.to_vec()));
    }
    assert_eq!(world.state(feed), State::Unread(Why::NoComputer));
}

#[test]
fn a_computer_reads_only_for_whom_its_slot_takes_be_it_an_address_or_a_recipe() {
    let world = world(&[NODE]);
    world.takes_only(0, vec![world.owner]);
    let others = world.tries(OTHER);
    assert_eq!(world.state(others), State::Unread(Why::NoComputer));
    let owners = world.tries(OWNER);
    assert_eq!(world.state(owners), State::Reading);

    let again = Op::Again {
        feed: owners,
        address: Some("https://github.com/other/other/issues".into()),
        recipe: None,
    };
    world.submit(OTHER, &again).unwrap();
    assert_eq!(world.state(owners), State::Unread(Why::NoComputer));

    let teach = Op::Teach {
        recipe: Box::new(Recipe {
            name: "Others' issues".into(),
            read: "https://example.org/collect/{owner}/{repo}".into(),
            ..github()
        }),
    };
    world.submit(OTHER, &teach).unwrap();
    let by_their_recipe = world.tries(OWNER);
    assert_eq!(world.address(by_their_recipe).taught_by, Some(world.other));
    assert_eq!(world.state(by_their_recipe), State::Unread(Why::NoComputer));
}

#[test]
fn only_who_opened_a_feed_brings_things_to_it() {
    let world = world(&[]);
    world.hears("1");
    let open = Op::Open {
        name: "Workshop bookings".into(),
    };
    let feed: FeedId = abi::decode(&world.submit(OWNER, &open).unwrap()).unwrap();
    let bring = |id: &str| Op::Bring {
        feed,
        things: vec![thing(id, "Laser cutter")],
    };
    assert_eq!(world.refused(OTHER, &bring("1")), code::UNAUTHORIZED);
    world.submit(OWNER, &bring("1")).unwrap();
    world.passes(0);
    assert!(world.heard().is_empty());
    world.submit(OWNER, &bring("2")).unwrap();
    world.passes(0);
    assert_eq!(world.heard(), [said("1/2", "New.")]);
    assert_eq!(world.refused(OWNER, &Op::Look { feed }), code::WRONG_STATE);
}

#[test]
fn nobody_brings_things_to_a_feed_a_computer_reads() {
    let world = world(&[NODE]);
    let feed = world.follows(vec![thing("1", "Search is slow")]);
    let bring = Op::Bring {
        feed,
        things: vec![thing("2", "Forged")],
    };
    assert_eq!(world.refused(OWNER, &bring), code::UNAUTHORIZED);
}

#[test]
fn a_feed_followed_no_more_says_so_once_and_to_who_waits_on_one_of_its_things() {
    let world = world(&[NODE]);
    let things = (1..=45).map(|n| thing(&n.to_string(), "Search is slow"));
    let feed = world.follows(things.collect());
    world.hears("1");
    world.hears("1/7");
    let waits = Query::LinkEnds(LinkEnds {
        paths: vec![vec!["1".into(), "7".into()]],
        page: PageRequest::every(),
    });
    let Reply::LinkEnds(ends) = world.chain.query(PROGRAM, &waits).unwrap() else {
        panic!("LinkEnds answers each path");
    };
    let end = ends.items[0].1.clone().and_then(|end| end.read());
    assert_eq!(end, Some(WaitEnd::Comes));

    world.submit(OTHER, &Op::Unfollow { feed }).unwrap();
    assert_eq!(world.feed(feed), None);
    let page = PageRequest::every();
    assert!(world.things(Query::Things { feed, page }).is_empty());
    world.passes(0);
    world.passes(0);
    let nothing_more =
        "Search is slow: nothing more comes of it here, since Outline issues is followed no more.";
    let left = "Outline issues is followed no more.";
    assert_eq!(world.heard(), [said("1/7", nothing_more), said("1", left)]);
    let ctx = world.chain.host(PROGRAM).query(world.chain.env(PROGRAM));
    let kept = THINGS.scan(&ctx, THINGS.prefix_of(&feed)).unwrap();
    assert!(kept.is_empty());
    assert_eq!(LEAVING.get(&ctx, &feed).unwrap(), None);
}

#[test]
fn a_recipe_is_its_teachers_and_reads_before_those_every_network_has() {
    let world = world(&[NODE]);
    let fits = || {
        let asked = Query::Fits {
            address: ISSUES.into(),
        };
        match world.chain.query(PROGRAM, &asked).unwrap() {
            Reply::Fits(recipe) => recipe.unwrap().read().unwrap().name,
            other => panic!("Fits answers a recipe: {other:?}"),
        }
    };
    let common = github().name;
    assert_eq!(fits(), common);
    let recipe = Recipe {
        name: "Issues by votes".into(),
        ..github()
    };
    let teach = |recipe: &Recipe| Op::Teach {
        recipe: Box::new(recipe.clone()),
    };
    let forget = Op::Forget {
        name: recipe.name.clone(),
    };
    world.submit(OWNER, &teach(&recipe)).unwrap();
    assert_eq!(fits(), "Issues by votes");
    assert_eq!(world.refused(OTHER, &teach(&recipe)), code::UNAUTHORIZED);
    assert_eq!(world.refused(OTHER, &forget), code::UNAUTHORIZED);
    world.submit(OWNER, &forget).unwrap();
    assert_eq!(fits(), common);

    let taken = Recipe {
        name: common,
        ..recipe.clone()
    };
    assert_eq!(world.refused(OWNER, &teach(&taken)), code::INVALID_INPUT);
    let unfilled = Recipe {
        read: "https://example.org/{nowhere}".into(),
        ..recipe
    };
    assert_eq!(world.refused(OWNER, &teach(&unfilled)), code::INVALID_INPUT);
}

#[test]
fn an_address_no_browser_opens_is_refused() {
    let world = world(&[NODE]);
    for address in ["", "duck://example-1/@a/b/1", "localhost", "two words.org"] {
        let try_it = Op::Try {
            address: address.into(),
            recipe: None,
        };
        assert_eq!(
            world.refused(OWNER, &try_it),
            code::INVALID_INPUT,
            "{address}"
        );
    }
}

#[test]
fn things_are_read_by_how_they_moved_and_by_what_is_ahead() {
    let world = world(&[NODE]);
    let feed = world.follows(vec![
        on(OPEN_DAY + DAY, thing("1", "Second")),
        on(OPEN_DAY, thing("2", "First")),
        closed(on(OPEN_DAY, thing("3", "Cancelled"))),
        thing("4", "Whenever"),
    ]);
    let ahead = |from| {
        let page = PageRequest::every();
        world.things(Query::Ahead { feed, from, page })
    };
    assert_eq!(ahead(NEW_YEAR), ["2", "1"]);
    assert_eq!(ahead(OPEN_DAY + 1), ["1"]);

    let since = world.feed(feed).unwrap().feed.steps;
    world.reads_next(
        feed,
        whole(vec![on(OPEN_DAY + 2 * DAY, thing("2", "First"))]),
    );
    let page = PageRequest::every();
    let moved = Query::Moved { feed, since, page };
    assert_eq!(world.things(moved), ["2"]);
    assert_eq!(ahead(NEW_YEAR), ["1", "2"]);

    let called = Query::LinkPreviews(LinkPreviews {
        paths: vec![
            vec!["1".into()],
            vec!["1".into(), "2".into()],
            vec!["9".into()],
        ],
        page: PageRequest::every(),
    });
    let Reply::LinkPreviews(called) = world.chain.query(PROGRAM, &called).unwrap() else {
        panic!("LinkPreviews answers each path");
    };
    let called: Vec<_> = called.items.into_iter().map(|(_, called)| called).collect();
    let named = |name: &str| Some(name.to_owned());
    assert_eq!(called, [named("Outline issues"), named("First"), None]);
}
