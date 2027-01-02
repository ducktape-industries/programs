//! triggers on a MockChain beside the real metrics, identity, ownership, scheduler and subscriptions: a
//! shop's program that knows nothing of figures or triggers, a figure somebody else made of what it
//! answers, conditions on that figure, and two agents who are woken once one is met.
use std::cell::Cell;

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, HashKind, MockChain, MockHost, Origin, Program,
    QueryCtx, Scheme, blob_id, carried_in, code, interface_code,
};
use abi::open::Open;
use abi::spread::Spread;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::{Post, Said, Status};
use metrics_contract::{Definition, Kind, MINUTE, Op as Figures, Source, Takes, at_percentile};
use ownership::{Op as Owning, Party};
use programs_role::{Came, Change, Course, Entry, Query as Asked, Reply as Answered, Which, mock};
use store::Map;
use store::ends::{LinkEnds, WaitEnd};
use store::standings::{LinkStandings, Stage};

use crate::figures::{DAY, Of, Unit};
use crate::*;

mod answering;
mod judged;
mod listed;
mod met;
mod stands;

const SHOP: &str = "acme/orders";
const FIGURES: &str = metrics_contract::PROGRAM;
const ROOMS: &str = "acme/board";
const AGENTS: &str = "acme/agents";
const OWNER: &[u8] = b"owner-key";
const MAKER: &[u8] = b"maker-key";
const OTHER: &[u8] = b"other-key";
const START: u64 = 1_800_000_000_000;
/// Which programs run here beside the shop's.
const SEATED: [&str; 9] = [
    identity::PROGRAM,
    awaits::PROGRAM,
    scheduler::PROGRAM,
    ownership::PROGRAM,
    subscriptions::PROGRAM,
    "programs",
    ROOMS,
    FIGURES,
    PROGRAM,
];
const CODE_KIND: &str = "program";
/// The first two figures somebody makes of the shop's answers.
const WAITING: &str = "1";
const TAKEN: &str = "2";

thread_local! {
    /// The code the shop's program runs.
    static RUNS: Cell<Option<BlobId>> = const { Cell::new(None) };
    /// How often the shop's program went live, how long apart, and last at the start.
    static WENT_LIVE: Cell<(u64, u64)> = const { Cell::new((1, MINUTE)) };
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Shop {
    name: String,
    waiting: u64,
    taken: u64,
}

const SHOPS: Map<String, Shop> = Map::new("shop/");

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Put {
    Shop(Shop),
    Gone(String),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Orders {
    Shops { page: PageRequest },
    Packing,
}

/// How long the orders took to pack: a millisecond each that was taken, eight seconds each that waits.
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Packing {
    took: u64,
    each: Spread,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Counter {
    Shops(PageResponse<Shop>),
    Packing(Packing),
}

/// A shop's program, whose maker never heard of figures or of triggers.
struct Shops;

impl Program for Shops {
    const NAME: &'static str = SHOP;
    const TABLES: &'static [::program::schema::Table] = &[SHOPS.table()];
    type Op = Put;
    type Query = Orders;
    type Reply = Counter;

    fn execute(ctx: &ExecCtx, put: Put) -> Result<(), Error> {
        match put {
            Put::Shop(shop) => SHOPS.put(ctx, &shop.name.clone(), &shop),
            Put::Gone(name) => SHOPS.remove(ctx, &name),
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Orders) -> Result<Counter, Error> {
        let shops = SHOPS.all(ctx)?.into_iter().map(|(_, shop)| shop);
        let shops: Vec<Shop> = shops.collect();
        let Orders::Shops { page } = asked else {
            let (mut took, mut each) = (0, Spread::default());
            for shop in shops {
                for (orders, one) in [(shop.taken, 1_000), (shop.waiting, 8_000_000)] {
                    took += orders * one;
                    (0..orders).for_each(|_| each.count(one));
                }
            }
            return Ok(Counter::Packing(Packing { took, each }));
        };
        let listing = page.listing(ctx, PageRequest::scope_of(&"shops"))?;
        Ok(Counter::Shops(listing.slice(&shops)?))
    }
}

/// The roster, on which the shop's program went live at the start.
struct Programs;

fn entry(program: ::program::ProgramId, code: BlobId) -> Entry {
    Entry {
        program,
        code,
        params: Vec::new(),
    }
}

impl Program for Programs {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = Asked;
    type Reply = Answered;

    fn query(ctx: &QueryCtx, asked: Asked) -> Result<Answered, Error> {
        let own = blob_id(HashKind::Sha256, CODE_KIND, &interface_code::<Triggers>())?;
        let shops = RUNS.get().unwrap_or(own);
        let runs = |program: &str| match program {
            SHOP => Some(shops),
            seated if SEATED.contains(&seated) => Some(own),
            _ => None,
        };
        Ok(match asked {
            Asked::Program(program) => Answered::Program {
                height: ctx.env().height,
                entry: runs(&program).map(|code| entry(program, code)),
            },
            Asked::Carries {
                programs, sections, ..
            } => mock::carries(programs, |program| {
                let code = runs(program).and_then(|code| ctx.blob_get(code))?;
                Some(carried_in(&code.body, &sections))
            }),
            Asked::Changes {
                of: Which::Landed,
                page,
            } => {
                let (often, apart) = WENT_LIVE.get();
                let landed = |before: u64| {
                    Open::of(&Course {
                        height: 10,
                        change: Change::Set(entry(SHOP.into(), shops)),
                        by: None,
                        asked: None,
                        source: None,
                        came: Came::Landed {
                            time: START - before * apart,
                            before: None,
                        },
                    })
                };
                let landed: Vec<Open<Course>> = (0..often).map(landed).collect();
                let listing = page.listing(ctx, PageRequest::scope_of(&"landed"))?;
                Answered::Changes {
                    as_one: true,
                    page: listing.slice(&landed)?.into(),
                }
            }
            Asked::Roster => Answered::Roster {
                height: ctx.env().height,
                programs: vec![entry(SHOP.into(), shops)],
                views: Vec::new(),
            },
            Asked::Renames(_) => Answered::Renames(Vec::new()),
            other => panic!("nothing here asks the roster more: {other:?}"),
        })
    }
}

struct World {
    chain: MockChain,
    maker: AccountNumber,
    /// Two agents of the maker's.
    ada: AccountNumber,
    bo: AccountNumber,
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

/// A network whose shop has been read for a while: three shops, and few orders waiting at any.
fn world() -> World {
    let roles = MockHost::roles_with(subscriptions_trait::NAME, subscriptions::PROGRAM);
    let roles = MockHost::roles_and(roles, messaging_trait::NAME, ROOMS);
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
    chain.seat::<Programs>("programs");
    chain.seat::<other_messaging::Board>(ROOMS);
    chain.seat::<Shops>(SHOP);
    chain.seat_awaiting::<metrics::Metrics>(FIGURES);
    chain.seat_awaiting::<Triggers>(PROGRAM);
    let shops = interface_code::<Shops>();
    RUNS.set(Some(chain.put_blob(CODE_KIND, shops).unwrap()));
    let own = interface_code::<Triggers>();
    chain.put_blob(CODE_KIND, own).unwrap();
    let person = |key: &[u8], name: &str| {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        made(chain.submit(signed(key), identity::PROGRAM, &create))
    };
    let agent = |name: &str| {
        let create = identity::Op::CreateAgent { name: name.into() };
        made(chain.submit(signed(MAKER), identity::PROGRAM, &create))
    };
    let owner = person(OWNER, "Owner");
    let maker = person(MAKER, "Mina");
    person(OTHER, "Other");
    let (ada, bo) = (agent("Ada"), agent("Bo"));
    let runs = [
        "valset",
        SHOP,
        FIGURES,
        PROGRAM,
        ROOMS,
        AGENTS,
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
    for account in [ada, bo] {
        let script = identity::Script {
            calls: AGENTS.into(),
            config: String::new(),
        };
        let set = identity::Op::SetScript {
            account,
            script: Some(script),
        };
        chain
            .submit(signed(MAKER), identity::PROGRAM, &set)
            .unwrap();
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
    chain.init(FIGURES, &()).unwrap();
    chain.init(PROGRAM, &()).unwrap();
    chain.at(10, START);
    let world = World {
        chain,
        maker,
        ada,
        bo,
    };
    world.shop("Dock", 0, 100);
    world.shop("Mill", 4, 100);
    world.shop("Quay", 2, 100);
    assert_eq!(world.defines("Orders waiting", "waiting"), WAITING);
    assert_eq!(world.defines("Orders taken", "taken"), TAKEN);
    world
}

fn over(number: u64) -> Part {
    Part {
        figure: WAITING.into(),
        span: Span::Reading,
        is: Is::Over(Than::Number(number)),
    }
}

impl World {
    /// Over 20 orders waiting at a shop for three readings: Ada is woken, else Bo.
    fn terms(&self) -> Terms {
        Terms {
            words: "Orders pile up at a shop".into(),
            why: "People call theirs off after half an hour. There are never more than 10.".into(),
            when: vec![over(20)],
            things: Vec::new(),
            except: Vec::new(),
            readings: 3,
            wake: vec![self.ada, self.bo],
        }
    }

    fn submit(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(signed(key), PROGRAM, op)
    }

    fn sets(&self, terms: Terms) -> WasSet {
        self.sets_as(MAKER, terms)
    }

    fn sets_as(&self, key: &[u8], terms: Terms) -> WasSet {
        let set = Op::Set {
            terms,
            in_place_of: None,
        };
        let was_set = self.submit(key, &set).unwrap();
        self.settles();
        abi::decode(&was_set).unwrap()
    }

    fn shop(&self, name: &str, waiting: u64, taken: u64) {
        self.puts(&Put::Shop(Shop {
            name: name.into(),
            waiting,
            taken,
        }));
    }

    fn puts(&self, put: &Put) {
        self.chain.submit(signed(OTHER), SHOP, put).unwrap();
    }

    /// Makes a figure of what the shop's program answers, from outside of it.
    fn defines(&self, title: &str, field: &str) -> String {
        let shop = Kind {
            name: "shop".into(),
            title: "Shops".into(),
            also: Vec::new(),
        };
        let figure = Definition {
            title: title.into(),
            meaning: String::new(),
            also: Vec::new(),
            unit: Unit::Count,
            of: Of::Things(shop),
            takes: Takes::Standing,
            source: Source {
                query: r#"{"shops":{"page":{"limit":100}}}"#.into(),
                at: format!("/shops/items/*/{field}"),
                thing: Some("/shops/items/*/name".into()),
                per: None,
            },
        };
        let answered = self.figures(&Figures::Define {
            program: SHOP.into(),
            figure,
        });
        abi::decode(&answered).unwrap()
    }

    fn figures(&self, op: &Figures) -> Vec<u8> {
        let answered = self.chain.submit(signed(MAKER), FIGURES, op).unwrap();
        self.settles();
        answered
    }

    fn identity(&self, op: &identity::Op) {
        self.chain
            .submit(signed(MAKER), identity::PROGRAM, op)
            .unwrap();
    }

    fn narrows(&self, account: AccountNumber, party: identity::Party) {
        self.identity(&identity::Op::NarrowTo { account, party });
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

    /// Lets the figures be read so many times, and what stands on them be judged.
    fn readings(&self, readings: u64) {
        for _ in 0..readings {
            self.at_the_time(self.now() + metrics_contract::EVERY);
        }
    }

    fn ask(&self, query: &Query) -> Reply {
        self.chain.query(PROGRAM, query).unwrap()
    }

    fn card(&self, trigger: TriggerId) -> Card {
        match self.ask(&Query::Trigger { trigger }) {
            Reply::Trigger(Some(card)) => card.read().unwrap(),
            other => panic!("Trigger answers a card: {other:?}"),
        }
    }

    fn trigger(&self, trigger: TriggerId) -> Trigger {
        self.card(trigger).trigger
    }

    fn silent(&self, trigger: TriggerId) -> Option<Silent> {
        self.card(trigger).silent
    }

    fn longest_unjudged(&self) -> Option<TriggerId> {
        match self.ask(&Query::LongestUnjudged) {
            Reply::LongestUnjudged(longest) => longest.map(|one| one.read().unwrap().trigger),
            other => panic!("LongestUnjudged answers which one waits: {other:?}"),
        }
    }

    fn firing(&self, trigger: TriggerId, firing: u64) -> Option<Firing> {
        match self.ask(&Query::Firing { trigger, firing }) {
            Reply::Firing(firing) => firing.map(|firing| firing.read().unwrap()),
            other => panic!("Firing answers a firing: {other:?}"),
        }
    }

    /// The things that crossed a trigger one time, and whether each is back.
    fn crossed(&self, trigger: TriggerId, firing: u64) -> Vec<(String, bool)> {
        let asked = Query::Crossings {
            trigger,
            firing,
            page: PageRequest::first(50),
        };
        let Reply::Crossings(page) = self.ask(&asked) else {
            panic!("Crossings answers crossings");
        };
        let crossings = page.items.into_iter().map(|one| one.read().unwrap());
        crossings
            .map(|one| (one.thing, one.back.is_some()))
            .collect()
    }

    fn posts(&self) -> Vec<Post> {
        other_messaging::posts(&self.chain, ROOMS)
            .into_iter()
            .filter(|post| messaging_trait::is_named_by(&post.message_id, PROGRAM))
            .collect()
    }

    /// Where each was said, at which status, and the text.
    fn said(&self) -> Vec<(String, Status, String)> {
        let posts = self.posts().into_iter().map(|post| match post.said {
            Said::Notice { notice, text, .. } => {
                (post.at.resource.id, notice.status, text.unwrap_or_default())
            }
            other => panic!("whoever is woken is told by a notice: {other:?}"),
        });
        posts.collect()
    }

    fn stands_as(&self, step: &str) -> Option<Stage> {
        let asked = Query::LinkStandings(LinkStandings {
            paths: vec![vec![step.into()]],
            page: PageRequest::first(1),
        });
        let Reply::LinkStandings(stand) = self.ask(&asked) else {
            panic!("LinkStandings answers standings");
        };
        let (_, standing) = stand.items.into_iter().next().unwrap();
        standing.map(|standing| standing.stage)
    }

    fn ends_with(&self, step: &str) -> Option<WaitEnd> {
        let asked = Query::LinkEnds(LinkEnds {
            paths: vec![vec![step.into()]],
            page: PageRequest::first(1),
        });
        let Reply::LinkEnds(ends) = self.ask(&asked) else {
            panic!("LinkEnds answers ends");
        };
        let (_, end) = ends.items.into_iter().next().unwrap();
        end.map(|end| end.read().unwrap())
    }
}

fn is(word: &str) -> impl Fn(Option<Stage>) -> bool {
    move |stage| matches!(stage, Some(Stage::Over { word: said, .. }) if said == word)
}
