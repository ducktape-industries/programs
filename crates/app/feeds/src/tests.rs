//! feeds on a MockChain beside the real identity, ownership, scheduler, awaits and subscriptions: a web
//! that keeps each request open until a test answers it, a room that hears what came, and a program that
//! follows feeds and hears how that ended.
use std::future::ready;

use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, Ticket,
    code,
};
use abi::role::halo::http::Response;
use awaits::{AwaitedCall, CallBrought, CallCame, Ends as _, Resolve as _, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use ownership::{Op as Owning, Party};
use pending_trait::Delivery;
use store::Item;
use store::ends::{LinkEnds, WaitEnd};
use subscriber_trait::Announcement;

use crate::state::MINUTE;
use crate::*;

mod followed;
mod handed_in;
mod looked;
mod outside;
mod pages;
mod read_by_description;
mod services;
mod stands;

const WEB: &str = "acme/web";
const ROOM: &str = "acme/room";
const CALLER: &str = "acme/caller";
const BOARDS: &str = "acme/boards";
const OWNER: &[u8] = b"owner-key";
const MINA: &[u8] = b"mina-key";
const OTHER: &[u8] = b"other-key";
const START: u64 = 1_800_000_000_000;
const KIT: &str = "library-releases/shop-kit";
const AT: &str = "https://example.org/shop-kit/releases.atom";

/// A request nobody answered yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Asked {
    target: String,
    headers: Vec<(String, String)>,
    name: Vec<u8>,
    ticket: Ticket,
}

const ASKED: Item<Vec<Asked>> = Item::new("asked");
const TAKEN_BACK: Item<u64> = Item::new("taken-back");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Page {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// What the web makes of its oldest request.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Oldest {
    Answered(Page),
    Refused(String),
}

struct Web;

impl Program for Web {
    const NAME: &'static str = WEB;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Web: egress_trait, pending_trait));
    type Op = Oldest;
    type Query = ();
    type Reply = (Vec<Asked>, u64);

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        let asked = ASKED.get(ctx)?.unwrap_or_default();
        Ok((asked, TAKEN_BACK.get(ctx)?.unwrap_or_default()))
    }
}

impl Awaiting for Web {
    async fn execute(ctx: Ctx, oldest: Oldest) -> Result<(), Error> {
        let mut asked = ASKED.get(&ctx)?.unwrap_or_default();
        let ticket = asked.remove(0).ticket;
        ASKED.put(&ctx, &asked);
        let answer = match oldest {
            Oldest::Refused(said) => Err(::program::invalid(said)),
            Oldest::Answered(page) => Ok(abi::encode(&Response {
                status: page.status,
                headers: page.headers,
                body: page.body,
            })),
        };
        ctx.resolve(ticket, answer).map(drop)
    }
}

impl egress_trait::Egress for Web {
    fn request(
        ctx: &Ctx,
        request: egress_trait::Request,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(kept_open(ctx, request))
    }
}

fn kept_open(ctx: &Ctx, request: egress_trait::Request) -> Result<(), Error> {
    let Delivery::Named { name } = request.delivery else {
        panic!("a look is asked under its name");
    };
    assert_eq!(request.service, egress_trait::WEB);
    let mut asked = ASKED.get(ctx)?.unwrap_or_default();
    asked.push(Asked {
        target: request.head.target,
        headers: request.head.headers,
        name,
        ticket: ctx.defer()?,
    });
    ASKED.put(ctx, &asked);
    Ok(())
}

impl pending_trait::Pending for Web {
    fn rejoin(_: &Ctx, _: Delivery) -> Result<(), Error> {
        panic!("feeds takes no request up again")
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(taken_back(ctx, delivery))
    }
}

fn taken_back(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    let mut asked = ASKED.get(ctx)?.unwrap_or_default();
    let at = (asked.iter()).position(|one| {
        delivery
            == Delivery::Named {
                name: one.name.clone(),
            }
    });
    let Some(at) = at else {
        return Err(::program::not_found("no open request has that name"));
    };
    let ticket = asked.remove(at).ticket;
    ASKED.put(ctx, &asked);
    TAKEN_BACK.put(ctx, &(TAKEN_BACK.get(ctx)?.unwrap_or_default() + 1));
    let withdrawn = Error::new(pending_trait::WITHDRAWN, "its requester withdrew it");
    ctx.resolve(ticket, Err(withdrawn)).map(drop)
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Hears {
    Heard(Announcement),
}

const HEARD: Item<Vec<Announcement>> = Item::new("heard");

struct Room;

impl Program for Room {
    const NAME: &'static str = ROOM;
    type Op = Hears;
    type Query = ();
    type Reply = Vec<Announcement>;

    fn execute(ctx: &ExecCtx, Hears::Heard(said): Hears) -> Result<(), Error> {
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push(said);
        HEARD.put(ctx, &heard);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Announcement>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Called {
    Feeds(Op),
    Sends(Op),
    Came(CallBrought),
}

const ENDS: Item<Vec<WorkEnd>> = Item::new("ends");

struct Caller;

impl Program for Caller {
    const NAME: &'static str = CALLER;
    type Op = Called;
    type Query = ();
    type Reply = Vec<WorkEnd>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<WorkEnd>, Error> {
        Ok(ENDS.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Caller {
    async fn execute(ctx: Ctx, called: Called) -> Result<(), Error> {
        let op = match called {
            Called::Feeds(op) => op,
            Called::Sends(op) => {
                ctx.emit(PROGRAM, &op, ::program::Reply::None);
                return Ok(());
            }
            Called::Came(CallBrought { came, .. }) => {
                let CallCame::End(end) = came else {
                    panic!("the run that asked is over: only the end is brought");
                };
                let mut ends = ENDS.get(&ctx)?.unwrap_or_default();
                ends.push(end);
                ENDS.put(&ctx, &ends);
                return Ok(());
            }
        };
        let mut call = ctx.call_raw(PROGRAM, abi::encode(&op));
        let sent = AwaitedCall {
            program: PROGRAM.into(),
            ticket: call.ticket()?,
        };
        ctx.hold(sent, CallBrought::to_op(Called::Came))?;
        call.await.map(drop)
    }
}

struct World {
    chain: MockChain,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn the_vote() -> Origin {
    Origin::Program("valset".into())
}

fn made(output: Result<Vec<u8>, Error>) -> u64 {
    abi::decode(&output.unwrap()).unwrap()
}

fn world() -> World {
    let roles = MockHost::roles_with(subscriptions_trait::NAME, subscriptions::PROGRAM);
    let roles = MockHost::roles_and(roles, egress_trait::NAME, WEB);
    let roles = MockHost::roles_and(roles, outside_trait::NAME, PROGRAM);
    let filled = roles
        .iter()
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()));
    let mut chain = MockChain::founded(filled.collect());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<Room>(ROOM);
    chain.seat::<outside::Boards>(BOARDS);
    chain.seat_awaiting::<Web>(WEB);
    chain.seat_awaiting::<Caller>(CALLER);
    chain.seat_awaiting::<Feeds>(PROGRAM);
    let person = |key: &[u8], name: &str| {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        made(chain.submit(signed(key), identity::PROGRAM, &create))
    };
    let owner = person(OWNER, "Owner");
    person(MINA, "Mina");
    person(OTHER, "Other");
    let runs = [
        "valset",
        WEB,
        ROOM,
        CALLER,
        BOARDS,
        PROGRAM,
        subscriptions::PROGRAM,
        scheduler::PROGRAM,
        identity::PROGRAM,
    ];
    for program in runs {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    let group = Owning::CreateGroup {
        name: "owners".into(),
        manager: Party::Vote,
        members: vec![owner],
    };
    let group = made(chain.submit(the_vote(), ownership::PROGRAM, &group));
    let named = Owning::NameOwners { group };
    chain
        .submit(the_vote(), ownership::PROGRAM, &named)
        .unwrap();
    chain.init(PROGRAM, &()).unwrap();
    chain.at(10, START);
    World { chain }
}

/// A page of a feed, its newest entry first, each by its number.
fn atom(entries: impl IntoIterator<Item = u64>) -> String {
    let entries = entries.into_iter().map(|n| {
        format!(
            "<entry><id>tag:example.org,2026:{n}</id><title>v{n}</title>\
             <link href=\"https://example.org/v{n}\"/><updated>2026-12-29T19:07:00Z</updated>\
             <content type=\"html\">&lt;p&gt;Fixes {n}&lt;/p&gt;</content></entry>"
        )
    });
    let entries: String = entries.collect();
    format!("<feed xmlns=\"http://www.w3.org/2005/Atom\"><title>Releases</title>{entries}</feed>")
}

fn answer(status: u16, headers: &[(&str, &str)], body: impl Into<Vec<u8>>) -> Oldest {
    let headers = headers.iter();
    Oldest::Answered(Page {
        status,
        headers: headers
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.into(),
    })
}

fn page(entries: impl IntoIterator<Item = u64>) -> Oldest {
    answer(200, &[], atom(entries))
}

fn follow(name: &str) -> Op {
    Op::Follow {
        name: name.into(),
        url: AT.into(),
        every: 10,
        how: None,
    }
}

fn look_again(name: &str) -> Op {
    Op::Change {
        name: name.into(),
        url: None,
        every: None,
        how: None,
    }
}

fn unfollow(name: &str) -> Op {
    Op::Unfollow { name: name.into() }
}

fn first_page() -> PageRequest {
    PageRequest::first(50)
}

impl World {
    /// A feed whose first page held these entries.
    fn following(entries: impl IntoIterator<Item = u64>) -> World {
        let world = world();
        world.submit(MINA, &follow(KIT)).unwrap();
        world.web(page(entries));
        world
    }

    fn submit(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(signed(key), PROGRAM, op)
    }

    /// Has a program send an op, and wait to hear how it ended.
    fn calls(&self, op: Op) {
        self.caller(&Called::Feeds(op));
    }

    fn caller(&self, called: &Called) {
        self.chain.submit(signed(MINA), CALLER, called).unwrap();
    }

    fn ends(&self) -> Vec<WorkEnd> {
        self.settles();
        self.chain.query(CALLER, &()).unwrap()
    }

    fn now(&self) -> u64 {
        self.chain.env(PROGRAM).time
    }

    fn at_the_time(&self, time: u64) {
        for _ in 0..12 {
            let height = self.chain.env(PROGRAM).height + 1;
            self.chain.at(height, time);
        }
    }

    /// Lets what was booked for now run.
    fn settles(&self) {
        self.at_the_time(self.now());
    }

    fn minutes_later(&self, minutes: u64) {
        self.at_the_time(self.now() + minutes * MINUTE);
    }

    fn asked(&self) -> Vec<Asked> {
        let (asked, _): (Vec<Asked>, u64) = self.chain.query(WEB, &()).unwrap();
        asked
    }

    fn taken_back(&self) -> u64 {
        let (_, taken_back): (Vec<Asked>, u64) = self.chain.query(WEB, &()).unwrap();
        taken_back
    }

    fn web(&self, oldest: Oldest) {
        self.chain.submit(the_vote(), WEB, &oldest).unwrap();
        self.settles();
    }

    /// Has the room hear what comes at an address and below it.
    fn hears(&self, address: &str) {
        let subscribe = subscriptions::Op::Subscribe {
            address: format!("@{PROGRAM}{address}"),
            deliver: vec![0],
        };
        let room = Origin::Program(ROOM.into());
        self.chain
            .submit(room, subscriptions::PROGRAM, &subscribe)
            .unwrap();
    }

    fn heard(&self) -> Vec<(String, String)> {
        let heard: Vec<Announcement> = self.chain.query(ROOM, &()).unwrap();
        heard.into_iter().map(|one| (one.kind, one.text)).collect()
    }

    fn ask(&self, query: &Query) -> Reply {
        self.chain.query(PROGRAM, query).unwrap()
    }

    fn feed(&self, name: &str) -> Option<Feed> {
        match self.ask(&Query::Feed { name: name.into() }) {
            Reply::Feed(feed) => feed.map(|feed| feed.read().unwrap()),
            other => panic!("Feed answers a feed: {other:?}"),
        }
    }

    fn kit(&self) -> Feed {
        self.feed(KIT).unwrap()
    }

    fn named(&self, query: &Query) -> Vec<String> {
        let Reply::Feeds(page) = self.ask(query) else {
            panic!("Feeds and Behind answer feeds");
        };
        let feeds = page.items.into_iter().map(|feed| feed.read().unwrap());
        feeds.map(|feed| feed.name).collect()
    }

    fn under(&self, path: &str) -> Vec<String> {
        self.named(&Query::Feeds {
            under: Some(path.into()),
            page: first_page(),
        })
    }

    fn behind(&self) -> Vec<String> {
        self.named(&Query::Behind { page: first_page() })
    }

    /// The numbers and titles of what came of the feed, the newest first.
    fn entries(&self) -> Vec<(u64, String)> {
        self.headlines(&Query::Entries {
            name: KIT.into(),
            page: first_page(),
        })
    }

    fn headlines(&self, query: &Query) -> Vec<(u64, String)> {
        let Reply::Headlines(page) = self.ask(query) else {
            panic!("Entries and Since answer headlines");
        };
        let heads = page.items.into_iter().map(|head| head.read().unwrap());
        heads.map(|head| (head.n, head.title)).collect()
    }

    fn entry(&self, n: u64) -> Option<Entry> {
        let asked = Query::Entry {
            name: KIT.into(),
            n,
        };
        match self.ask(&asked) {
            Reply::Entry(entry) => entry.map(|entry| entry.read().unwrap()),
            other => panic!("Entry answers an entry: {other:?}"),
        }
    }

    fn stands(&self, n: u64) -> Stands {
        self.entry(n).unwrap().head.stands.0.unwrap()
    }

    /// What ends a wait at an entry.
    fn ends_at(&self, n: u64) -> Option<WaitEnd> {
        let path = KIT.split('/').map(str::to_owned).chain([n.to_string()]);
        let asked = LinkEnds {
            paths: vec![path.collect()],
            page: first_page(),
        };
        let Reply::LinkEnds(mut ends) = self.ask(&Query::LinkEnds(asked)) else {
            panic!("LinkEnds answers ends");
        };
        ends.items.remove(0).1.map(|end| end.read().unwrap())
    }

    fn last_heard(&self) -> (String, String) {
        self.heard().pop().unwrap()
    }

    fn rows(&self) -> ExecCtx {
        self.chain.host(PROGRAM).exec(MockHost::env(PROGRAM))
    }
}
