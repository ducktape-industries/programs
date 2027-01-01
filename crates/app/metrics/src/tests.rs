//! metrics on a MockChain beside the real identity, ownership, scheduler and subscriptions: a shop's
//! program that knows nothing of figures is read, changes, goes and comes back, and two computers tell
//! what they counted.
use std::cell::RefCell;

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, HashKind, MockChain, MockHost, Origin, Program,
    QueryCtx, Scheme, blob_id, carried_in, code, interface_code,
};
use abi::open::{Later, Open};
use abi::role::halo::Placement;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_role::{Lent, Terms, Which as Computers, Working};
use ownership::{Op as Owning, Party};
use programs_role::{Came, Change, Course, Entry, Which, mock};
use store::{Map, PageRows};
use validators_role::mock::Network;

use crate::*;

mod asked;
mod counted;
mod dashboards;
mod heard;
mod own;
mod placed;
mod spread;

const SHOP: &str = "acme/orders";
const HALOS: &str = "halo";
const OWNER: &[u8] = b"owner-key";
const MAKER: &[u8] = b"maker-key";
const OTHER: &[u8] = b"other-key";
const HERE: &[u8] = b"halo-1";
const THERE: &[u8] = b"halo-2";
const LAPTOP: &[u8] = b"halo-3";
const ALONE: &[u8] = b"halo-4";
const LENT: &[u8] = b"halo-5";
const NODE_HERE: &[u8] = b"node-1";
const NODE_THERE: &[u8] = b"node-2";
const START: u64 = 1_800_000_000_000;
const CODE_KIND: &str = "program";
const BLOCKS_A_ROUND: u64 = 12;

/// What runs as the shop's program, which program's change landed at which height, and how often a
/// code was asked what it answers.
#[derive(Default)]
struct Roster {
    shop: Option<BlobId>,
    landed: Vec<(u64, ProgramId)>,
    asked: u64,
}

thread_local! {
    static ROSTER: RefCell<Roster> = RefCell::default();
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Shop {
    name: String,
    waiting: u64,
    sent: u64,
    first_placed: Option<u64>,
    is_open: bool,
}

const SHOPS: Map<String, Shop> = Map::new("shop/");

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Put {
    Shop { name: String, shop: Option<Shop> },
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Orders {
    Shops { page: PageRequest },
    Greeting,
    Names,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answer {
    Shops(PageResponse<Shop>),
    Greeting(String),
    Names(Vec<String>),
}

/// A shop's program, whose maker never heard of figures.
struct Shops;

impl Program for Shops {
    const NAME: &'static str = SHOP;
    type Op = Put;
    type Query = Orders;
    type Reply = Answer;
    const TABLES: &'static [::program::schema::Table] = &[SHOPS.table()];

    fn execute(ctx: &ExecCtx, Put::Shop { name, shop }: Put) -> Result<(), Error> {
        match shop {
            Some(shop) => SHOPS.put(ctx, &name, &shop),
            None => SHOPS.remove(ctx, &name),
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Orders) -> Result<Answer, Error> {
        let shops = SHOPS.all(ctx)?.into_iter().map(|(_, shop)| shop);
        let shops: Vec<Shop> = shops.collect();
        let page = match asked {
            Orders::Shops { page } => page,
            Orders::Greeting => return Ok(Answer::Greeting("Good morning".into())),
            Orders::Names => {
                let names = shops.into_iter().map(|shop| shop.name);
                return Ok(Answer::Names(names.collect()));
            }
        };
        let listing = page.listing(ctx, PageRequest::scope_of(&"shops"))?;
        Ok(Answer::Shops(listing.slice(&shops)?))
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Stall {
    name: String,
    not_sent: u64,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Stalls {
    Shops(PageResponse<Stall>),
}

/// The same program after its maker named a field anew.
struct Renamed;

impl Program for Renamed {
    const NAME: &'static str = SHOP;
    type Op = Put;
    type Query = Orders;
    type Reply = Stalls;
    const TABLES: &'static [::program::schema::Table] = &[SHOPS.table()];

    fn execute(ctx: &ExecCtx, put: Put) -> Result<(), Error> {
        Shops::execute(ctx, put)
    }

    fn query(ctx: &QueryCtx, asked: Orders) -> Result<Stalls, Error> {
        let Orders::Shops { page } = asked else {
            return Err(::program::invalid("no greeting any more"));
        };
        let stalls = SHOPS.all(ctx)?.into_iter().map(|(name, shop)| Stall {
            name,
            not_sent: shop.waiting,
        });
        let listing = page.listing(ctx, PageRequest::scope_of(&"shops"))?;
        let items = stalls.collect();
        Ok(Stalls::Shops(listing.page(items, None)))
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asks {
    Names,
    Shops { page: PageRequest },
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Till {
    sent: u64,
    waiting: u64,
    name: String,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Tills {
    Names(Vec<String>),
    Shops(PageResponse<Till>),
}

/// The same program after its maker laid out anew what is asked and answered, and named nothing anew.
struct Reordered;

impl Program for Reordered {
    const NAME: &'static str = SHOP;
    type Op = Put;
    type Query = Asks;
    type Reply = Tills;
    const TABLES: &'static [::program::schema::Table] = &[SHOPS.table()];

    fn execute(ctx: &ExecCtx, put: Put) -> Result<(), Error> {
        Shops::execute(ctx, put)
    }

    fn query(ctx: &QueryCtx, asked: Asks) -> Result<Tills, Error> {
        let shops = SHOPS.all(ctx)?.into_iter();
        let Asks::Shops { page } = asked else {
            return Ok(Tills::Names(shops.map(|(name, _)| name).collect()));
        };
        let tills = shops.map(|(name, shop)| Till {
            sent: shop.sent,
            waiting: shop.waiting,
            name,
        });
        let listing = page.listing(ctx, PageRequest::scope_of(&"shops"))?;
        let items = tills.collect();
        Ok(Tills::Shops(listing.page(items, None)))
    }
}

struct Programs;

impl Program for Programs {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = programs_role::Query;
    type Reply = programs_role::Reply;

    fn query(ctx: &QueryCtx, asked: Self::Query) -> Result<Self::Reply, Error> {
        let installed = ROSTER.with_borrow(|roster| roster.shop);
        let own = blob_id(HashKind::Sha256, CODE_KIND, &interface_code::<Metrics>())?;
        let runs = |program: &str| match program {
            SHOP => installed,
            other if other.starts_with("acme/") => None,
            _ => Some(own),
        };
        let entry = |program: ProgramId, code| Entry {
            program,
            code,
            params: Vec::new(),
        };
        let height = ctx.env().height;
        Ok(match asked {
            programs_role::Query::Program(program) => programs_role::Reply::Program {
                height,
                entry: runs(&program).map(|code| entry(program, code)),
            },
            programs_role::Query::Carries {
                programs, sections, ..
            } => mock::carries(programs, |program| {
                ROSTER.with_borrow_mut(|roster| roster.asked += 1);
                let code = runs(program).and_then(|code| ctx.blob_get(code))?;
                Some(carried_in(&code.body, &sections))
            }),
            programs_role::Query::Roster => {
                let shop = installed.map(|code| entry(SHOP.to_owned(), code));
                let own = entry(PROGRAM.to_owned(), own);
                programs_role::Reply::Roster {
                    height,
                    programs: [own].into_iter().chain(shop).collect(),
                    views: Vec::new(),
                }
            }
            programs_role::Query::Changes {
                of: Which::Landed, ..
            } => {
                let landed = ROSTER.with_borrow(|roster| roster.landed.clone());
                let landed = landed.into_iter().rev().map(|(height, program)| {
                    Open::of(&Course {
                        height,
                        change: Change::Remove(program),
                        by: None,
                        asked: None,
                        source: None,
                        came: Came::Landed {
                            time: START,
                            before: None,
                        },
                    })
                });
                programs_role::Reply::Changes {
                    as_one: true,
                    page: PageRows {
                        items: landed.collect(),
                        next: None,
                    },
                }
            }
            other => panic!("metrics asks programs nothing else: {other:?}"),
        })
    }
}

struct Validators;

impl Program for Validators {
    const NAME: &'static str = "valset";
    type Op = ();
    type Query = validators_role::Query;
    type Reply = validators_role::Reply;

    fn query(_: &QueryCtx, asked: Self::Query) -> Result<Self::Reply, Error> {
        Network::of([NODE_HERE, NODE_THERE, ALONE].map(<[u8]>::to_vec)).answer(asked)
    }
}

/// The halos metrics is placed on, one account's: two beside a node that is a member of the network, one
/// that is a member itself, one that is none and gets the network's work, and a laptop's.
struct Halos;

impl Program for Halos {
    const NAME: &'static str = HALOS;
    type Op = ();
    type Query = halo_role::Query;
    type Reply = halo_role::Reply;

    fn query(ctx: &QueryCtx, asked: Self::Query) -> Result<Self::Reply, Error> {
        let is_one = |node: &[u8]| [HERE, THERE, LAPTOP, ALONE, LENT].contains(&node);
        Ok(match asked {
            halo_role::Query::Computers {
                which: Computers::Keys(keys),
                ..
            } => {
                let known = keys.into_iter().filter(|key| is_one(key));
                halo_role::Reply::Computers {
                    computers: known.map(listed).collect(),
                    next: None,
                }
            }
            halo_role::Query::Slots {
                program,
                node: Some(node),
                ..
            } => {
                let working = || Working {
                    placement: slot_of(program, &node, ctx.env().height),
                    terms: Terms {
                        reserved: node != LENT,
                        ..Terms::default()
                    },
                };
                let slot = is_one(&node).then(|| Open::of(&working()));
                halo_role::Reply::Slots {
                    slots: slot.into_iter().collect(),
                    next: None,
                }
            }
            halo_role::Query::Beside { key } => halo_role::Reply::Beside(beside(&key)),
            other => panic!("metrics asks halo nothing else: {other:?}"),
        })
    }
}

fn beside(key: &[u8]) -> Option<Vec<u8>> {
    let pairs = [(HERE, NODE_HERE), (THERE, NODE_THERE)];
    let other = pairs.into_iter().find_map(|(halo, node)| match key {
        _ if key == halo => Some(node),
        _ if key == node => Some(halo),
        _ => None,
    });
    other.map(<[u8]>::to_vec)
}

fn listed(key: Vec<u8>) -> Open<halo_role::Computer> {
    Open::of(&halo_role::Computer {
        beside: beside(&key),
        key,
        owner: Some(1),
        since: 0,
        runs: None,
        lent: Open::of(&Lent {
            share: Open::of(&Default::default()),
            most: None,
            anyone: Later(false),
        }),
    })
}

fn slot_of(program: String, halo: &[u8], since: u64) -> Placement {
    Placement {
        id: 1,
        node: halo.to_vec(),
        program,
        code: blob_id(HashKind::Sha256, CODE_KIND, b"code").unwrap(),
        grants: Vec::new(),
        folder: None,
        by: 1,
        since,
    }
}

struct World {
    chain: RefCell<MockChain>,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn made(output: Result<Vec<u8>, Error>) -> u64 {
    abi::decode(&output.unwrap()).unwrap()
}

fn network() -> World {
    ROSTER.take();
    let roles = MockHost::roles_with(subscriptions_trait::NAME, subscriptions::PROGRAM);
    let roles = MockHost::roles_and(roles, abi::role::HALO, HALOS);
    let left_out = [abi::role::ACCESS, "messaging"];
    let filled = roles.iter().filter(|(role, _)| !left_out.contains(role));
    let roles = filled.map(|(role, program)| (role.to_owned(), program.clone()));
    let mut chain = MockChain::founded(roles.collect());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<Programs>("programs");
    chain.seat::<Validators>("valset");
    chain.seat::<Halos>(HALOS);
    chain.seat_awaiting::<Metrics>(PROGRAM);
    let person = |key: &[u8], name: &str| {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        made(chain.submit(signed(key), identity::PROGRAM, &create))
    };
    let owner: AccountNumber = person(OWNER, "Owner");
    person(MAKER, "Maker");
    person(OTHER, "Other");
    let runs = [
        "valset",
        SHOP,
        PROGRAM,
        identity::PROGRAM,
        subscriptions::PROGRAM,
        scheduler::PROGRAM,
    ];
    for program in runs {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    let the_vote = || Origin::Program("valset".into());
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
    World {
        chain: RefCell::new(chain),
    }
}

fn world() -> World {
    let world = network();
    world.installs::<Shops>();
    world.opens_three();
    world
}

fn waiting(by_shop: bool) -> Definition {
    let shop = Kind {
        name: "shop".into(),
        title: "Shops".into(),
        also: Vec::new(),
    };
    Definition {
        title: "Orders waiting".into(),
        meaning: "Taken and not sent yet.".into(),
        also: Vec::new(),
        unit: Unit::Count,
        of: match by_shop {
            true => Of::Things(shop),
            false => Of::Network,
        },
        takes: Takes::Standing,
        source: Source {
            query: r#"{"shops":{"page":{"limit":100}}}"#.into(),
            at: "/shops/items/*/waiting".into(),
            thing: by_shop.then(|| "/shops/items/*/name".into()),
            per: None,
        },
    }
}

fn sent() -> Definition {
    let mut sent = waiting(true);
    sent.title = "Orders sent".into();
    sent.takes = Takes::Growing;
    sent.source.at = "/shops/items/*/sent".into();
    sent
}

fn tells(counts: &[(Option<&str>, Option<&str>, Counted, u64)]) -> Op {
    tells_since(START, counts)
}

fn tells_since(began: u64, counts: &[(Option<&str>, Option<&str>, Counted, u64)]) -> Op {
    let of = |counter: Counter| {
        let counted = counts.iter().filter(|count| count.2.counter() == counter);
        let told = counted.map(|(program, part, of, total)| Told {
            program: program.map(str::to_owned),
            part: part.map(str::to_owned),
            counts: vec![Count {
                of: *of,
                total: *total,
                per: None,
            }],
        });
        let told: Vec<Told> = told.collect();
        (!told.is_empty()).then_some(Counts { began, told })
    };
    Op::Tell {
        node: of(Counter::Node),
        halo: of(Counter::Halo),
    }
}

impl World {
    fn lands(&self, program: &str) {
        let height = self.chain.borrow().env(PROGRAM).height;
        let landed = (height, program.to_owned());
        ROSTER.with_borrow_mut(|roster| roster.landed.push(landed));
    }

    fn installs<P: Program>(&self)
    where
        P::Op: BorshSchema,
        P::Query: BorshSchema,
        P::Reply: BorshSchema,
    {
        self.seats::<P>();
        self.lands(SHOP);
    }

    fn seats<P: Program>(&self)
    where
        P::Op: BorshSchema,
        P::Query: BorshSchema,
        P::Reply: BorshSchema,
    {
        let mut chain = self.chain.borrow_mut();
        let ran = ROSTER.with_borrow(|roster| roster.shop.is_some());
        let kept = ran.then(|| chain.host(SHOP).borrow().state.clone());
        let host = chain.seat::<P>(SHOP);
        host.borrow_mut().state = kept.unwrap_or_default();
        let runs = chain.put_blob(CODE_KIND, interface_code::<P>()).unwrap();
        ROSTER.with_borrow_mut(|roster| roster.shop = Some(runs));
    }

    fn shop(&self, name: &str, waiting: u64, sent: u64) {
        let shop = Shop {
            name: name.into(),
            waiting,
            sent,
            first_placed: (waiting > 0).then_some(START - HOUR),
            is_open: waiting > 0,
        };
        self.puts(name, Some(shop));
    }

    fn opens_three(&self) {
        self.shop("Dock", 0, 0);
        self.shop("Mill", 4, 100);
        self.shop("Quay", 2, 30);
    }

    fn puts(&self, name: &str, shop: Option<Shop>) {
        let name = name.to_owned();
        let put = Put::Shop { name, shop };
        let chain = self.chain.borrow();
        chain.submit(signed(MAKER), SHOP, &put).unwrap();
    }

    fn submit(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.borrow().submit(signed(key), PROGRAM, op)
    }

    fn defines(&self, figure: Definition) -> FigureId {
        let program = SHOP.to_owned();
        let define = Op::Define { program, figure };
        let figure = self.submit(MAKER, &define).unwrap();
        self.settles();
        abi::decode(&figure).unwrap()
    }

    fn at_the_time(&self, time: u64) {
        let chain = self.chain.borrow();
        for _ in 0..BLOCKS_A_ROUND {
            let height = chain.env(PROGRAM).height + 1;
            chain.at(height, time);
        }
    }

    fn settles(&self) {
        let time = self.chain.borrow().env(PROGRAM).time;
        self.at_the_time(time);
    }

    fn rounds(&self, rounds: u64) {
        for _ in 0..rounds {
            let time = self.chain.borrow().env(PROGRAM).time;
            self.at_the_time(time + EVERY);
        }
    }

    fn now(&self) -> u64 {
        self.chain.borrow().env(PROGRAM).time
    }

    fn tries(&self, program: &str, figure: Definition) -> Tried {
        let program = program.to_owned();
        match self.ask(&Query::Try { program, figure }).unwrap() {
            Reply::Tried(tried) => tried.read().unwrap(),
            other => panic!("Try answers what it would read: {other:?}"),
        }
    }

    fn ask(&self, query: &Query) -> Result<Reply, Error> {
        self.chain.borrow().query(PROGRAM, query)
    }

    fn standings(&self, figure: &str) -> Vec<Standing> {
        let asked = Query::Standings {
            figure: figure.into(),
            things: Vec::new(),
            page: PageRequest::first(1_000),
        };
        let Reply::Standings(page) = self.ask(&asked).unwrap() else {
            panic!("Standings answers standings");
        };
        let standings = page.items.into_iter().map(|one| one.read().unwrap());
        let mut standings: Vec<Standing> = standings.collect();
        standings.sort_by(|one, other| one.series.thing.cmp(&other.series.thing));
        standings
    }

    fn each(
        &self,
        figure: &str,
        of: impl Fn(&Standing) -> Option<u64>,
    ) -> Vec<(String, Option<u64>)> {
        let standings = self.standings(figure).into_iter();
        let each = standings.map(|one| (one.series.thing.clone(), of(&one)));
        each.collect()
    }

    fn newest(&self, figure: &str) -> Vec<(String, Option<u64>)> {
        self.each(figure, |one| one.newest)
    }

    fn figure(&self, figure: &str) -> Option<Figure> {
        let asked = Query::Figure {
            figure: figure.into(),
        };
        match self.ask(&asked).unwrap() {
            Reply::Figure(figure) => figure.map(|figure| figure.read().unwrap()),
            other => panic!("Figure answers a figure: {other:?}"),
        }
    }

    fn line(&self, figure: &str, thing: &str, from: u64, to: u64, step: u64) -> Vec<Option<u64>> {
        let series = Series {
            figure: figure.into(),
            thing: thing.into(),
        };
        let asked = Query::Lines {
            series: vec![series],
            from,
            to,
            step,
        };
        match self.ask(&asked).unwrap() {
            Reply::Lines(mut lines) => lines.remove(0).values,
            other => panic!("Lines answers lines: {other:?}"),
        }
    }
}

fn all(values: &[(&str, Option<u64>)]) -> Vec<(String, Option<u64>)> {
    let owned = values
        .iter()
        .map(|(thing, value)| ((*thing).to_owned(), *value));
    owned.collect()
}
