//! promises on a MockChain, beside the real task, identity, ownership, scheduler and subscriptions: a
//! shop announces its orders, and what was agreed about them is counted, breaks, opens work that
//! stays until it holds again, and goes to the next who acts where its holder acts no more.
use ::program::roster::{Read, Reply as Roster};
use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, HashKind, MockChain, MockHost, Origin, Program,
    QueryCtx, Roles, Scheme, blob_id, code, interface_code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use ownership_contract::{Op as Owning, Party};
use store::ends::{LinkEnds, WaitEnd};
use store::standings::{LinkStandings, Stage};
use subscriptions_contract::{Announced, Op as Subscribing};
use task_contract::{Op as Tasks, Status, TaskRow};

use crate::state::PROMISES;
use crate::*;

mod kept;
mod lines;
mod worked;

const SHOP: &str = "acme/shop";
const CROSSPOND: &str = "crosspond";
const OWNER: &[u8] = b"owner-key";
const MAKER: &[u8] = b"maker-key";
const MINUTE: u64 = 60 * SECOND;
const START: u64 = 1_800_000_000_000;

#[derive(Debug, BorshSerialize, BorshDeserialize)]
struct Says {
    tail: Vec<String>,
    kind: String,
    closed: bool,
}

/// A program whose orders come and go, which knows nothing of promises.
struct Shop;

impl Program for Shop {
    const NAME: &'static str = SHOP;
    type Op = Says;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, says: Says) -> Result<(), Error> {
        let tail: Vec<&str> = says.tail.iter().map(String::as_str).collect();
        let address = ducklink::path(SHOP, &tail).expect("an address of the shop's");
        let announced = Announced {
            text: format!("{} {}", tail.join(" "), says.kind),
            addresses: vec![address],
            kind: says.kind,
            by: None,
            settles: false,
            asks: false,
            closed: says.closed,
            related: Vec::new(),
            event: Vec::new(),
        };
        let announce = Subscribing::Announce(announced);
        ctx.emit(subscriptions::PROGRAM, &announce, ::program::Reply::None);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

/// What every program runs: promises' own interface, which says what its links end with.
fn code_that_runs() -> Vec<u8> {
    interface_code::<Promises>()
}

const CODE_KIND: &str = "program";

struct Programs;

impl Program for Programs {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = Read;
    type Reply = Roster;

    fn query(ctx: &QueryCtx, asked: Read) -> Result<Roster, Error> {
        let Read::Program(program) = asked;
        let runs = [PROGRAM, SHOP, task_contract::PROGRAM].contains(&program.as_str());
        let code: BlobId = blob_id(HashKind::Sha256, CODE_KIND, &code_that_runs())?;
        let entry = abi::kernel::programs::Entry {
            program,
            code,
            params: Vec::new(),
        };
        Ok(Roster::Program {
            height: ctx.env().height,
            entry: runs.then_some(entry),
        })
    }
}

struct Conversations;

impl Program for Conversations {
    const NAME: &'static str = conversations_contract::PROGRAM;
    type Op = conversations_contract::Op;
    type Query = conversations_contract::Query;
    type Reply = conversations_contract::Reply;

    fn execute(_: &ExecCtx, _: conversations_contract::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(
        _: &QueryCtx,
        asked: conversations_contract::Query,
    ) -> Result<conversations_contract::Reply, Error> {
        use conversations_contract::{Query, Reply};
        Ok(match asked {
            Query::LinkedAt { .. } => Reply::LinkedAt(None),
            Query::PlaceLabel { .. } => Reply::Label(None),
            Query::MessageById { .. } => Reply::Message(None),
            _ => return Err(::program::invalid("this conversations holds no message")),
        })
    }
}

/// Takes every turn task gives an agent.
struct Harness;

impl Program for Harness {
    const NAME: &'static str = harness_contract::PROGRAM;
    type Op = harness_contract::Op;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, _: harness_contract::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Crosspond;

impl Program for Crosspond {
    const NAME: &'static str = CROSSPOND;
    type Op = ();
    type Query = crosspond_contract::Query;
    type Reply = crosspond_contract::Reply;

    fn query(
        _: &QueryCtx,
        _: crosspond_contract::Query,
    ) -> Result<crosspond_contract::Reply, Error> {
        Ok(crosspond_contract::Reply::Home([7; 32]))
    }
}

struct World {
    chain: MockChain,
    /// The one owner of the network.
    owner: AccountNumber,
    /// Two agents an account that owns nothing manages, and a third the owner does.
    ada: AccountNumber,
    bo: AccountNumber,
    cy: AccountNumber,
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

/// The roles a founded network fills: no program lists who may write.
fn roles() -> Roles {
    let roles = MockHost::roles_with(subscriptions_contract::ROLE, subscriptions::PROGRAM);
    let roles = MockHost::roles_and(roles, abi::role::CROSSPOND, CROSSPOND);
    let filled = roles.iter().filter(|(role, _)| *role != abi::role::ACCESS);
    filled
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect()
}

fn world() -> World {
    let mut chain = MockChain::founded(roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<Programs>("programs");
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<Crosspond>(CROSSPOND);
    chain.seat::<Conversations>(conversations_contract::PROGRAM);
    chain.seat::<Harness>(harness_contract::PROGRAM);
    chain.seat::<task::Task>(task_contract::PROGRAM);
    chain.seat::<Shop>(SHOP);
    chain.seat_awaiting::<Promises>(PROGRAM);
    chain.put_blob(CODE_KIND, code_that_runs()).unwrap();
    let person = |key: &[u8], name: &str| {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        made(chain.submit(signed(key), identity::PROGRAM, &create))
    };
    let agent = |key: &[u8], name: &str| {
        let create = identity::Op::CreateAgent { name: name.into() };
        made(chain.submit(signed(key), identity::PROGRAM, &create))
    };
    let owner = person(OWNER, "Owner");
    person(MAKER, "Maker");
    let (ada, bo) = (agent(MAKER, "Ada"), agent(MAKER, "Bo"));
    let cy = agent(OWNER, "Cy");
    let runs = [
        "valset",
        SHOP,
        PROGRAM,
        task_contract::PROGRAM,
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
    chain.init(task_contract::PROGRAM, &()).unwrap();
    chain.init(PROGRAM, &()).unwrap();
    chain.at(10, START);
    World {
        chain,
        owner,
        ada,
        bo,
        cy,
    }
}

fn words(of: &[&str]) -> Vec<String> {
    of.iter().map(|word| (*word).to_owned()).collect()
}

fn sent_within(minutes: u64) -> Measure {
    Measure::InTime {
        at: format!("@{SHOP}/order/*"),
        begins: words(&["paid"]),
        kept: words(&["sent"]),
        broken: words(&["lost"]),
        off: words(&["refunded"]),
        seconds: minutes * 60,
    }
}

impl World {
    /// Two of the last three have to be kept, and Ada takes it up, else Bo, else Cy.
    fn terms(&self, measure: Measure) -> Terms {
        Terms {
            words: "A paid order is sent within 20 minutes".into(),
            why: "It took two hours in May.".into(),
            measure,
            share: Share { kept: 2, of: 3 },
            takers: vec![self.ada, self.bo, self.cy],
        }
    }

    fn submit(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(signed(key), PROGRAM, op)
    }

    fn proposes(&self, terms: Terms, over: Option<PromiseId>) -> PromiseId {
        made(self.submit(MAKER, &Op::Propose { terms, over }))
    }

    fn agrees(&self, promise: PromiseId) {
        self.submit(OWNER, &Op::Agree { promise }).unwrap();
        self.passes(0);
    }

    fn agreed(&self, measure: Measure) -> PromiseId {
        let promise = self.proposes(self.terms(measure), None);
        self.agrees(promise);
        promise
    }

    /// Lets time pass, and all that was booked for it run.
    fn passes(&self, minutes: u64) {
        let env = self.chain.env(PROGRAM);
        for height in 1..=12 {
            let time = env.time + minutes * MINUTE;
            self.chain.at(env.height + height, time);
        }
    }

    fn says(&self, tail: &[&str], kind: &str) {
        let says = Says {
            tail: words(tail),
            kind: kind.into(),
            closed: false,
        };
        self.chain.submit(signed(MAKER), SHOP, &says).unwrap();
        self.passes(0);
    }

    fn order(&self, n: &str, kind: &str) {
        self.says(&["order", n], kind);
    }

    /// Orders that are each paid, and sent in time or 25 minutes after.
    fn orders(&self, numbers: std::ops::Range<u32>, in_time: bool) {
        for n in numbers {
            let n = n.to_string();
            self.order(&n, "paid");
            self.passes(if in_time { 5 } else { 25 });
            self.order(&n, "sent");
        }
    }

    fn promise(&self, promise: PromiseId) -> Promise {
        self.card(promise).promise
    }

    fn card(&self, promise: PromiseId) -> Card {
        match self.chain.query(PROGRAM, &Query::Promise { promise }) {
            Ok(Reply::Promise(Some(card))) => card.read().unwrap(),
            other => panic!("Promise answers a card: {other:?}"),
        }
    }

    fn stands(&self, promise: PromiseId) -> Stands {
        self.promise(promise).stands()
    }

    /// How the last few of a promise went, oldest first.
    fn counted(&self, promise: PromiseId) -> Vec<(String, bool, Came)> {
        let page = PageRequest::first(50);
        let asked = Query::Counted { promise, page };
        let Ok(Reply::Counted(page)) = self.chain.query(PROGRAM, &asked) else {
            panic!("Counted answers what was counted");
        };
        let read = page.items.into_iter().rev().map(|one| one.read().unwrap());
        read.map(|one| (one.address, one.kept, one.came)).collect()
    }

    fn kept(&self, promise: PromiseId) -> Vec<bool> {
        let counted = self.counted(promise).into_iter();
        counted.map(|(_, kept, _)| kept).collect()
    }

    /// What began under a promise and is not over.
    fn waiting(&self, promise: PromiseId) -> Vec<Case> {
        let page = PageRequest::first(10);
        let asked = Query::Waiting { promise, page };
        let Ok(Reply::Waiting(waiting)) = self.chain.query(PROGRAM, &asked) else {
            panic!("Waiting answers cases");
        };
        let cases = waiting.items.iter().map(|case| case.read().unwrap());
        cases.collect()
    }

    fn task(&self, task: TaskId) -> TaskRow {
        let asked = task_contract::Query::Task { task };
        match self.chain.query(task_contract::PROGRAM, &asked) {
            Ok(task_contract::Reply::Task(Some(row))) => row,
            other => panic!("Task answers a row: {other:?}"),
        }
    }

    fn works(&self, promise: PromiseId) -> TaskRow {
        let task = self.promise(promise).task.expect("a task it opened");
        self.task(task)
    }

    fn acts_on_a_task(&self, op: &Tasks) -> Result<(), Error> {
        let acted = self.chain.submit(signed(MAKER), task_contract::PROGRAM, op);
        self.passes(0);
        acted.map(drop)
    }

    fn finishes(&self, task: TaskId, status: Status) -> Result<(), Error> {
        self.acts_on_a_task(&Tasks::SetStatus { task, status })
    }

    fn identity(&self, key: &[u8], op: &identity::Op) {
        self.chain
            .submit(signed(key), identity::PROGRAM, op)
            .unwrap();
        self.passes(0);
    }

    /// Stops an account for the whole network, and each one it manages with it.
    fn the_network_suspends(&self, account: AccountNumber) {
        let suspend = identity::Op::Suspend { account };
        let suspended = self.chain.submit(the_vote(), identity::PROGRAM, &suspend);
        suspended.unwrap();
        self.passes(0);
    }

    fn ends_with(&self, path: &[&str]) -> Option<WaitEnd> {
        let asked = Query::LinkEnds(LinkEnds {
            paths: vec![words(path)],
            page: PageRequest::first(1),
        });
        let Ok(Reply::LinkEnds(ends)) = self.chain.query(PROGRAM, &asked) else {
            panic!("LinkEnds answers ends");
        };
        let (_, end) = ends.items.into_iter().next().unwrap();
        end.map(|end| end.read().unwrap())
    }

    fn stands_as(&self, path: &[&str]) -> Option<Stage> {
        let asked = Query::LinkStandings(LinkStandings {
            paths: vec![words(path)],
            page: PageRequest::first(1),
        });
        let Ok(Reply::LinkStandings(stand)) = self.chain.query(PROGRAM, &asked) else {
            panic!("LinkStandings answers standings");
        };
        let (_, standing) = stand.items.into_iter().next().unwrap();
        standing.map(|standing| standing.stage)
    }
}
