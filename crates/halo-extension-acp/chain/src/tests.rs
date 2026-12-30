//! acp on a MockChain: whom an agent runs by and where its turns go, a turn from its request to its end,
//! what its command asks of a person, what its computer tells of their plan, and what is left once a turn
//! is taken back or its computer is gone.
use ::program::within::Sealed;
use ::program::{
    Awaiting, Blob, Ctx, Env, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx,
    Scheme, code, interface_code,
};
use abi::BlobId;
use abi::carrier::{self, halo as carried};
use abi::role::halo::Capability;
use abi::role::halo::http::{Head, Method, Response};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::{self as provider, Turns};
use identity::Ownership;
use pending_trait::Delivery;
use store::Item;

use crate::*;

mod adapters;
mod asking;
mod commands;
mod plans;
mod programs;
mod turns;
mod upgrade;

const NODE: [u8; 32] = [7; 32];
const SPARE: [u8; 32] = [8; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const OTHER_KEY: &[u8] = b"other-key";
const HARNESS: &str = "harness";
const CODER: &str = "coder";
const TALK: &str = "room/garden";
const KITCHEN: &str = "room/kitchen";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Fake {
    Call(Option<AccountNumber>, Vec<u8>),
    Heard(Event),
}

const HEARD_AS: u8 = 1;

type Answer = Result<Vec<u8>, Error>;

const ANSWERS: Item<Vec<Answer>> = Item::new("answers");
const HEARD: Item<Vec<Event>> = Item::new("heard");

struct Harness;

impl Program for Harness {
    const NAME: &'static str = HARNESS;
    type Op = Fake;
    type Query = ();
    type Reply = (Vec<Answer>, Vec<Event>);

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        let answers = ANSWERS.get(ctx)?.unwrap_or_default();
        Ok((answers, HEARD.get(ctx)?.unwrap_or_default()))
    }
}

impl Awaiting for Harness {
    async fn execute(ctx: Ctx, fake: Fake) -> Result<(), Error> {
        match fake {
            Fake::Call(agent, op) => {
                let answer = match agent {
                    Some(agent) => ctx.call_raw_as(agent, PROGRAM, op).await,
                    None => ctx.call_raw(PROGRAM, op).await,
                };
                let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
                answers.push(answer);
                ANSWERS.put(&ctx, &answers);
            }
            Fake::Heard(event) => {
                let mut heard = HEARD.get(&ctx)?.unwrap_or_default();
                heard.push(event);
                HEARD.put(&ctx, &heard);
            }
        }
        Ok(())
    }
}

struct Blobs;

impl Program for Blobs {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, _: blob::contract::Query) -> Result<blob::contract::Reply, Error> {
        Ok(blob::contract::Reply::Held(Some(blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: "program".into(),
            since: 0,
        })))
    }
}

struct Links;

impl Program for Links {
    const NAME: &'static str = crosspond_trait::NAME;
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
    owner: AccountNumber,
    other: AccountNumber,
    agent: AccountNumber,
}

fn by(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn the_vote() -> Origin {
    Origin::Program("valset".into())
}

fn identity_op(chain: &MockChain, key: &[u8], op: &identity::Op) -> Vec<u8> {
    chain.submit(by(key), identity::PROGRAM, op).unwrap()
}

fn user(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    abi::decode(&identity_op(chain, key, &create)).unwrap()
}

/// An agent harness runs, which answers whoever manages it alone.
fn agent_of(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let create = identity::Op::CreateAgent { name: name.into() };
    let account = abi::decode(&identity_op(chain, key, &create)).unwrap();
    let script = identity::Script {
        calls: HARNESS.into(),
        config: format!("/{name}.md"),
    };
    let set = identity::Op::SetScript {
        account,
        script: Some(script),
    };
    identity_op(chain, key, &set);
    let ownership = Ownership::Owner;
    let narrowed = identity::Op::SetOwnership { account, ownership };
    identity_op(chain, key, &narrowed);
    account
}

/// Has identity read the ops it carries by the interface of `P`: this chain names one code for every
/// program on it.
fn reads_ops_of<P: Program>(chain: &MockChain)
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<P>(),
    };
    let named_code = programs_contract::mock::ROSTERED;
    let mut identity = chain.host(identity::PROGRAM).borrow_mut();
    identity.blobs.insert(named_code, code);
}

/// What an agent `person` entrusted with `named` ops of this program has sent as them.
fn sends_as(
    chain: &MockChain,
    person: AccountNumber,
    key: &[u8],
    named: &[&str],
) -> impl Fn(Op) -> Result<Vec<u8>, Error> {
    reads_ops_of::<Acp>(chain);
    let helper = agent_of(chain, key, "helper");
    let ops = named.iter().map(|op| identity::NamedOp {
        program: PROGRAM.into(),
        op: (*op).into(),
    });
    let entrusts = identity::Op::Entrust {
        to: identity::Holder::Account(helper),
        managed_by: Some(person),
        ops: ops.collect(),
    };
    identity_op(chain, key, &entrusts);
    move |op| {
        let sent = identity::Op::ActFor {
            account: person,
            program: PROGRAM.into(),
            op: abi::encode(&op),
        };
        chain.submit_acting(HARNESS, helper, identity::PROGRAM, &sent)
    }
}

fn command(file: &str, sha256: Option<[u8; 32]>) -> halo_contract::Command {
    halo_contract::Command {
        file: format!("/home/ada/.local/bin/{file}"),
        words: vec!["acp".into()],
        parts: None,
        sha256,
        folder: "/home/ada/garden".into(),
        connect: vec![53, 443],
    }
}

fn approves(chain: &MockChain, node: [u8; 32], name: &str, sha256: Option<[u8; 32]>) {
    approves_as(chain, OWNER_KEY, node, name, command(name, sha256));
}

fn approves_as(
    chain: &MockChain,
    key: &[u8],
    node: [u8; 32],
    name: &str,
    command: halo_contract::Command,
) {
    let approve = halo::Op::ApproveCommand {
        node: node.to_vec(),
        program: PROGRAM.into(),
        name: name.into(),
        command,
    };
    chain.submit(by(key), halo::PROGRAM, &approve).unwrap();
}

fn takes_back(chain: &MockChain, node: [u8; 32], name: &str) {
    let take_back = halo::Op::TakeBackCommand {
        node: node.to_vec(),
        program: PROGRAM.into(),
        name: name.into(),
    };
    let taken_back = chain.submit(by(OWNER_KEY), halo::PROGRAM, &take_back);
    taken_back.unwrap();
}

/// A computer says what it can do.
fn describes(chain: &MockChain, node: [u8; 32], accepts: Vec<Capability>) {
    let store = chain.host(halo::PROGRAM);
    let env = Env {
        origin: by(&node),
        ..MockHost::env(halo::PROGRAM)
    };
    let act = carrier::Act::Halo(carried::Act::Describe { accepts });
    store
        .attempt(|| halo::Halo::carrier(&store.exec(env), act))
        .unwrap();
}

fn computer(chain: &MockChain, owner_key: &[u8], node: [u8; 32], owner: AccountNumber) {
    let submit = |origin: Origin, op: halo::Op| chain.submit(origin, halo::PROGRAM, &op).unwrap();
    let key = || node.to_vec();
    submit(by(&node), halo::Op::Register { owner });
    submit(by(owner_key), halo::Op::Claim { node: key() });
    describes(chain, node, Capability::ALL.to_vec());
    places_acp(chain, owner_key, node, owner);
}

fn places_acp(chain: &MockChain, owner_key: &[u8], node: [u8; 32], owner: AccountNumber) {
    let submit = |op: halo::Op| chain.submit(by(owner_key), halo::PROGRAM, &op).unwrap();
    let key = || node.to_vec();
    let allow = halo::Op::AllowProgram {
        node: key(),
        program: PROGRAM.into(),
        add: vec![Capability::Command],
        remove: Vec::new(),
    };
    submit(allow);
    let place = halo::Op::PlaceFor {
        node: key(),
        program: PROGRAM.into(),
        callers: Some(vec![owner]),
    };
    submit(place);
}

fn founded(roles: ::program::Roles) -> World {
    let mut chain = MockChain::founded(roles);
    chain.seat_awaiting::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<Blobs>("blobs");
    chain.seat::<programs::Listed>(programs_contract::PROGRAM);
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.seat::<Links>(crosspond_trait::NAME);
    chain.seat_awaiting::<Acp>(PROGRAM);
    chain.seat_awaiting::<Harness>(HARNESS);
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
    let owner = user(&chain, OWNER_KEY, "Ada");
    let other = user(&chain, OTHER_KEY, "Bo");
    for program in [HARNESS, "valset", PROGRAM, approvals::PROGRAM] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    let granted = halo::Op::Grants {
        program: PROGRAM.into(),
        grants: Some(halo::Grants {
            grants: vec![Capability::Command, Capability::Submit],
            targets: Vec::new(),
        }),
    };
    chain.submit(the_vote(), halo::PROGRAM, &granted).unwrap();
    computer(&chain, OWNER_KEY, NODE, owner);
    computer(&chain, OWNER_KEY, SPARE, owner);
    let agent = agent_of(&chain, OWNER_KEY, "Neon");
    World {
        chain,
        owner,
        other,
        agent,
    }
}

fn with_approvals() -> ::program::Roles {
    let links = MockHost::roles_with(crosspond_trait::NAME, crosspond_trait::NAME);
    MockHost::roles_and(links, abi::role::APPROVALS, approvals::PROGRAM)
}

/// Ada, who approved one command on one of her computers, and an agent of hers that asks her before a step.
fn world() -> World {
    let world = founded(with_approvals());
    approves(&world.chain, NODE, CODER, Some([9; 32]));
    world
}

/// The key of a computer, where a request names one.
type Named = Option<Vec<u8>>;

fn delivered() -> Delivery {
    Delivery::Events {
        deliver: vec![HEARD_AS],
    }
}

fn event(id: u64, seq: u64, data: &str) -> Event {
    Event {
        id,
        seq,
        data: data.into(),
    }
}

impl World {
    fn allows_questions(
        &self,
        key: &[u8],
        node: [u8; 32],
        command: &str,
        allowed: bool,
    ) -> Result<(), Error> {
        let allow = Op::AllowQuestions {
            agent: self.agent,
            node: node.to_vec(),
            command: command.into(),
            allowed,
        };
        self.chain.submit(by(key), PROGRAM, &allow).map(drop)
    }

    fn calls(&self, agent: Option<AccountNumber>, op: Sealed) {
        let call = Fake::Call(agent, op.bytes());
        self.chain.submit(by(OWNER_KEY), HARNESS, &call).unwrap();
    }

    fn asks_of(&self, provider: &str, method: Method, target: &str, delivery: Delivery) {
        self.asks_in(TALK, provider, method, target, delivery);
    }

    fn asks_in(
        &self,
        talk: &str,
        provider: &str,
        method: Method,
        target: &str,
        delivery: Delivery,
    ) {
        let request = provider::Request {
            provider: provider.into(),
            talk: Some(talk.into()),
            needs: None,
            head: Head {
                method,
                target: target.into(),
                headers: Vec::new(),
            },
            body: vec![BlobId::Sha256([1; 32])],
            delivery,
        };
        let request = provider::Op::Request(request);
        self.calls(Some(self.agent), Sealed::of::<provider::Op>(&request));
    }

    fn requests(&self, method: Method, target: &str, delivery: Delivery) {
        self.asks_of(PROGRAM, method, target, delivery);
    }

    /// Asks for a turn of an agent whose settings name `provider`, and answers its number.
    fn asks_by(&self, provider: &str) -> u64 {
        self.asks_by_in(provider, TALK)
    }

    fn asks_by_in(&self, provider: &str, talk: &str) -> u64 {
        self.asks_in(talk, provider, Method::Post, model_wire::TURN, delivered());
        let turns = TURNS.all(&self.reads()).unwrap();
        turns.last().expect("a turn is open").0
    }

    /// The computer each open turn is on, and the one it waits for, as whoever asked for them is told.
    fn open_on(&self) -> Vec<(Named, Named)> {
        let asked = provider::Query::OpenRequests {
            asker: HARNESS.into(),
            delivery: delivered(),
            page: PageRequest::first(10),
        };
        let asked = Sealed::of::<provider::Op>(&asked);
        let reply = self.chain.query(PROGRAM, &asked).unwrap();
        let provider::Reply::OpenRequests(open) = reply else {
            panic!("OpenRequests answers requests, not {reply:?}");
        };
        let open = open.items.iter().map(|open| open.read().unwrap());
        open.map(|open| (open.node, open.waits_for.0)).collect()
    }

    fn waits_for_a_computer(&self, id: u64) -> bool {
        halo_queue::waiting(&self.reads(), id).unwrap().is_some()
    }

    fn takes(&self, node: [u8; 32], id: u64) -> Result<(), Error> {
        self.says(node, &Op::Take { id })
    }

    fn a_block_later(&self) {
        let env = self.chain.env(PROGRAM);
        self.chain.at(env.height + 1, env.time);
    }

    /// Asks for a turn, which Ada's computer takes, and answers its number a block later: a computer says
    /// nothing of a turn in the block that handed it over.
    fn asks_for_a_turn(&self) -> u64 {
        let id = self.asks_by(PROGRAM);
        if self.waits_for_a_computer(id) {
            self.takes(NODE, id).unwrap();
        }
        self.a_block_later();
        id
    }

    fn handed(&self, node: [u8; 32]) -> Vec<Handed> {
        let ten = PageRequest::first(10);
        let calls = halo_queue::pending_calls(&self.reads(), &node, &ten).unwrap();
        let handed = calls.items.iter().map(|call| abi::decode(&call.ask));
        handed.collect::<Result<_, _>>().unwrap()
    }

    fn returns(&self, call: &str) {
        let returned = provider::Returned {
            delivery: delivered(),
            call: call.into(),
            result: vec![BlobId::Sha256([2; 32])],
        };
        let returned = provider::Op::Returned(returned);
        self.calls(Some(self.agent), Sealed::of::<provider::Op>(&returned));
    }

    fn goes_on_without(&self, calls: &[&str]) {
        let under_way = provider::UnderWay {
            delivery: delivered(),
            calls: calls.iter().map(|call| (*call).to_owned()).collect(),
        };
        let under_way = provider::Op::UnderWay(under_way);
        self.calls(Some(self.agent), Sealed::of::<provider::Op>(&under_way));
    }

    fn withdraws(&self) {
        let delivery = delivered();
        let withdraw = pending_trait::Op::Withdraw { delivery };
        self.calls(None, Sealed::of::<pending_trait::Op>(&withdraw));
    }

    fn says(&self, node: [u8; 32], op: &Op) -> Result<(), Error> {
        self.chain.submit(by(&node), PROGRAM, op).map(drop)
    }

    fn begins(&self, id: u64) -> Result<(), Error> {
        self.begins_on(NODE, id)
    }

    fn begins_on(&self, node: [u8; 32], id: u64) -> Result<(), Error> {
        let talk = Talk {
            name: TALK.into(),
            session: "s-1".into(),
        };
        self.says(node, &Op::Began { id, talk })
    }

    /// A turn that has begun, by its number.
    fn begun(&self) -> u64 {
        let id = self.asks_for_a_turn();
        self.begins(id).unwrap();
        id
    }

    fn ends(&self, id: u64, forgets: Option<&str>) -> Result<(), Error> {
        self.ends_on(NODE, id, forgets)
    }

    fn ends_on(&self, node: [u8; 32], id: u64, forgets: Option<&str>) -> Result<(), Error> {
        let answer = Response {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
        };
        let end = Op::End {
            id,
            last: vec![event(id, 1, "over")],
            events: 2,
            answer: abi::encode(&answer),
            forgets: forgets.map(str::to_owned),
        };
        self.says(node, &end)
    }

    fn reads(&self) -> QueryCtx {
        self.chain.host(PROGRAM).query(self.chain.env(PROGRAM))
    }

    fn knows(&self, provider: &str, talk: &str) -> bool {
        let asked = provider::Query::Turns {
            provider: provider.into(),
            agent: self.agent,
            talk: talk.into(),
        };
        let asked = Sealed::of::<provider::Op>(&asked);
        let reply = self.chain.query(PROGRAM, &asked).unwrap();
        let provider::Reply::Turns(Turns::Whole { knows_the_talk }) = reply else {
            panic!("its turns are whole, not {reply:?}");
        };
        knows_the_talk
    }

    fn answers(&self) -> Vec<Answer> {
        let (answers, _): (Vec<Answer>, Vec<Event>) = self.chain.query(HARNESS, &()).unwrap();
        answers
    }

    fn heard(&self) -> Vec<Event> {
        let (_, heard): (Vec<Answer>, Vec<Event>) = self.chain.query(HARNESS, &()).unwrap();
        heard
    }

    fn refused(&self) -> Error {
        let last = self.answers().pop().expect("something was asked");
        last.expect_err("the last ask is refused")
    }

    fn stage(&self, id: u64) -> Option<Stage> {
        let turn = TURNS.get(&self.reads(), &id).unwrap();
        turn.map(|turn| turn.stage)
    }

    /// Has done as Ada what her agent asks of her, on approvals' word.
    fn done_as_agreed(&self, program: &str, op: Vec<u8>) -> Result<(), Error> {
        let whole = identity::WholeOp {
            program: program.into(),
            op,
        };
        let done = identity::Op::DoAgreed {
            account: self.owner,
            by: self.agent,
            ops: vec![whole],
        };
        let approvals = Origin::Program(approvals::PROGRAM.into());
        let done = self.chain.submit(approvals, identity::PROGRAM, &done);
        done.map(drop)
    }

    fn waiting_for_ada(&self) -> Vec<approvals_contract::Approval> {
        let asked = approvals_contract::Query::Waiting {
            signer: self.owner,
            page: PageRequest::first(10),
        };
        let reply = self.chain.query(approvals::PROGRAM, &asked).unwrap();
        let approvals_contract::Reply::Approvals(page) = reply else {
            panic!("Waiting answers requests, not {reply:?}");
        };
        page.items
    }
}
