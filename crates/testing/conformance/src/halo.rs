//! The halo role: which lanes there are, whose each computer is, what the network lets a program do on
//! computers, what a computer's owner has run there, and whose calls it takes. A computer lists itself as
//! the halo binary does, by the carrier's acts. [`run`] checks every rule below on programs that stand in
//! for the ones a halo asks.
use std::future::Future;
use std::marker::PhantomData;

use abi::carrier::halo::{Act, Answer, Held, Read};
use abi::carrier::{Runs, WentBack};
use abi::given::{Given, GivenTo};
use abi::open::{Later, Open};
use abi::role::halo::{Approved, ApprovedPlace};
use abi::{AccountNumber, BlobId, carrier, role};
use halo_role::{
    ApprovedCommand, Call, Callers, Capability, Class, Command, Computer, Coordinators, Grants,
    Lane, Node, Op, Opened, Permitted, Placed, PlacementId, Query, Removed, Reply, Slot, Which,
    Working, node_label,
};
use identity_role::mock::{Profiles as _, answer_identity};
use identity_role::{Category, Kind, Profile, Standing};
use program::implements::Implements;
use program::{
    Awaiting, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, code,
};
use store::Map;

use crate::followed::heard_to_change;
use crate::has;

pub trait Fixture {
    type Program: Program;

    /// A network founded with the program at the role `halo` and one that keeps bookings at `scheduler`,
    /// with no computer listed yet.
    fn chain(&self) -> MockChain;
}

pub fn run<F: Fixture>(fixture: &F) {
    a_lane_is_opened_by_the_vote_or_by_the_program_it_is_named_under(fixture);
    a_computer_is_whose_it_asked_once_they_say_so(fixture);
    computers_are_answered_a_page_at_a_time(fixture);
    the_vote_alone_lets_a_program_do_more_and_takes_nothing_from_it(fixture);
    a_program_works_where_the_owner_put_it_for_whom_they_name(fixture);
    more_accounts_are_let_in_beside_whoever_it_answers(fixture);
    what_a_placement_names_is_answered_before_it_is_sent(fixture);
    a_power_more_waits_for_the_owner_of_each_computer_the_program_works_on(fixture);
    a_slot_its_computer_gives_up_ends_with_all_the_owner_let_it_do(fixture);
    a_slot_its_computer_cannot_run_is_not_among_those_that_run(fixture);
    if approves_commands::<F>() {
        a_person_approves_a_command_and_the_computer_reads_it_as_they_signed_it(fixture);
    }
    if has::<halo_role::Contract, F::Program>("reaching") {
        a_command_reaches_the_one_place_its_person_signed(fixture);
    }
    if has::<halo_role::Contract, F::Program>("giving") {
        an_owner_gives_a_program_each_part_of_what_it_does_there(fixture);
    }
    a_computer_taken_out_leaves_nothing_and_whoever_ran_there_hears_of_it(fixture);
    the_rows_a_halo_proves_are_what_the_role_answers(fixture);
    whoever_follows_an_answer_hears_it_change(fixture);
}

fn approves_commands<F: Fixture>() -> bool {
    has::<halo_role::Contract, F::Program>("commands")
}

const START: u64 = 10;
const ADA: u8 = 7;
const BEN: u8 = 8;
const ADAS_AGENT: u8 = 9;
const CLEO: u8 = 10;
const SHED: u8 = 20;
const BARN: u8 = 21;
const LOFT: u8 = 22;

const WORKS: &str = "works";
const IDLE: &str = "idle";
const CODE: BlobId = BlobId::Sha256([9; 32]);

const NODES: Map<Vec<u8>, ()> = Map::new(role::halo::NODES);
const SLOTS: Map<(Vec<u8>, PlacementId), Slot> = Map::new(role::halo::SLOTS);
const GRANTS: Map<String, Grants> = Map::new(role::halo::GRANTS);
const OPTIONAL: Map<String, Vec<Capability>> = Map::new(role::halo::OPTIONAL);
const OWNER_GRANTS: Map<Vec<u8>, Vec<Capability>> = Map::new(role::halo::OWNER_GRANTS);
const APPROVED: Map<(Vec<u8>, String, String), Approved> = Map::new(role::halo::APPROVED);
const APPROVED_PLACES: Map<(Vec<u8>, String, String), Open<ApprovedPlace>> =
    Map::new(role::halo::APPROVED_PLACES);
const GIVEN: Map<(Vec<u8>, String), Open<GivenTo>> = Map::new(role::halo::GIVEN);

fn key(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn halo() -> String {
    MockHost::role(role::HALO)
}

fn by(n: u8) -> Origin {
    Origin::Signed(key(n))
}

fn the_vote() -> Origin {
    Origin::Program(MockHost::role(role::VALIDATORS))
}

fn a_program(name: &str) -> Origin {
    Origin::Program(name.into())
}

fn open(name: &str) -> Op {
    Op::Open {
        name: name.into(),
        cap: Class::Member,
    }
}

fn permit(add: &[Capability], optional: &[Capability]) -> Op {
    Op::Permit {
        program: WORKS.into(),
        add: Grants {
            grants: add.to_vec(),
            targets: Vec::new(),
        },
        optional: optional.to_vec(),
    }
}

fn place(node: u8, does: &[Capability], callers: &[u8]) -> Op {
    let callers = callers.iter().map(|account| (*account).into());
    Op::Place {
        node: key(node),
        program: WORKS.into(),
        does: does.to_vec(),
        callers: Callers::Named(callers.collect()),
    }
}

fn place_within(node: u8, gives: &Given) -> Op {
    Op::PlaceWithin {
        node: key(node),
        program: WORKS.into(),
        gives: Open::of(gives),
        callers: Callers::Named(Vec::new()),
    }
}

fn place_for_everyone(node: u8) -> Op {
    Op::Place {
        node: key(node),
        program: WORKS.into(),
        does: Vec::new(),
        callers: Callers::Everyone,
    }
}

fn approve(command: Command) -> Op {
    Op::ApproveCommand {
        node: key(SHED),
        program: WORKS.into(),
        name: "agy".into(),
        command,
    }
}

fn approve_reaching(reaches: &str) -> Op {
    Op::ApproveCommandThatReaches {
        node: key(SHED),
        program: WORKS.into(),
        name: "agy".into(),
        command: agy(),
        reaches: reaches.into(),
    }
}

fn agy() -> Command {
    Command {
        file: "/home/ada/bin/agy".into(),
        words: vec!["acp".into()],
        parts: None,
        sha256: Some([3; 32]),
        folder: "/home/ada/agy".into(),
        connect: vec![53, 443],
    }
}

fn calling(account: Option<u8>, labels: &[&str]) -> Call {
    Call {
        labels: labels.iter().map(|label| (*label).to_owned()).collect(),
        caller: account.map(AccountNumber::from),
    }
}

/// Every program somebody asks after runs, each with the same code.
struct Roster;

impl Program for Roster {
    const NAME: &'static str = "roster";
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Roster: followed_trait));
    type Op = ();
    type Query = programs_role::Query;
    type Reply = programs_role::Reply;

    fn query(ctx: &QueryCtx, query: programs_role::Query) -> Result<programs_role::Reply, Error> {
        use programs_role::{Entry, Query, Reply};
        match query {
            Query::Changes { .. } => Ok(programs_role::mock::no_changes()),
            Query::Program(program) => Ok(Reply::Program {
                height: ctx.env().height,
                entry: Some(Entry {
                    program,
                    code: CODE,
                    params: Vec::new(),
                }),
            }),
            Query::Renames(_) => Ok(Reply::Renames(Vec::new())),
            other => Err(unasked(&other)),
        }
    }
}

/// Nobody the suite names keeps the chain, and each computer that is taken out is noted.
struct Validators;

impl Program for Validators {
    const NAME: &'static str = "validators";
    type Op = validators_role::Op;
    type Query = validators_role::Query;
    type Reply = validators_role::Reply;

    fn execute(ctx: &ExecCtx, op: validators_role::Op) -> Result<(), Error> {
        match op {
            validators_role::Op::TakenOut { key } => {
                ctx.set(key, Vec::<u8>::new());
                Ok(())
            }
            other => Err(unasked(&other)),
        }
    }

    fn query(_: &QueryCtx, query: validators_role::Query) -> Result<validators_role::Reply, Error> {
        validators_role::mock::Network::of(Vec::new()).answer(query)
    }
}

fn unasked(what: &impl std::fmt::Debug) -> Error {
    let why = format!("no halo needs {what:?} of this role to do what its own is asked");
    Error::new(code::UNSUPPORTED, why)
}

/// A program with work on computers, which keeps each computer it hears takes less of it.
struct Works;

impl Program for Works {
    const NAME: &'static str = WORKS;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Works: placed_trait));
    type Op = ();
    type Query = ();
    type Reply = Vec<Vec<u8>>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Vec<u8>>, Error> {
        Ok(ctx.record("heard")?.unwrap_or_default())
    }
}

impl Awaiting for Works {
    async fn execute(_: Ctx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl placed_trait::Placed for Works {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let mut heard: Vec<Vec<u8>> = ctx.record("heard")?.unwrap_or_default();
            heard.push(node);
            ctx.put("heard", &heard);
            Ok(())
        }
    }
}

struct Network<F> {
    chain: MockChain,
    of: PhantomData<F>,
}

type Page<T> = (Vec<T>, Option<Vec<u8>>);

impl<F: Fixture> Network<F> {
    fn founded(fixture: &F) -> Network<F> {
        let mut chain = fixture.chain();
        chain.seat::<Roster>(MockHost::role(role::PROGRAMS));
        chain.seat::<Validators>(MockHost::role(role::VALIDATORS));
        chain.seat_awaiting::<Works>(WORKS);
        answer_identity(&chain);
        for person in [ADA, BEN, CLEO] {
            chain.hold(key(person), person.into());
        }
        chain.hold(key(ADAS_AGENT), ADAS_AGENT.into());
        chain.profile(Profile {
            number: ADAS_AGENT.into(),
            name: "ada's agent".into(),
            kind: Kind::Program {
                manager: ADA.into(),
                category: Category::Agent,
                standing: Standing::Active,
                script: None,
            },
        });
        for (account, program) in [
            (101, MockHost::role(role::VALIDATORS)),
            (102, halo()),
            (103, WORKS.to_owned()),
        ] {
            chain.register(&program, account);
        }
        chain.at(START, 0);
        Network {
            chain,
            of: PhantomData,
        }
    }

    /// One where ADA has `WORKS` work on `SHED`, for herself alone.
    fn at_work(fixture: &F) -> Network<F> {
        let network = Network::founded(fixture);
        network.does(the_vote(), &permit(&NEEDS, &[]));
        network.owned(SHED, ADA);
        network.does(by(ADA), &place(SHED, &[Capability::Process], &[]));
        network
    }

    fn sends(&self, who: Origin, op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(who, halo(), op)
    }

    #[track_caller]
    fn does(&self, who: Origin, op: &Op) -> Vec<u8> {
        self.sends(who, op)
            .unwrap_or_else(|e| panic!("halo: {op:?}: {e:?}"))
    }

    #[track_caller]
    fn refuses(&self, who: Origin, op: &Op, why: &str) {
        match self.sends(who.clone(), op) {
            Err(refused) => assert_eq!(refused.code, why, "halo: {op:?} by {who:?}: {refused:?}"),
            Ok(_) => panic!("halo: {op:?} by {who:?} is refused as {why}"),
        }
    }

    #[track_caller]
    fn takes_off(&self, who: Origin, op: &Op) -> Vec<PlacementId> {
        let removed: Removed = abi::decode(&self.does(who, op))
            .unwrap_or_else(|e| panic!("halo: {op:?} answers what it took off: {e}"));
        assert!(
            !removed.more,
            "halo: {op:?} takes off the one slot there is at once"
        );
        removed.slots
    }

    #[track_caller]
    fn puts(&self, who: Origin, op: &Op) -> Placed {
        abi::decode(&self.does(who, op))
            .unwrap_or_else(|e| panic!("halo: {op:?} answers where the program stands: {e}"))
    }

    /// What the halo of a computer signs with the computer's key.
    #[track_caller]
    fn signs(&self, node: u8, act: Act) {
        let carried = carrier::Act::Halo(act.clone());
        self.chain
            .carry(&key(node), halo(), carried)
            .unwrap_or_else(|e| panic!("halo: a computer's {act:?}: {e:?}"));
    }

    fn joins(&self, node: u8, asks: u8) {
        let owner = asks.into();
        self.signs(node, Act::Register { owner });
    }

    fn owned(&self, node: u8, owner: u8) {
        self.joins(node, owner);
        self.does(by(owner), &Op::Claim { node: key(node) });
    }

    #[track_caller]
    fn asks(&self, query: &Query) -> Reply {
        self.chain
            .query(&halo(), query)
            .unwrap_or_else(|e| panic!("halo: {query:?}: {e:?}"))
    }

    fn reads(&self, read: Read) -> Answer {
        let env = self.chain.env(halo());
        let asked = carrier::Read::Halo(read.clone());
        match crate::carried::<F::Program>(self.chain.host(&halo()), env, asked) {
            Ok(carrier::Answer::Halo(answer)) => answer,
            other => panic!("halo: a node's {read:?} is answered by the role, not {other:?}"),
        }
    }

    fn rows(&self) -> QueryCtx {
        self.chain.host(&halo()).query(self.chain.env(halo()))
    }

    fn lane(&self, name: &str) -> Option<Lane> {
        match self.asks(&Query::Lane { name: name.into() }) {
            Reply::Lane(lane) => lane,
            other => panic!("halo: Lane answers Lane, not {other:?}"),
        }
    }

    fn node(&self, node: u8) -> Option<Node> {
        match self.asks(&Query::Node { key: key(node) }) {
            Reply::Node(node) => node,
            other => panic!("halo: Node answers Node, not {other:?}"),
        }
    }

    fn page(&self, which: Which, after: Option<Vec<u8>>, limit: u32) -> Page<Computer> {
        let asked = Query::Computers {
            which,
            after,
            limit: Some(limit),
        };
        match self.asks(&asked) {
            Reply::Computers { computers, next } => (read(computers), next),
            other => panic!("halo: Computers answers Computers, not {other:?}"),
        }
    }

    fn computers(&self, which: Which) -> Vec<Computer> {
        self.page(which, None, 100).0
    }

    fn computer(&self, node: u8) -> Option<Computer> {
        let mut listed = self.computers(Which::Keys(vec![key(node)]));
        assert!(listed.len() <= 1, "halo: one key is one computer's");
        listed.pop()
    }

    fn slots(&self, node: Option<u8>, taking: Option<Call>) -> Vec<Working> {
        let asked = Query::Slots {
            program: WORKS.into(),
            node: node.map(key),
            taking,
            after: None,
            limit: None,
        };
        match self.asks(&asked) {
            Reply::Slots { slots, .. } => read(slots),
            other => panic!("halo: Slots answers Slots, not {other:?}"),
        }
    }

    #[track_caller]
    fn slot(&self, node: u8) -> Working {
        let mut slots = self.slots(Some(node), None);
        assert_eq!(slots.len(), 1, "halo: {WORKS} runs once on a computer");
        slots.remove(0)
    }

    fn takes(&self, caller: Option<u8>, labels: &[&str]) -> bool {
        !self.slots(None, Some(calling(caller, labels))).is_empty()
    }

    fn permits(&self, programs: &[&str], node: Option<u8>) -> Vec<Option<Permitted>> {
        let asked = Query::Permits {
            programs: programs.iter().map(|name| (*name).to_owned()).collect(),
            node: node.map(key),
        };
        match self.asks(&asked) {
            Reply::Permits(each) => {
                let each = each.into_iter();
                each.map(|one| one.map(|one| read(vec![one]).remove(0)))
                    .collect()
            }
            other => panic!("halo: Permits answers Permits, not {other:?}"),
        }
    }

    /// What `WORKS` may do on one computer.
    fn stands(&self, node: u8) -> Permitted {
        let stands = self.permits(&[WORKS], Some(node)).remove(0);
        stands.expect("halo: the network lets it run on computers")
    }

    fn commands(&self, node: u8) -> Vec<ApprovedCommand> {
        let asked = Query::Commands {
            node: key(node),
            after: None,
            limit: None,
        };
        match self.asks(&asked) {
            Reply::Commands { commands, .. } => read(commands),
            other => panic!("halo: Commands answers Commands, not {other:?}"),
        }
    }

    /// The computers `WORKS` hears of from now on, once what `change` booked has run.
    fn heard_of(&self, change: impl FnOnce()) -> Vec<Vec<u8>> {
        let heard_by_now = || -> Vec<Vec<u8>> {
            let height = self.chain.env(halo()).height;
            self.chain.at(height + 3, 0);
            let kept = self.chain.query(WORKS, &());
            kept.expect("a program keeps what it hears")
        };
        let before = heard_by_now().len();
        change();
        let mut news = heard_by_now().split_off(before);
        news.dedup();
        news
    }
}

fn read<T: borsh::BorshDeserialize>(each: Vec<Open<T>>) -> Vec<T> {
    let each = each.iter().map(Open::read);
    each.map(|one| one.expect("halo: an answer reads as the role writes it"))
        .collect()
}

/// What `WORKS` needs on a computer: a power over it, and one that speaks to the network alone.
const NEEDS: [Capability; 2] = [Capability::Process, Capability::Submit];

/// `Open` lists a name that is not listed, by the vote or by the program the name is under, served at the
/// class it says from that block on, under an id no other lane has. Anybody else is refused.
pub fn a_lane_is_opened_by_the_vote_or_by_the_program_it_is_named_under<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    assert_eq!(network.lane("chat"), None, "halo: no lane is listed there");
    network.refuses(by(ADA), &open("chat"), code::UNAUTHORIZED);
    network.refuses(a_program(IDLE), &open("works/live"), code::UNAUTHORIZED);
    network.does(the_vote(), &open("chat"));
    network.does(a_program(WORKS), &open("works/live"));
    let opened = ["chat", "works/live"].map(|name| {
        let lane = network.lane(name).expect("halo: an opened lane is listed");
        let as_opened = Lane {
            name: name.into(),
            id: lane.id,
            cap: Class::Member,
            enabled: true,
            pinned: false,
            since: START,
        };
        assert_eq!(lane, as_opened, "halo: a lane is listed as it was opened");
        lane
    });
    assert_ne!(opened[0].id, opened[1].id, "halo: each lane has its own id");
    let again = network.sends(the_vote(), &open("chat"));
    assert!(again.is_err(), "halo: a listed name is not opened twice");
    let Answer::Lanes(served) = network.reads(Read::Lanes) else {
        panic!("halo: a node's Lanes is answered with the lanes");
    };
    assert!(
        opened.iter().all(|lane| served.contains(lane)),
        "halo: a node serves the lanes the role lists, not {served:?}"
    );
}

/// A computer lists itself asking one account, and is nobody's until that account says that it is theirs.
/// It comes to another account the same way.
pub fn a_computer_is_whose_it_asked_once_they_say_so<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    assert_eq!(network.node(SHED), None, "halo: no such computer");
    assert_eq!(
        network.computer(SHED),
        None,
        "halo: an unlisted key is left out"
    );
    network.joins(SHED, ADA);
    let asks = Node {
        key: key(SHED),
        owner: None,
        asks: Some(ADA.into()),
        since: START,
    };
    assert_eq!(network.node(SHED), Some(asks), "halo: a computer asks ADA");
    let listed = network.computer(SHED).expect("halo: it is listed");
    assert_eq!((listed.owner, listed.since), (None, START));
    let claim = Op::Claim { node: key(SHED) };
    network.refuses(by(BEN), &claim, code::UNAUTHORIZED);
    network.does(by(ADA), &claim);
    let owner = || network.computer(SHED).and_then(|listed| listed.owner);
    assert_eq!(
        owner(),
        Some(ADA.into()),
        "halo: it is hers once she says so"
    );
    let of_ada = network.computers(Which::Of(ADA.into()));
    assert_eq!(of_ada.len(), 1, "halo: it is among hers");
    let Answer::Node(Some(told)) = network.reads(Read::Node { key: key(SHED) }) else {
        panic!("halo: a node reads whose a computer is");
    };
    assert_eq!(told.owner, Some(ADA.into()));
    let tells = Open::of(&runs(false));
    network.signs(SHED, Act::Runs(tells.clone()));
    let runs = network.computer(SHED).and_then(|listed| listed.runs);
    assert_eq!(
        runs,
        Some(tells),
        "halo: it runs what its halo says it does"
    );
    let told = network.reads(Read::Runs { key: key(SHED) });
    let Answer::Runs(Some(_)) = told else {
        panic!("halo: a halo reads whether it said what it runs, not {told:?}");
    };
    network.joins(SHED, BEN);
    assert_eq!(
        owner(),
        Some(ADA.into()),
        "halo: asking takes it from nobody"
    );
    network.does(by(BEN), &claim);
    assert_eq!(owner(), Some(BEN.into()));
    assert!(network.computers(Which::Of(ADA.into())).is_empty());
}

/// Whichever computers are asked for, following `next` answers each once in key order, however few a page
/// holds, and the last page has no `next`.
pub fn computers_are_answered_a_page_at_a_time<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    for (node, owner) in [(LOFT, ADA), (SHED, ADA), (BARN, BEN)] {
        network.owned(node, owner);
    }
    let unlisted = 99;
    let named = Which::Keys(vec![key(unlisted), key(LOFT), key(SHED), key(LOFT)]);
    for (which, listed) in [
        (Which::All, vec![SHED, BARN, LOFT]),
        (Which::Of(ADA.into()), vec![SHED, LOFT]),
        (named, vec![SHED, LOFT]),
    ] {
        let listed: Vec<Vec<u8>> = listed.into_iter().map(key).collect();
        for limit in [1, 2, 100] {
            let mut met = Vec::new();
            let mut after = None;
            loop {
                let (page, next) = network.page(which.clone(), after, limit);
                assert!(page.len() <= limit as usize, "halo: a page holds {limit}");
                met.extend(page.into_iter().map(|computer| computer.key));
                let Some(next) = next else { break };
                after = Some(next);
            }
            assert_eq!(met, listed, "halo: {which:?} by pages of {limit}");
        }
    }
}

/// `Permit` is the validators' vote alone. It adds to what a program may do on computers, and what the
/// program may do already stays.
pub fn the_vote_alone_lets_a_program_do_more_and_takes_nothing_from_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let first = permit(&[Capability::Submit], &[Capability::Screen]);
    for who in [by(ADA), a_program(WORKS)] {
        network.refuses(who, &first, code::UNAUTHORIZED);
    }
    assert_eq!(
        network.permits(&[WORKS], None),
        [None],
        "halo: it may run nowhere"
    );
    network.does(the_vote(), &first);
    network.does(the_vote(), &permit(&[Capability::Process], &[]));
    network.does(the_vote(), &permit(&[], &[]));
    let now = Permitted {
        grants: Grants {
            grants: NEEDS.to_vec(),
            targets: Vec::new(),
        },
        optional: vec![Capability::Screen],
        does: Vec::new(),
        placed: false,
        given: Later(None),
    };
    assert_eq!(
        network.permits(&[IDLE, WORKS], None),
        [None, Some(now)],
        "halo: each program asked for, in the order asked"
    );
}

/// A computer's owner puts a program there by one act, with what it does there and the accounts it answers,
/// and nobody else does. It takes the calls that name its computer, of the owner and of whom they named.
pub fn a_program_works_where_the_owner_put_it_for_whom_they_name<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let on_shed = place(SHED, &[Capability::Process], &[ADAS_AGENT]);
    network.owned(SHED, ADA);
    let unasked = network.sends(by(ADA), &on_shed);
    assert!(
        unasked.is_err(),
        "halo: the network lets it run on no computer yet"
    );
    network.does(the_vote(), &permit(&NEEDS, &[]));
    let unnamed = network.sends(by(ADA), &place(SHED, &[], &[]));
    let said = unnamed.expect_err("halo: nothing does there what its placement leaves out");
    assert!(
        said.message.contains(&abi::hex(&key(SHED))),
        "halo: the refusal writes out the placement for that computer: {said:?}"
    );
    for who in [by(BEN), by(ADAS_AGENT), the_vote()] {
        network.refuses(who, &on_shed, code::UNAUTHORIZED);
    }
    assert!(
        network.slots(None, None).is_empty(),
        "halo: it runs nowhere"
    );
    let placed = network.puts(by(ADA), &on_shed);
    let Working { placement, terms } = network.slot(SHED);
    assert_eq!(
        placed.slot, placement.id,
        "halo: a placement names its slot"
    );
    assert!(
        placed.waits_for_vote.is_empty(),
        "halo: the network lets it do all of that"
    );
    assert_eq!(
        (placement.node, placement.program, placement.code),
        (key(SHED), WORKS.to_owned(), CODE),
        "halo: a slot runs the program's live code"
    );
    assert_eq!(placement.grants, NEEDS, "halo: with what it needs");
    assert!(
        terms.callers.is_some(),
        "halo: nobody reads what works for some as open to anyone"
    );
    let at = node_label(&key(SHED));
    assert!(
        terms.labels.contains(&at),
        "halo: whoever calls it by the computer's name finds it"
    );
    for caller in [ADA, ADAS_AGENT] {
        assert!(
            network.takes(Some(caller), &[&at]),
            "halo: it answers its computer's owner and whom they named, {caller} too"
        );
    }
    for caller in [Some(BEN), None] {
        assert!(
            !network.takes(caller, &[&at]),
            "halo: it takes no call of {caller:?}"
        );
    }
    assert!(
        !network.takes(Some(ADA), &[]),
        "halo: work that names no computer goes to none its owner put there for themselves"
    );
    assert!(!network.takes(Some(ADA), &[&node_label(&key(BARN))]));
    assert!(network.slots(Some(BARN), None).is_empty());
}

/// Whoever a later placement names calls the program beside those it answered, under the same id and with all
/// it did before, and everyone in the network does where the owner says so.
pub fn more_accounts_are_let_in_beside_whoever_it_answers<F: Fixture>(fixture: &F) {
    let network = Network::at_work(fixture);
    let id = network.slot(SHED).placement.id;
    let at = node_label(&key(SHED));
    let called_by = |expected: &[u8]| {
        for caller in [ADA, ADAS_AGENT, BEN, CLEO] {
            assert_eq!(
                network.takes(Some(caller), &[&at]),
                expected.contains(&caller),
                "halo: it takes the calls of {expected:?} alone, asked for {caller}"
            );
        }
        let placement = network.slot(SHED).placement;
        assert_eq!(placement.id, id, "halo: under its id");
        assert_eq!(placement.grants, NEEDS, "halo: with all it did");
    };
    network.refuses(by(BEN), &place(SHED, &[], &[BEN]), code::UNAUTHORIZED);
    called_by(&[ADA]);
    let placed = network.puts(by(ADA), &place(SHED, &[], &[BEN]));
    assert_eq!(placed.slot, id, "halo: one that stands keeps its slot");
    called_by(&[ADA, BEN]);
    network.does(by(ADA), &place(SHED, &[], &[CLEO]));
    called_by(&[ADA, BEN, CLEO]);
    network.does(by(ADA), &place_for_everyone(SHED));
    called_by(&[ADA, ADAS_AGENT, BEN, CLEO]);
    assert_eq!(
        network.slot(SHED).terms.callers,
        None,
        "halo: whoever hands out work reads that it answers anyone"
    );
    network.does(by(ADA), &place(SHED, &[], &[BEN]));
    called_by(&[ADA, ADAS_AGENT, BEN, CLEO]);
}

/// `Permits` asked of one computer says what a placement there names, so that whoever writes one for its owner
/// needs no rule of halo's: that placement is taken as it is, and what the program does there is answered from
/// then on. A computer that is not listed has nothing.
pub fn what_a_placement_names_is_answered_before_it_is_sent<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    network.does(the_vote(), &permit(&NEEDS, &[Capability::Http]));
    network.owned(SHED, ADA);
    let nowhere = network.stands(BARN);
    assert_eq!((nowhere.does, nowhere.placed), (Vec::new(), false));
    let before = network.stands(SHED);
    assert!(!before.placed, "halo: nobody put it there yet");
    assert!(
        before.does.contains(&Capability::Process),
        "halo: a placement names what the program needs there: {before:?}"
    );
    network.does(by(ADA), &place(SHED, &before.does, &[]));
    let there = network.stands(SHED);
    assert!(there.placed, "halo: it was put there");
    for power in &before.does {
        assert!(
            there.does.contains(power),
            "halo: it does there what its placement named: {there:?}"
        );
    }
    network.signs(SHED, describe(&[Capability::Submit]));
    assert!(network.slots(None, None).is_empty());
    assert!(
        network.stands(SHED).placed,
        "halo: it stays put on a computer that can't run it now"
    );
}

/// A vote that would hand a program a new power on a computer it works on is refused until that computer's
/// owner put it there with that power, and changes nothing. The owner may do so ahead of the vote.
pub fn a_power_more_waits_for_the_owner_of_each_computer_the_program_works_on<F: Fixture>(
    fixture: &F,
) {
    let network = Network::at_work(fixture);
    let before = network.permits(&[WORKS], None);
    let more = permit(&[Capability::Http], &[]);
    let refused = network.sends(the_vote(), &more);
    let said = refused.expect_err("halo: its owner has not let it do that");
    assert!(
        said.message.contains(&abi::hex(&key(SHED))),
        "halo: the refusal names the computer: {said:?}"
    );
    assert_eq!(network.permits(&[WORKS], None), before);
    let placed = network.puts(by(ADA), &place(SHED, &[Capability::Http], &[]));
    assert_eq!(
        placed.waits_for_vote,
        [Capability::Http],
        "halo: a placement says what of it the vote has yet to let the program do"
    );
    let grants = network.slot(SHED).placement.grants;
    assert_eq!(grants, NEEDS, "halo: it does not do that yet");
    network.does(the_vote(), &more);
    let grants = network.slot(SHED).placement.grants;
    assert!(grants.contains(&Capability::Http), "halo: {grants:?}");
}

/// A computer gives up a slot by its own key. The program hears of it, and all its owner let it do there ends
/// with the slot.
pub fn a_slot_its_computer_gives_up_ends_with_all_the_owner_let_it_do<F: Fixture>(fixture: &F) {
    let network = Network::at_work(fixture);
    let id = network.slot(SHED).placement.id;
    let heard = network.heard_of(|| network.signs(SHED, Act::Unplace { id }));
    assert_eq!(heard, [key(SHED)], "halo: the program hears which computer");
    assert!(
        network.slots(None, None).is_empty(),
        "halo: it runs nowhere"
    );
    assert!(!network.stands(SHED).placed);
    let again = network.sends(by(ADA), &place(SHED, &[], &[]));
    assert!(again.is_err(), "halo: its owner names each power anew");
    let computer = network.computer(SHED).expect("halo: it stays listed");
    assert_eq!(computer.owner, Some(ADA.into()));
}

/// What a computer says of what it runs, and whether it holds each program to its own row.
fn runs(reads_given: bool) -> Runs {
    Runs {
        commit: Some(CODE),
        core: None,
        protocol: 1,
        leaves: Later(None),
        went_back: Later(None::<WentBack>),
        starts_again: Later(true),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(reads_given),
    }
}

fn describe(accepts: &[Capability]) -> Act {
    Act::Describe {
        accepts: accepts.to_vec(),
    }
}

/// `Slots` answers those that run: none whose computer says that it cannot do what the program needs, or
/// that it cannot run the code that is live, and the program hears of it as it stops.
pub fn a_slot_its_computer_cannot_run_is_not_among_those_that_run<F: Fixture>(fixture: &F) {
    let network = Network::at_work(fixture);
    let heard = network.heard_of(|| network.signs(SHED, describe(&[Capability::Submit])));
    assert_eq!(
        heard,
        [key(SHED)],
        "halo: the program hears that it stopped"
    );
    assert!(network.slots(None, None).is_empty());
    network.signs(SHED, describe(&Capability::BY_DEFAULT));
    let id = network.slot(SHED).placement.id;
    let cannot = Act::Unrunnable {
        id,
        code: CODE,
        why: "it needs what this halo has not".into(),
    };
    let heard = network.heard_of(|| network.signs(SHED, cannot));
    assert_eq!(heard, [key(SHED)]);
    assert!(network.slots(Some(SHED), None).is_empty());
}

/// The person who owns a computer approves one command by its name, which stands as they signed it, and the
/// computer reads that in the row core names. A second approval under the name takes the first one's place.
/// One that is another place than it reads as is refused.
pub fn a_person_approves_a_command_and_the_computer_reads_it_as_they_signed_it<F: Fixture>(
    fixture: &F,
) {
    let network = Network::founded(fixture);
    network.does(the_vote(), &permit(&[Capability::Command], &[]));
    network.owned(SHED, ADA);
    network.signs(SHED, describe(&[Capability::Command]));
    for who in [by(BEN), by(ADAS_AGENT), the_vote()] {
        network.refuses(who, &approve(agy()), code::UNAUTHORIZED);
    }
    assert!(
        network.commands(SHED).is_empty(),
        "halo: nobody approved one"
    );
    let elsewhere = Command {
        file: "/home/ada/../ben/bin/agy".into(),
        ..agy()
    };
    network.refuses(by(ADA), &approve(elsewhere), code::INVALID_INPUT);
    network.does(by(ADA), &approve(agy()));
    let approved = |command: &Command, at: u64| ApprovedCommand {
        program: WORKS.into(),
        name: "agy".into(),
        command: command.clone(),
        by: ADA.into(),
        at,
        reaches: Later(None),
    };
    assert_eq!(network.commands(SHED), [approved(&agy(), START)]);
    let named = (key(SHED), WORKS.to_owned(), "agy".to_owned());
    let row = || APPROVED.get(&network.rows(), &named);
    let Command {
        file,
        words,
        parts,
        sha256,
        folder,
        connect,
    } = agy();
    let as_signed = Approved {
        file,
        words,
        parts,
        sha256,
        folder,
        connect,
        by: ADA.into(),
    };
    assert_eq!(
        row().expect("halo: the row reads as core's"),
        Some(as_signed),
        "halo: the computer reads what she signed"
    );
    network.chain.at(START + 1, 0);
    let newer = Command {
        sha256: Some([4; 32]),
        ..agy()
    };
    network.does(by(ADA), &approve(newer.clone()));
    assert_eq!(network.commands(SHED), [approved(&newer, START + 1)]);
    let id = network.puts(by(ADA), &place(SHED, &[], &[])).slot;
    assert_eq!(
        network.commands(SHED),
        [approved(&newer, START + 1)],
        "halo: whoever approved a command let the program have its power"
    );
    network.signs(SHED, Act::Unplace { id });
    assert!(
        network.commands(SHED).is_empty(),
        "halo: a command ends with the slot of its program"
    );
    assert_eq!(row().expect("halo: the row reads as core's"), None);
}

/// The person who owns a computer names the one place on its own network a command reaches, which the computer
/// reads in the row core names. One that reads as another place, or as none, or that no private network gives
/// out, is refused. An approval that names no place leaves none, and the place ends with the slot of its program.
pub fn a_command_reaches_the_one_place_its_person_signed<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    network.does(the_vote(), &permit(&[Capability::Command], &[]));
    network.owned(SHED, ADA);
    network.signs(SHED, describe(&[Capability::Command]));
    let named = (key(SHED), WORKS.to_owned(), "agy".to_owned());
    let row = || {
        let place = APPROVED_PLACES.get(&network.rows(), &named);
        let place = place.expect("halo: the row reads as core's");
        place.map(|place| place.read().expect("halo: the row reads as core's"))
    };
    let nas = ApprovedPlace {
        ip: [192, 168, 1, 9],
        port: 22,
    };
    let said = "192.168.1.9:22";
    for who in [by(BEN), by(ADAS_AGENT), the_vote()] {
        network.refuses(who, &approve_reaching(said), code::UNAUTHORIZED);
    }
    for other in [
        "nas.local:22",
        "192.168.1.9",
        "192.168.1.9:0",
        "192.168.1.9:022",
        "203.0.114.7:22",
        "127.0.0.1:22",
    ] {
        network.refuses(by(ADA), &approve_reaching(other), code::INVALID_INPUT);
    }
    assert_eq!(row(), None);
    network.does(by(ADA), &approve_reaching(said));
    assert_eq!(row(), Some(nas));
    assert_eq!(network.commands(SHED)[0].reaches, Later(Some(said.into())));
    network.does(by(ADA), &approve(agy()));
    assert_eq!(row(), None, "halo: the newer approval names no place");
    assert_eq!(network.commands(SHED)[0].reaches, Later(None));
    network.does(by(ADA), &approve_reaching(said));
    let id = network.puts(by(ADA), &place(SHED, &[], &[])).slot;
    assert_eq!(row(), Some(nas));
    network.signs(SHED, Act::Unplace { id });
    assert_eq!(
        row(),
        None,
        "halo: a place ends with the slot of its program"
    );
}

/// An owner gives a program its powers, the other programs it writes to as that computer and the folders it
/// opens, and the computer reads them in the row core names. It is refused where a part of what the program
/// would do is left out, and a vote that adds a part waits until they gave it.
pub fn an_owner_gives_a_program_each_part_of_what_it_does_there<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let needs = |grants: &[Capability], target: &str| Op::Permit {
        program: WORKS.into(),
        add: Grants {
            grants: grants.to_vec(),
            targets: vec![target.into()],
        },
        optional: Vec::new(),
    };
    network.does(the_vote(), &needs(&NEEDS, "blobs"));
    network.owned(SHED, ADA);
    network.signs(SHED, Act::Runs(Open::of(&runs(true))));
    let there = || {
        let gives = network.stands(SHED).gives();
        gives.expect("halo: it says what an owner gives it there")
    };
    let takes = there();
    assert!(NEEDS.iter().all(|need| takes.has(*need)), "halo: {takes:?}");
    assert_eq!(takes.targets, ["blobs"]);

    let unsigned = Given {
        powers: NEEDS.to_vec(),
        ..Given::default()
    };
    let untold = network.sends(by(ADA), &place_within(SHED, &unsigned));
    let said = untold.expect_err("halo: its owner has not let it write to blobs");
    let names_it = said.message.contains("blobs") && said.message.contains(&abi::hex(&key(SHED)));
    assert!(
        names_it,
        "halo: the refusal says what is left out: {said:?}"
    );
    let builds = Given {
        folders: vec![Opened {
            path: "/srv/builds".into(),
            writable: true,
        }],
        ..takes
    };
    for who in [by(BEN), by(ADAS_AGENT), the_vote()] {
        network.refuses(who, &place_within(SHED, &builds), code::UNAUTHORIZED);
    }
    let slot = network.puts(by(ADA), &place_within(SHED, &builds)).slot;
    assert_eq!(there(), builds);
    let named = (key(SHED), WORKS.to_owned());
    let row = || {
        let row = GIVEN.get(&network.rows(), &named);
        let row = row.expect("halo: the row reads as core's");
        row.map(|row| row.read().expect("halo: the row reads as core's"))
    };
    let kept = |given: &Given| GivenTo {
        slot,
        given: Open::of(given),
    };
    assert_eq!(row(), Some(kept(&builds)));

    let more = needs(&[], "scheduler");
    let refused = network.sends(the_vote(), &more);
    let said = refused.expect_err("halo: its owner has not let it write there");
    assert!(said.message.contains("scheduler"), "halo: {said:?}");
    let scheduler = Given {
        targets: vec!["scheduler".into()],
        ..Given::default()
    };
    network.does(by(ADA), &place_within(SHED, &scheduler));
    network.does(the_vote(), &more);
    let both = Given {
        targets: vec!["blobs".into(), "scheduler".into()],
        ..builds
    };
    assert_eq!((there(), row()), (both.clone(), Some(kept(&both))));
    network.signs(SHED, Act::Unplace { id: slot });
    assert_eq!(row(), None, "halo: it ends with the slot");
}

/// `TakeOut` is its owner's, its own key's or the vote's. Of that computer nothing is left, the validators'
/// program is told, and whoever may run on computers hears of it.
pub fn a_computer_taken_out_leaves_nothing_and_whoever_ran_there_hears_of_it<F: Fixture>(
    fixture: &F,
) {
    let take_out = Op::TakeOut { node: key(SHED) };
    for who in [by(ADA), by(SHED), the_vote()] {
        let network = Network::at_work(fixture);
        for other in [by(BEN), by(BARN)] {
            network.refuses(other, &take_out, code::UNAUTHORIZED);
        }
        let id = network.slot(SHED).placement.id;
        let heard = network.heard_of(|| {
            assert_eq!(network.takes_off(who.clone(), &take_out), [id]);
        });
        assert_eq!(heard, [key(SHED)], "halo: taken out by {who:?}");
        assert_eq!(network.node(SHED), None);
        assert_eq!(network.computer(SHED), None);
        assert!(network.computers(Which::All).is_empty());
        assert!(network.slots(None, None).is_empty());
        if approves_commands::<F>() {
            assert!(network.commands(SHED).is_empty());
        }
        let validators = MockHost::role(role::VALIDATORS);
        let told = network.chain.host(&validators);
        let told = told.query(network.chain.env(validators.clone()));
        assert!(
            told.get(key(SHED)).is_some(),
            "halo: the validators' program is told, by {who:?}"
        );
    }
}

/// A halo proves the rows of what it runs: the slot, what the program needs and may have besides, and what
/// the computer takes. Of them it makes the very grants `Slots` answers, and `Held` names the rows it proves
/// byte for byte.
pub fn the_rows_a_halo_proves_are_what_the_role_answers<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let nobody = || NODES.key(&key(SHED));
    let listed = || network.rows().get(nobody());
    assert_eq!(listed(), None);
    network.does(
        the_vote(),
        &permit(&NEEDS, &[Capability::Workdir, Capability::Screen]),
    );
    network.owned(SHED, ADA);
    assert!(
        listed().is_some(),
        "halo: a halo follows its computer's row"
    );
    let powers = [Capability::Process, Capability::Workdir];
    network.does(by(ADA), &place(SHED, &powers, &[]));
    let placement = network.slot(SHED).placement;
    let rows = network.rows();
    let at = (key(SHED), placement.id);
    let slot = SLOTS.get(&rows, &at).expect("halo: a slot reads as core's");
    let slot = slot.expect("halo: a slot that runs has its row");
    let works = WORKS.to_owned();
    let needs = GRANTS.get(&rows, &works).expect("halo: grants read");
    let needs = needs.expect("halo: a program that runs has its row");
    let besides = OPTIONAL.get(&rows, &works).expect("halo: optional reads");
    let takes = OWNER_GRANTS.get(&rows, &key(SHED));
    let takes = takes.expect("halo: what a computer takes reads");
    let grants = needs.granted(&besides.unwrap_or_default(), &takes.unwrap_or_default());
    assert_eq!(
        slot.placed(CODE, grants),
        placement,
        "halo: what a computer makes of the rows is what the role answers"
    );
    let asked = Read::Held {
        node: key(SHED),
        after: None,
        limit: None,
    };
    let Answer::Held { slots, next } = network.reads(asked) else {
        panic!("halo: Held answers Held");
    };
    let row = |key: Vec<u8>| rows.get(key).expect("halo: the row is there");
    let held = Held {
        id: placement.id,
        slot: Open::carried(row(SLOTS.key(&at))),
        grants: Open::carried(row(GRANTS.key(&works))),
    };
    assert_eq!((slots, next), (vec![held], None));
    network.does(by(ADA), &Op::TakeOut { node: key(SHED) });
    assert_eq!(listed(), None, "halo: its row goes with the computer");
    assert_eq!(network.rows().get(SLOTS.key(&at)), None);
}

/// Code on a computer follows whose the computers are, where a program runs and what was approved: whatever
/// makes such an answer another writes a row it was read from.
pub fn whoever_follows_an_answer_hears_it_change<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let hears = |query: Query, change: &dyn Fn()| {
        let query = abi::decode(&abi::encode(&query)).expect("halo: the role's query is its own");
        let host = network.chain.host(&halo());
        heard_to_change::<F::Program>(host, &network.chain.env(halo()), &query, change);
    };
    let computer = || Query::Computers {
        which: Which::Keys(vec![key(SHED)]),
        after: None,
        limit: None,
    };
    let slots = |node: Option<u8>| Query::Slots {
        program: WORKS.into(),
        node: node.map(key),
        taking: None,
        after: None,
        limit: None,
    };
    hears(computer(), &|| network.joins(SHED, ADA));
    hears(computer(), &|| {
        network.does(by(ADA), &Op::Claim { node: key(SHED) });
    });
    let needs = [NEEDS.as_slice(), &[Capability::Command]].concat();
    network.does(the_vote(), &permit(&needs, &[]));
    let commands = Query::Commands {
        node: key(SHED),
        after: None,
        limit: None,
    };
    if approves_commands::<F>() {
        hears(commands, &|| {
            network.does(by(ADA), &approve(agy()));
        });
    }
    let stands = || Query::Permits {
        programs: vec![WORKS.into()],
        node: Some(key(SHED)),
    };
    hears(slots(None), &|| {
        let powers = [Capability::Process, Capability::Command];
        network.does(by(ADA), &place(SHED, &powers, &[]));
    });
    hears(slots(Some(SHED)), &|| {
        network.does(by(ADA), &place(SHED, &[], &[BEN]));
    });
    let id = network.slot(SHED).placement.id;
    hears(stands(), &|| network.signs(SHED, Act::Unplace { id }));
    hears(slots(Some(SHED)), &|| {
        let powers = [Capability::Process, Capability::Command];
        network.does(by(ADA), &place(SHED, &powers, &[]));
    });
    let Reply::Coordinators(meets) = network.asks(&Query::Coordinators) else {
        panic!("halo: Coordinators answers Coordinators");
    };
    let Answer::Coordinators(read) = network.reads(Read::Coordinators) else {
        panic!("halo: a node reads the coordinators");
    };
    assert_eq!(meets, read, "halo: a node meets where the role says");
    assert_eq!(meets, Coordinators::default(), "halo: none are named yet");
    let Reply::OpensByLink(through) = network.asks(&Query::OpensByLink) else {
        panic!("halo: OpensByLink answers OpensByLink");
    };
    assert!(
        through.is_empty(),
        "halo: its link leads through nobody yet"
    );
}
