//! calendar on a MockChain beside the real identity, scheduler and subscriptions: a board that keeps the
//! conversations and each post as it came, and a shop's program that knows nothing of any calendar, whose
//! orders are due and whose jobs stand and end.
use ::program::crosspond::{SECTION, spoken};
use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, HashKind, MockChain, MockHost, Origin, Program,
    QueryCtx, Scheme, blob_id, carried_in, interface_code,
};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use dated_trait::{Dated, HasDates};
use messaging_trait::{Post, Said as Posted};
use other_encryption::Circle;
use programs_role::{Query as Asked, Reply as Answered, Section, mock};
use store::Map;
use store::standings::{Stage, Standing, Tone};
use store::things::Thing;
use subscriptions_trait::Went;

use crate::*;
use ended::Ear;
use told::Notices;

mod agents;
mod days;
mod due;
mod ended;
mod lists;
mod people;
mod private;
mod told;

const SHOP: &str = "acme/orders";
const ROOMS: &str = "acme/board";
const HARNESS: &str = "harness";
const MINA: &[u8] = b"mina-key";
const JUN: &[u8] = b"jun-key";
const SORA: &[u8] = b"sora-key";
/// Monday the 1st of February 2027, nine in the morning in Seoul.
const START: u64 = 1_801_440_000_000;
const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const SEOUL: &str = "Asia/Seoul";
const CODE_KIND: &str = "program";

/// A job of the shop's: how it is called, and how it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Job {
    title: String,
    over: Option<String>,
    due: String,
}

const JOBS: Map<u64, Job> = Map::new("job/");
const ENDLESS: u64 = 1_000;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Put {
    Job(u64, Job),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Orders {
    LinkThings(store::things::LinkThings),
    LinkStandings(store::standings::LinkStandings),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Counter {
    LinkThings(store::things::Things),
    LinkStandings(store::standings::Standings),
}

struct Shop;

fn job(ctx: &QueryCtx, path: &[String]) -> Result<Option<(u64, Job)>, Error> {
    let Some(id) = path.first().and_then(|id| id.parse().ok()) else {
        return Ok(None);
    };
    Ok(JOBS.get(ctx, &id)?.map(|job| (id, job)))
}

impl Program for Shop {
    const NAME: &'static str = SHOP;
    const TABLES: &'static [::program::schema::Table] = &[JOBS.table()];
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Shop: dated_trait, pasted_trait));
    type Op = Put;
    type Query = Orders;
    type Reply = Counter;

    fn execute(ctx: &ExecCtx, put: Put) -> Result<(), Error> {
        let Put::Job(id, job) = put;
        JOBS.put(ctx, &id, &job);
        if let Some(word) = job.over {
            let over = Went::Ended.at(format!("@{SHOP}/{id}"), word);
            subscriptions_trait::announce(ctx, over, None);
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Orders) -> Result<Counter, Error> {
        Ok(match asked {
            Orders::LinkThings(ask) => {
                Counter::LinkThings(store::things::answer(ctx, ask, |path| {
                    let job = job(ctx, path)?;
                    Ok(job.map(|(id, job)| Thing::named(vec![id.to_string()], job.title)))
                })?)
            }
            Orders::LinkStandings(ask) => {
                Counter::LinkStandings(store::standings::answer(ctx, ask, |path| {
                    let stage = job(ctx, path)?.map(|(_, job)| match job.over {
                        Some(word) => Stage::Over {
                            word,
                            tone: Tone::Quiet,
                        },
                        None => Stage::UnderWay,
                    });
                    Ok(stage.map(|stage| Standing { stage, since: 1 }))
                })?)
            }
        })
    }
}

impl HasDates for Shop {
    fn lists(
        _: &QueryCtx,
        _: Option<AccountNumber>,
        _: PageRequest,
    ) -> Result<PageRows<Open<dated_trait::List>>, Error> {
        let list = |path: &str, name: &str| {
            Open::from(dated_trait::List {
                path: vec![path.to_owned()],
                name: name.to_owned(),
                is_somebodys: false,
            })
        };
        Ok(PageRows {
            items: vec![list("jobs", "Jobs"), list("fairs", "Fairs")],
            next: None,
        })
    }

    fn between(
        ctx: &QueryCtx,
        list: Vec<String>,
        _: dated_trait::Days,
        _: Vec<AccountNumber>,
        reader: Option<AccountNumber>,
        _: PageRequest,
    ) -> Result<PageRows<Open<Dated>>, Error> {
        let dated = |id: u64, job: Job| {
            let path = vec![id.to_string()];
            Open::from(Dated::at(path, job.title, job.due, Some(SEOUL.to_owned())))
        };
        let fair = |repeats: &str, title: &str| {
            Open::from(Dated {
                repeats: Some(repeats.to_owned()),
                left_out: vec!["2027-02-09".to_owned()],
                ..Dated::at(
                    vec!["fair".to_owned(), title.to_owned()],
                    title.to_owned(),
                    "2027-02-02".to_owned(),
                    None,
                )
            })
        };
        let items = match list.first().map(String::as_str) {
            Some("jobs") => {
                let jobs = JOBS.all(ctx)?.into_iter();
                let mut jobs: Vec<_> = jobs.map(|(id, job)| dated(id, job)).collect();
                // whoever reads them has one of their own among them
                jobs.extend(reader.map(|reader| {
                    let job = Job {
                        title: format!("For {reader}"),
                        over: None,
                        due: "2027-02-05 18:00".to_owned(),
                    };
                    dated(0, job)
                }));
                // of the job of this number there is no end
                let is_endless = JOBS.get(ctx, &ENDLESS)?.is_some();
                return Ok(PageRows {
                    items: jobs,
                    next: is_endless.then(|| vec![1]),
                });
            }
            _ => vec![
                fair("FREQ=WEEKLY", "Market"),
                fair("FREQ=FORTNIGHTLY", "Auction"),
            ],
        };
        Ok(PageRows { items, next: None })
    }
}

impl pasted_trait::TakesPasted for Shop {
    fn takes(
        ctx: &QueryCtx,
        words: String,
        _: AccountNumber,
    ) -> Result<pasted_trait::Taken, Error> {
        use pasted_trait::Taken;
        Ok(match words.strip_prefix("https://orders.example.org/") {
            None => Taken::No,
            Some("private") => Taken::Not("whoever has it reads all of it".to_owned()),
            Some("jobs") if JOBS.get(ctx, &7)?.is_some() => Taken::Here {
                path: vec!["jobs".to_owned()],
                silent: None,
                lets_go: Some(vec![9]),
            },
            Some(_) => Taken::ByOp(vec![7]),
        })
    }
}

/// The roster, where the shop's program and calendar run.
struct Programs;

impl Program for Programs {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = Asked;
    type Reply = Answered;

    fn query(ctx: &QueryCtx, asked: Asked) -> Result<Answered, Error> {
        let code =
            |of: Vec<u8>| -> Result<BlobId, Error> { blob_id(HashKind::Sha256, CODE_KIND, &of) };
        let shop = code(interface_code::<Shop>())?;
        let own = code(interface_code::<Calendar>())?;
        Ok(match asked {
            Asked::Carries {
                programs, sections, ..
            } => {
                let programs = match programs.is_empty() {
                    true => vec![SHOP.into(), PROGRAM.into()],
                    false => programs,
                };
                mock::carries(programs, |program| {
                    let (code, spoken) = match program == SHOP {
                        true => (shop, spoken::<Shop>()),
                        false => (own, spoken::<Calendar>()),
                    };
                    let code = ctx.blob_get(code)?.body;
                    let mut carried = carried_in(&code, &sections);
                    // what a packed code says of the traits it answers, which no code of a test has
                    let speaks = sections.iter().position(|name| name == SECTION);
                    if let Some(at) = speaks {
                        carried[at] = Section::Read(abi::encode(&spoken));
                    }
                    Some(carried)
                })
            }
            Asked::Program(program) => Answered::Program {
                height: ctx.env().height,
                entry: Some(programs_role::Entry {
                    code: if program == SHOP { shop } else { own },
                    program,
                    params: Vec::new(),
                }),
            },
            Asked::Renames(_) => Answered::Renames(Vec::new()),
            other => panic!("nothing here asks the roster more: {other:?}"),
        })
    }
}

/// The keeper of links, that knows how a link names this network.
struct Links;

impl Program for Links {
    const NAME: &'static str = "links";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Links: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl crosspond_trait::mock::StandIn for Links {}

struct World {
    chain: MockChain,
    mina: AccountNumber,
    jun: AccountNumber,
    sora: AccountNumber,
    /// Two agents of Mina's.
    ada: AccountNumber,
    bo: AccountNumber,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn made(output: Result<Vec<u8>, Error>) -> u64 {
    abi::decode(&output.unwrap()).unwrap()
}

fn world() -> World {
    let roles = MockHost::roles_with(subscriptions_trait::NAME, subscriptions::PROGRAM);
    let roles = MockHost::roles_and(roles, messaging_trait::NAME, ROOMS);
    let roles = MockHost::roles_and(roles, encryption_role::ROLE, Circle::NAME);
    let roles = MockHost::roles_and(roles, notifications_trait::NAME, Notices::NAME);
    let roles = MockHost::roles_and(roles, crosspond_trait::NAME, Links::NAME);
    let filled = roles
        .iter()
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()));
    let mut chain = MockChain::founded(filled.collect());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<Programs>("programs");
    chain.seat::<other_messaging::Board>(ROOMS);
    chain.seat::<Circle>(Circle::NAME);
    chain.seat::<Notices>(Notices::NAME);
    chain.seat::<Links>(Links::NAME);
    chain.seat::<Ear>(Ear::NAME);
    chain.seat::<Shop>(SHOP);
    chain.seat_awaiting::<Calendar>(PROGRAM);
    for code in [interface_code::<Shop>(), interface_code::<Calendar>()] {
        chain.put_blob(CODE_KIND, code).unwrap();
    }
    let person = |key: &[u8], name: &str| {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        made(chain.submit(signed(key), identity::PROGRAM, &create))
    };
    let (mina, jun, sora) = (
        person(MINA, "Mina"),
        person(JUN, "Jun"),
        person(SORA, "Sora"),
    );
    let agent = |name: &str| {
        let create = identity::Op::CreateAgent { name: name.into() };
        made(chain.submit(signed(MINA), identity::PROGRAM, &create))
    };
    let (ada, bo) = (agent("Ada"), agent("Bo"));
    for program in [
        SHOP,
        Ear::NAME,
        PROGRAM,
        ROOMS,
        HARNESS,
        subscriptions::PROGRAM,
        scheduler::PROGRAM,
        identity::PROGRAM,
    ] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    for account in [ada, bo] {
        let script = identity::Script {
            calls: HARNESS.into(),
            config: String::new(),
        };
        let set = identity::Op::SetScript {
            account,
            script: Some(script),
        };
        chain.submit(signed(MINA), identity::PROGRAM, &set).unwrap();
    }
    chain.init(PROGRAM, &()).unwrap();
    chain.at(10, START);
    World {
        chain,
        mina,
        jun,
        sora,
        ada,
        bo,
    }
}

/// An event before it is made: what a test leaves out is as most are.
#[derive(Clone, Default)]
struct Make {
    title: &'static str,
    starts: &'static str,
    ends: Option<&'static str>,
    repeats: Option<&'static str>,
    people: Vec<AccountNumber>,
    work: Vec<(AccountNumber, &'static str)>,
    due: bool,
    with: Option<String>,
    links: Vec<String>,
    after: Vec<EventId>,
}

impl Make {
    fn op(self) -> Op {
        let owned = |text: Option<&str>| text.map(str::to_owned);
        let work = self.work.into_iter().map(|(agent, work)| Does {
            agent,
            work: work.to_owned(),
        });
        Op::Create {
            title: Some(self.title.to_owned()),
            about: None,
            when: When {
                starts: self.starts.to_owned(),
                ends: owned(self.ends),
                zone: Some(SEOUL.to_owned()),
                repeats: owned(self.repeats),
            },
            people: self.people,
            work: work.collect(),
            place: None,
            links: self.links,
            due: self.due,
            with: self.with,
            after: self.after,
            private: false,
            from: None,
        }
    }
}

fn meeting(title: &'static str, starts: &'static str, ends: &'static str) -> Make {
    Make {
        title,
        starts,
        ends: Some(ends),
        ..Make::default()
    }
}

/// The last day of an event that is due then.
fn due(title: &'static str, day: &'static str) -> Make {
    Make {
        title,
        starts: day,
        due: true,
        ..Make::default()
    }
}

fn time(rule: u32, n: u32) -> Time {
    Time { rule, n }
}

/// A job as people link it here.
fn link_to(job: u64) -> String {
    format!("duck://net-11111111/@{SHOP}/{job}")
}

/// The job of the same number at a network that is linked with this one.
fn link_across(job: u64) -> String {
    link_to(job).replace("net-11111111", "harbor-0a0b0c0d")
}

impl World {
    fn submit(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(signed(key), PROGRAM, op)
    }

    fn does(&self, key: &[u8], op: Op) -> Vec<u8> {
        self.submit(key, &op).unwrap()
    }

    fn refuses(&self, key: &[u8], op: Op) -> String {
        self.submit(key, &op).unwrap_err().message
    }

    fn makes(&self, make: Make) -> EventId {
        abi::decode(&self.does(MINA, make.op())).unwrap()
    }

    fn asks<T>(&self, query: Query, read: impl Fn(Reply) -> Option<T>) -> T {
        let reply: Reply = self.chain.query(PROGRAM, &query).unwrap();
        read(reply).expect("the answer to what was asked")
    }

    fn items(&self, of: &[AccountNumber], lists: &[&str], from: &str, to: &str) -> Vec<Item> {
        let mut items = Vec::new();
        let mut after = None;
        loop {
            let days = Query::Days {
                from: from.to_owned(),
                to: to.to_owned(),
                zone: SEOUL.to_owned(),
                of: of.to_vec(),
                lists: lists.iter().map(|list| (*list).to_owned()).collect(),
                page: PageRequest::resume(after, 3),
            };
            let page = self.asks(days, |reply| match reply {
                Reply::Days(page) => Some(page),
                _ => None,
            });
            items.extend(page.items.iter().filter_map(Open::read));
            after = page.next;
            if after.is_none() {
                return items;
            }
        }
    }

    fn days(&self, of: &[AccountNumber], from: &str, to: &str) -> Vec<Shown> {
        let items = self.items(of, &[], from, to).into_iter();
        let events = items.map(|item| match item {
            Item::Event(shown) => shown,
            other => panic!("nobody asked for {other:?}"),
        });
        events.collect()
    }

    /// What stands on the days, each as `title starts`.
    fn lines(&self, of: &[AccountNumber], from: &str, to: &str) -> Vec<String> {
        let days = self.days(of, from, to).into_iter();
        days.map(|shown| format!("{} {}", shown.title, shown.starts))
            .collect()
    }

    fn whole(&self, event: EventId, time: Option<Time>) -> Whole {
        let asked = Query::Whole {
            event,
            time,
            zone: Some(SEOUL.to_owned()),
        };
        let whole = self.asks(asked, |reply| match reply {
            Reply::Whole(whole) => Some(whole),
            _ => None,
        });
        whole.unwrap().read().unwrap()
    }

    fn event(&self, event: EventId) -> Event {
        let event = self.asks(Query::Event { event }, |reply| match reply {
            Reply::Event(event) => Some(event),
            _ => None,
        });
        event.unwrap().read().unwrap()
    }

    fn now(&self) -> u64 {
        self.chain.env(PROGRAM).time
    }

    /// Lets the time come, with what is booked for it.
    fn at(&self, time: u64) {
        for _ in 0..6 {
            let height = self.chain.env(PROGRAM).height + 1;
            self.chain.at(height, time.max(self.now()));
        }
    }

    fn posts(&self) -> Vec<Post> {
        other_messaging::posts(&self.chain, ROOMS)
    }

    /// Whom calendar asked, each with the time it was asked at and the words it was asked in.
    fn asked(&self) -> Vec<(String, String)> {
        let posts = self.posts().into_iter().filter_map(|post| match post.said {
            Posted::Notice { text, .. } => Some((post.at.resource.id, text?)),
            Posted::Blocks(_) => None,
        });
        posts.collect()
    }

    fn job(&self, id: u64, title: &str, over: Option<&str>) {
        let job = Job {
            title: title.to_owned(),
            over: over.map(str::to_owned),
            due: "2027-02-05 18:00".to_owned(),
        };
        self.chain
            .submit(signed(JUN), SHOP, &Put::Job(id, job))
            .unwrap();
    }

    fn moves(&self, event: EventId, time: Time, starts: &str, ends: Option<&str>) {
        self.does(MINA, move_to(event, time, starts, ends));
    }
}

fn move_to(event: EventId, time: Time, starts: &str, ends: Option<&str>) -> Op {
    Op::Move {
        moves: vec![Moved {
            event,
            time,
            starts: starts.to_owned(),
            ends: ends.map(str::to_owned),
            zone: None,
        }],
    }
}

fn names(shown: &[Shown]) -> Vec<(u32, u32)> {
    shown
        .iter()
        .map(|one| (one.time.rule, one.time.n))
        .collect()
}
