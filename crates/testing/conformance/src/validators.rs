//! The validators role: which computers make up a network and sign its blocks, who votes for those that
//! validate, and what their votes decide and send. [`run`] checks every rule below.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;

use abi::kernel::{self, validators as asks};
use abi::version::Version;
use abi::{carrier, role};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_role::mock::Profiles as _;
use identity_role::{Kind, Profile};
use program::implements::Implements;
use program::{
    AccountNumber, Error, ExecCtx, MockChain, MockHost, Origin, Program, ProgramId, QueryCtx, code,
};
use store::{Item, Map};
use subscriptions_trait::{Announced, Place, Subscriptions};
use validators_role::protocol::{Activation, Founding, START, Start, opening};
use validators_role::web::{self, WEB, Web};
use validators_role::{
    ADOPTED_KIND, Adopted, COMPUTERS, Computer, Genesis, Later, Limits, Member, Motion, Op, Open,
    Outcome, PageRequest, PageRows, Query, QueryPolicy, Reply, Role, Runs, Settings, VOTED_KIND,
    VoteCame, VoteEnd, VoteStands, Voted, WebUpdate, WhichComputers, WhichVotes, follows,
};

use crate::carried;

pub trait Fixture {
    type Program: Program;

    /// The program in the role, beside whoever fills scheduler and awaits there. Nothing is founded yet.
    fn chain(&self) -> MockChain;
}

/// Every validators rule, each on a chain of its own.
pub fn run(fixture: &impl Fixture) {
    everybody_reads_what_was_founded(fixture);
    the_network_answers_whom_it_was_founded_to(fixture);
    an_invite_lets_one_computer_in(fixture);
    a_computer_is_answered_as_its_node_tells_of_it(fixture);
    the_computers_are_read_a_page_at_a_time(fixture);
    a_network_holds_no_more_computers_than_its_cap(fixture);
    the_vote_seats_a_computer_and_unseats_it(fixture);
    whoever_goes_by_the_validators_can_follow_a_change_of_them(fixture);
    the_last_validator_stays(fixture);
    halo_alone_says_that_a_computer_is_out(fixture);
    a_vote_stands_until_it_is_taken_back_or_passes(fixture);
    a_vote_for_what_passed_since_opens_nothing(fixture);
    a_person_votes_for_the_validator_that_is_theirs(fixture);
    what_a_vote_sends_comes_as_the_vote_and_its_end_is_told(fixture);
    a_web_app_the_vote_puts_up_is_served_and_told_of(fixture);
}

const EPOCH: u64 = 4;
const CAP: u32 = 4;
const HEEDS: &str = role::EGRESS;
const HEARS: &str = "hears";
const REFUSED: &[u8] = b"no";

/// What the vote sends to, which refuses one op.
struct Heeds;

const HEEDED: Item<Vec<Vec<u8>>> = Item::new("heeded");

impl Program for Heeds {
    const NAME: &'static str = "heeds";
    type Op = Anything;
    type Query = ();
    type Reply = Vec<Vec<u8>>;

    fn execute(ctx: &ExecCtx, Anything(op): Anything) -> Result<(), Error> {
        ctx.env().authority()?;
        if op == REFUSED {
            return Err(program::wrong_state("it stays as it is"));
        }
        let mut heeded = HEEDED.get(ctx)?.unwrap_or_default();
        heeded.push(op);
        HEEDED.put(ctx, &heeded);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Vec<u8>>, Error> {
        Ok(HEEDED.get(ctx)?.unwrap_or_default())
    }
}

/// Whoever fills the subscriptions role: the address, the kind and the event of all that is announced.
struct Hears;

type Heard = (String, String, Vec<u8>);

const HEARD: Item<Vec<Heard>> = Item::new("heard");

impl Program for Hears {
    const NAME: &'static str = HEARS;
    type Op = ();
    type Query = ();
    type Reply = Vec<Heard>;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Hears: subscriptions_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Heard>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl Subscriptions for Hears {
    fn announce(
        ctx: &ExecCtx,
        announced: Announced,
        _: Option<Vec<AccountNumber>>,
    ) -> Result<(), Error> {
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        for address in announced.addresses {
            heard.push((address, announced.kind.clone(), announced.event.clone()));
        }
        HEARD.put(ctx, &heard);
        Ok(())
    }

    fn subscribe(_: &ExecCtx, _: Place, _: subscriptions_trait::Hears) -> Result<(), Error> {
        Ok(())
    }

    fn unsubscribe(_: &ExecCtx, _: Place) -> Result<(), Error> {
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<ProgramId>) -> Result<bool, Error> {
        Ok(true)
    }

    subscriptions_trait::nobody_did_anything!();
}

/// An op of any program, as its bytes.
#[derive(Debug)]
struct Anything(Vec<u8>);

impl BorshSerialize for Anything {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_all(&self.0)
    }
}

impl BorshDeserialize for Anything {
    fn deserialize_reader<R: std::io::Read>(reader: &mut R) -> std::io::Result<Anything> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(Anything(bytes))
    }
}

fn program() -> String {
    MockHost::role(role::VALIDATORS)
}

fn key(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn member(n: u8) -> Member {
    Member {
        key: key(n),
        address: Some(format!("node-{n}")),
        halo: format!("node-{n}.example.org:9100"),
    }
}

fn founding() -> Founding {
    Founding {
        genesis: [7; 32],
        epoch_length: EPOCH,
        version: Version::NEWEST as u64,
    }
}

fn answers(policy: QueryPolicy) -> Motion {
    Motion::Queries { policy }
}

/// A network in the first block of an epoch.
struct Network<P> {
    chain: MockChain,
    joined: RefCell<Vec<u8>>,
    runs: PhantomData<P>,
}

impl<P: Program> Network<P> {
    fn founded(fixture: &impl Fixture<Program = P>, validators: &[u8]) -> Network<P> {
        Network::answering(fixture, validators, QueryPolicy::Signed)
    }

    fn answering(
        fixture: &impl Fixture<Program = P>,
        validators: &[u8],
        queries: QueryPolicy,
    ) -> Network<P> {
        let mut chain = fixture.chain();
        chain.seat::<Heeds>(MockHost::role(HEEDS));
        chain.seat::<Hears>(HEARS);
        chain.give_role(subscriptions_trait::NAME, HEARS);
        for (role, account) in [(role::HALO, 101), (role::PROGRAMS, 102)] {
            chain.register(&MockHost::role(role), account);
        }
        let signs = |_, key: &[u8], _: &[u8], message: &[u8], signature: &[u8]| {
            signature == [key, message].concat()
        };
        chain.host(&program()).borrow_mut().verifier = Some(Box::new(signs));
        let genesis = Genesis {
            validators: validators.iter().rev().map(|n| member(*n)).collect(),
            member_cap: CAP,
            queries,
        };
        let limits = abi::encode(&Some(Limits::default()));
        let settings = BTreeMap::from([(asks::LIMITS.to_owned(), limits)]);
        let founded = chain.init(&program(), &(genesis, founding(), settings));
        founded.unwrap_or_else(|e| panic!("validators: a founding is refused: {e:?}"));
        chain.at(EPOCH, EPOCH);
        Network {
            chain,
            joined: RefCell::default(),
            runs: PhantomData,
        }
    }

    fn height(&self) -> u64 {
        self.chain.env(program()).height
    }

    fn ctx(&self) -> QueryCtx {
        let env = self.chain.env(program());
        self.chain.host(&program()).query(env)
    }

    fn ask(&self, query: Query) -> Reply {
        let answer = self.chain.query(&program(), &query);
        answer.unwrap_or_else(|e| panic!("validators: {query:?} is refused: {e:?}"))
    }

    fn kernel(&self, read: asks::Read) -> asks::Reply {
        let read = kernel::Read::Validators(read);
        let answer = P::kernel_read(&self.ctx(), read);
        abi::decode(&answer.expect("the kernel is answered")).expect("the kernel's own reply")
    }

    fn settings(&self, at_height: Option<u64>) -> Settings {
        match self.ask(Query::Settings { at_height }) {
            Reply::Settings(settings) => settings.read().expect("settings read"),
            other => panic!("validators: Settings answers Settings, not {other:?}"),
        }
    }

    fn page(&self, of: &WhichComputers, page: PageRequest) -> PageRows<Open<Computer>> {
        match self.ask(Query::Computers {
            of: of.clone(),
            page,
        }) {
            Reply::Computers(page) => page,
            other => panic!("validators: Computers answers Computers, not {other:?}"),
        }
    }

    fn computers(&self, of: WhichComputers) -> Vec<Computer> {
        let page = self.page(&of, PageRequest::every());
        assert_eq!(page.next, None, "validators: every computer in one page");
        let read = page.items.iter().map(|row| row.read().expect("a computer"));
        read.collect()
    }

    fn computer(&self, n: u8) -> Option<Computer> {
        let mut found = self.computers(WhichComputers::These(vec![key(n)]));
        assert!(found.len() <= 1, "validators: a key is one computer's");
        found.pop()
    }

    fn keys(&self, of: WhichComputers) -> Vec<Vec<u8>> {
        let computers = self.computers(of).into_iter();
        computers.map(|computer| computer.key).collect()
    }

    /// Whom the kernel seats once the next epoch opens.
    fn comes(&self) -> Vec<Vec<u8>> {
        let mut told = match self.kernel(asks::Read::Validators) {
            asks::Reply::Validators(told) => told,
            other => panic!("validators: the kernel is answered Validators, not {other:?}"),
        };
        told.sort();
        told
    }

    /// Who votes now.
    fn validators(&self) -> Vec<Vec<u8>> {
        let validators = self.keys(WhichComputers::Validators);
        let all = self.computers(WhichComputers::All).into_iter();
        let among_all = all.filter(Computer::validates);
        let among_all: Vec<Vec<u8>> = among_all.map(|computer| computer.key).collect();
        assert_eq!(
            among_all, validators,
            "validators: a validator is one of all"
        );
        validators
    }

    fn validates(&self, n: u8) -> bool {
        self.validators().contains(&key(n))
    }

    /// The next block. The computers that joined say that they follow the network. Those that sign an epoch
    /// are the ones the kernel was told as the one before it closed, stay the same through it, and whoever
    /// goes by them can go by those of the next.
    fn next_block(&self) {
        let signed = self.keys(WhichComputers::Epoch);
        let comes = self.comes();
        let ends = opening(self.height(), EPOCH);
        let next = self.height() + 1;
        self.chain.at(next, next);
        let signs = self.keys(WhichComputers::Epoch);
        match ends == Some(next) {
            true => {
                assert_eq!(
                    signs, comes,
                    "validators: the kernel seats those it is told"
                );
                assert!(
                    follows(&signed, &signs),
                    "validators: nobody who goes by {signed:?} can follow the network to {signs:?}"
                );
            }
            false => assert_eq!(signed, signs, "validators: one epoch, one set of signers"),
        }
        for n in self.joined.borrow().iter() {
            if self.computer(*n).is_some() {
                self.says_it_follows(*n);
            }
        }
    }

    fn goes_on(&self, blocks: u64) {
        for _ in 0..blocks {
            self.next_block();
        }
    }

    fn goes_on_until(&self, what: &str, is_so: impl Fn(&Self) -> bool) {
        for _ in 0..3 * EPOCH {
            if is_so(self) {
                return;
            }
            self.next_block();
        }
        panic!("validators: {what}, some epochs later still");
    }

    fn sends(&self, signer: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        let signed = Origin::Signed(signer.to_vec());
        self.chain.submit(signed, program(), op)
    }

    fn tells(&self, n: u8, act: carrier::valset::Act) -> Result<(), Error> {
        let act = carrier::Act::Valset(act);
        self.chain.carry(&key(n), program(), act).map(drop)
    }

    fn invite(&self, issuer: &[u8], nonce: u8) -> carrier::valset::Invite {
        let grant = carrier::valset::Grant {
            network: self.chain.env(program()).chain_id,
            nonce: [nonce; 16],
            expires: u64::MAX,
        };
        carrier::valset::Invite {
            issuer: issuer.to_vec(),
            signature: [issuer, &grant.preimage()].concat(),
            grant,
        }
    }

    fn enrolls(&self, n: u8, invite: Option<carrier::valset::Invite>) -> Result<(), Error> {
        let Member { address, halo, .. } = member(n);
        let act = carrier::valset::Act::Enroll {
            address,
            halo,
            invite,
        };
        self.tells(n, act)
    }

    fn joins(&self, n: u8) {
        let issuer = self.validators().remove(0);
        let joined = self.enrolls(n, Some(self.invite(&issuer, n)));
        joined.unwrap_or_else(|e| panic!("validators: an invited computer is refused: {e:?}"));
        self.joined.borrow_mut().push(n);
        self.says_it_follows(n);
    }

    fn says_it_follows(&self, n: u8) {
        let runs = Runs {
            commit: None,
            core: None,
            protocol: Version::NEWEST as u64,
            leaves: Later(None),
            went_back: Later(None),
            starts_again: Later(false),
            caught_up: Later(Some(self.height())),
            keeps_logs: Later(false),
            in_app: Later(false),
            reads_given: Later(false),
        };
        let told = self.tells(n, carrier::valset::Act::Runs(Open::of(&runs)));
        told.unwrap_or_else(|e| panic!("validators: what a node says it runs is refused: {e:?}"));
    }

    fn votes(&self, signer: &[u8], motion: &Motion) -> Result<Voted, Error> {
        let voted = self.sends(signer, &Op::Vote(motion.clone()))?;
        Ok(abi::decode(&voted).expect("a vote returns how it stands"))
    }

    /// Every validator votes for it, as many as it takes.
    fn all_vote(&self, motion: &Motion) {
        for voter in self.validators() {
            match self.votes(&voter, motion) {
                Ok(Voted::Counted { .. }) => {}
                Ok(Voted::Enacted) => return,
                Err(e) => panic!("validators: a validator's vote for {motion:?} is refused: {e:?}"),
            }
        }
    }

    fn is_seated(&self, n: u8) {
        self.joins(n);
        self.all_vote(&Motion::Promote { key: key(n) });
        self.goes_on_until("the computer voted in does not validate", |network| {
            network.validates(n)
        });
    }

    fn is_unseated(&self, n: u8) {
        self.all_vote(&Motion::Demote { key: key(n) });
        self.goes_on_until("the computer voted out validates", |network| {
            !network.validates(n)
        });
    }

    fn id(&self, motion: &Motion) -> Vec<u8> {
        self.ctx().sha256(abi::encode(motion)).to_vec()
    }

    fn stand(&self, of: WhichVotes) -> (u64, Vec<VoteStands>) {
        let page = PageRequest::every();
        match self.ask(Query::Votes { of, page }) {
            Reply::Votes { needed, page } => {
                let read = page.items.iter().map(|row| row.read().expect("a vote"));
                (needed, read.collect())
            }
            other => panic!("validators: Votes answers Votes, not {other:?}"),
        }
    }

    fn vote(&self, motion: &Motion) -> Option<VoteStands> {
        let mut found = self.stand(WhichVotes::These(vec![self.id(motion)])).1;
        found.pop()
    }

    fn open(&self) -> Vec<Vec<u8>> {
        let open = self.stand(WhichVotes::Open).1.into_iter();
        open.map(|vote| vote.id).collect()
    }

    fn passed(&self) -> Vec<Vec<u8>> {
        let passed = self.stand(WhichVotes::Passed).1.into_iter();
        passed.map(|vote| vote.id).collect()
    }

    fn outcome(&self, motion: &Motion) -> Option<Outcome> {
        let passed = self.vote(motion)?.passed?;
        Some(passed.decision.outcome)
    }

    fn heard<T: BorshDeserialize>(&self, kind: &str, below: &str) -> Vec<T> {
        let heard: Vec<Heard> = self.chain.query(HEARS, &()).unwrap();
        let there = |heard: &Heard| heard.1 == kind && heard.0.ends_with(below);
        let events = heard.into_iter().filter(there);
        let read = events.map(|(_, _, event)| abi::decode(&event).expect("the role's own event"));
        read.collect()
    }
}

fn code_of<T: std::fmt::Debug>(refused: Result<T, Error>, what: &str) -> String {
    match refused {
        Err(refused) => refused.code,
        Ok(taken) => panic!("validators: {what} is taken: {taken:?}"),
    }
}

/// The kernel, the nodes and everybody else read the network its founding made, and the rows a node reads
/// as they are stored are there.
pub fn everybody_reads_what_was_founded<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    assert_eq!(network.validators(), [key(1), key(2)]);
    assert_eq!(network.keys(WhichComputers::Epoch), [key(1), key(2)]);
    assert_eq!(network.comes(), [key(1), key(2)]);
    let computers = network.computers(WhichComputers::All);
    let as_founded = computers.iter().map(|computer| Member {
        key: computer.key.clone(),
        address: computer.address.clone(),
        halo: computer.halo.clone(),
    });
    let as_founded: Vec<Member> = as_founded.collect();
    assert_eq!(as_founded, [member(1), member(2)]);
    assert!(computers.iter().all(|computer| computer.signs));
    let asks::Reply::Members(members) = network.kernel(asks::Read::Members) else {
        panic!("validators: the kernel is answered Members");
    };
    assert_eq!(
        members, as_founded,
        "validators: the kernel reads the same members"
    );

    let ctx = network.ctx();
    let row = Map::<Vec<u8>, ()>::new(COMPUTERS);
    for n in [1, 2] {
        let row = ctx.get(row.key(&key(n)));
        assert!(row.is_some(), "validators: each computer has its row");
    }
    let row = ctx.get(row.key(&key(3)));
    assert!(
        row.is_none(),
        "validators: a key that is no computer's has none"
    );
    let start = Some(Start::Created(founding()));
    assert_eq!(START.get(&ctx).unwrap(), start);

    let settings = network.settings(None);
    assert_eq!(settings.start, start);
    assert_eq!(settings.limits, Some(Limits::default()));
    let first = Activation {
        version: founding().version,
        from: 0,
    };
    assert_eq!(settings.protocol, Some(first));
    assert_eq!(network.settings(Some(1_000)).protocol, Some(first));
    let asks::Reply::Settings(told) = network.kernel(asks::Read::Settings) else {
        panic!("validators: the kernel is answered Settings");
    };
    let limits = abi::encode(&Some(Limits::default()));
    assert_eq!(told.get(asks::LIMITS), Some(&limits));
}

pub fn the_network_answers_whom_it_was_founded_to<F: Fixture>(fixture: &F) {
    for policy in [QueryPolicy::Signed, QueryPolicy::Open, QueryPolicy::Closed] {
        let network = Network::answering(fixture, &[1], policy);
        assert_eq!(network.settings(None).queries, policy);
    }
}

/// A validator's invite lets one computer in, as a resident, unless it was taken back.
pub fn an_invite_lets_one_computer_in<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    code_of(network.enrolls(3, None), "a computer with no invite");
    let by_nobody = network.invite(&key(9), 1);
    code_of(network.enrolls(3, Some(by_nobody)), "a stranger's invite");
    let invite = network.invite(&key(1), 2);
    network.enrolls(3, Some(invite.clone())).unwrap();
    let joined = network.computer(3).expect("a computer that joined");
    assert_eq!(joined.role, Some(Role::Resident));
    assert!(!joined.signs, "validators: a resident signs no block");
    assert_eq!(network.validators(), [key(1), key(2)]);
    code_of(network.enrolls(4, Some(invite)), "an invite used before");
    let taken_back = network.invite(&key(1), 3);
    let nonce = taken_back.grant.nonce;
    let takes_back = Op::WithdrawInvite { nonce };
    code_of(
        network.sends(&key(3), &takes_back),
        "a resident taking an invite back",
    );
    network.sends(&key(1), &takes_back).unwrap();
    code_of(network.enrolls(4, Some(taken_back)), "an invite taken back");
    assert_eq!(network.computer(4), None);
}

pub fn a_computer_is_answered_as_its_node_tells_of_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    network.joins(3);
    let speaks = vec![carrier::valset::FOUND_BY_LINK.to_owned()];
    let declares = carrier::valset::Act::Declare {
        speaks: speaks.clone(),
    };
    network.tells(3, declares).unwrap();
    let moved = "elsewhere.example.org:9100";
    let moves = |halo: &str| Op::SetHalo { halo: halo.into() };
    network.sends(&key(3), &moves(moved)).unwrap();
    let nowhere = network.sends(&key(3), &moves("127.0.0.1:9100"));
    assert_eq!(code_of(nowhere, "a loopback address"), code::INVALID_INPUT);
    code_of(
        network.sends(&key(9), &moves(moved)),
        "a stranger's address",
    );
    let told = network.computer(3).unwrap();
    assert_eq!((told.speaks, told.halo.as_str()), (speaks, moved));
    let runs = told
        .runs
        .and_then(|runs| runs.read())
        .expect("what it runs");
    assert_eq!(runs.caught_up.0, Some(network.height()));
    network.sends(&key(3), &Op::ClearHalo).unwrap();
    assert_eq!(network.computer(3).unwrap().halo, "");
    let read = carrier::Read::Valset(carrier::valset::Read::HaloCleared);
    let host = network.chain.host(&program());
    let answer = carried::<F::Program>(host, network.chain.env(program()), read);
    let cleared = carrier::valset::Answer::HaloCleared(vec![key(3)]);
    assert_eq!(answer.unwrap(), carrier::Answer::Valset(cleared));
}

/// In key order, each once, a page as long as it was asked for.
pub fn the_computers_are_read_a_page_at_a_time<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    network.joins(3);
    let mut read = Vec::new();
    let mut page = PageRequest::first(2);
    loop {
        let PageRows { items, next } = network.page(&WhichComputers::All, page);
        assert!(
            items.len() <= 2,
            "validators: a page holds at most its limit"
        );
        read.extend(items.iter().map(|row| row.read().unwrap().key));
        let Some(next) = next else { break };
        page = PageRequest::resume(Some(next), 2);
    }
    assert_eq!(read, [key(1), key(2), key(3)]);
    let these = WhichComputers::These(vec![key(3), key(9), key(1)]);
    assert_eq!(network.keys(these), [key(1), key(3)]);
}

pub fn a_network_holds_no_more_computers_than_its_cap<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    network.joins(3);
    network.joins(4);
    let past_it = network.enrolls(5, Some(network.invite(&key(1), 5)));
    code_of(past_it, "a computer past the cap");
    assert_eq!(network.computers(WhichComputers::All).len(), CAP as usize);
}

pub fn the_vote_seats_a_computer_and_unseats_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    let stranger = Motion::Promote { key: key(9) };
    code_of(network.votes(&key(1), &stranger), "a seat for a stranger");
    network.is_seated(3);
    assert_eq!(network.validators(), [key(1), key(2), key(3)]);
    network.goes_on(EPOCH);
    assert!(network.computer(3).unwrap().signs);
    network.is_unseated(1);
    assert_eq!(network.validators(), [key(2), key(3)]);
    assert_eq!(network.computer(1).unwrap().role, Some(Role::Resident));
    network.goes_on(EPOCH);
    assert!(!network.computer(1).unwrap().signs);
}

/// [`Network::next_block`] holds each epoch's signers against those before. Whether a program refuses what
/// would break that or does it later is its own.
pub fn whoever_goes_by_the_validators_can_follow_a_change_of_them<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    network.is_seated(3);
    for leaves in [1, 2] {
        for voter in network.validators() {
            let _ = network.votes(&voter, &Motion::Demote { key: key(leaves) });
        }
    }
    let _ = network.sends(&key(3), &Op::Leave);
    network.goes_on(3 * EPOCH);
    assert!(!network.validators().is_empty());
}

pub fn the_last_validator_stays<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    network.joins(3);
    network.sends(&key(3), &Op::Leave).unwrap();
    assert_eq!(network.computer(3), None);
    network.sends(&key(2), &Op::Leave).unwrap();
    network.goes_on_until("a validator that left validates", |network| {
        !network.validates(2)
    });
    network.goes_on(EPOCH);
    assert_eq!(
        network.computer(2),
        None,
        "validators: it is gone with its epoch"
    );
    let leaves = network.sends(&key(1), &Op::Leave);
    assert_eq!(
        code_of(leaves, "the last validator's leave"),
        code::WRONG_STATE
    );
    code_of(network.sends(&key(9), &Op::Leave), "a stranger's leave");
    assert_eq!(network.validators(), [key(1)]);
}

pub fn halo_alone_says_that_a_computer_is_out<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    network.joins(3);
    let out = Op::TakenOut { key: key(3) };
    let others = [
        Origin::Signed(key(1)),
        Origin::Signed(key(3)),
        Origin::Program(MockHost::role(role::PROGRAMS)),
    ];
    for other in others {
        let taken = network.chain.submit(other, program(), &out);
        let refused = code_of(taken, "a computer taken out by another");
        assert_eq!(refused, code::UNAUTHORIZED);
    }
    let halo = Origin::Program(MockHost::role(role::HALO));
    network.chain.submit(halo, program(), &out).unwrap();
    assert_eq!(network.computer(3), None);
}

pub fn a_vote_stands_until_it_is_taken_back_or_passes<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    network.joins(3);
    let opens = answers(QueryPolicy::Open);
    for other in [3, 9] {
        code_of(network.votes(&key(other), &opens), "a vote of no validator");
    }
    assert_eq!(network.vote(&opens), None);
    let counted = network.votes(&key(1), &opens).unwrap();
    let (needed, open) = network.stand(WhichVotes::Open);
    assert_eq!(counted, Voted::Counted { votes: 1, needed });
    let [stands] = open.as_slice() else {
        panic!("validators: one vote is open, not {open:?}");
    };
    assert_eq!(stands.id, network.id(&opens));
    assert_eq!(
        stands.motion.as_ref().and_then(Open::read),
        Some(opens.clone())
    );
    assert_eq!(stands.voters, [key(1)]);
    assert_eq!(stands.passed, None);
    assert_eq!(network.vote(&opens).as_ref(), Some(stands));

    network.sends(&key(1), &Op::Unvote(opens.clone())).unwrap();
    assert_eq!(network.vote(&opens), None);
    assert_eq!(network.open(), Vec::<Vec<u8>>::new());

    network.all_vote(&opens);
    assert_eq!(network.settings(None).queries, QueryPolicy::Open);
    assert_eq!(network.outcome(&opens), Some(Outcome::Applied));
    let passed = network.vote(&opens).unwrap();
    assert_eq!(passed.voters, Vec::<Vec<u8>>::new());
    assert_eq!(passed.passed.unwrap().decision.height, network.height());
    assert_eq!(network.open(), Vec::<Vec<u8>>::new());
    network.next_block();
    let signs = answers(QueryPolicy::Signed);
    network.all_vote(&signs);
    let last_first = [network.id(&signs), network.id(&opens)];
    assert_eq!(network.passed(), last_first);
}

pub fn a_vote_for_what_passed_since_opens_nothing<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    let since = network.height();
    network.next_block();
    let opens = answers(QueryPolicy::Open);
    network.all_vote(&opens);
    network.all_vote(&answers(QueryPolicy::Signed));
    let late = Op::VoteSince {
        motion: opens.clone(),
        since,
    };
    let voted = network.sends(&key(1), &late).unwrap();
    assert_eq!(abi::decode::<Voted>(&voted).unwrap(), Voted::Enacted);
    assert_eq!(network.open(), Vec::<Vec<u8>>::new());
    assert_eq!(network.settings(None).queries, QueryPolicy::Signed);
    let anew = Op::VoteSince {
        motion: opens.clone(),
        since: network.height(),
    };
    network.sends(&key(1), &anew).unwrap();
    assert_eq!(network.open(), [network.id(&opens)]);
}

/// Who is said to vote for a validator does, from any device of theirs.
pub fn a_person_votes_for_the_validator_that_is_theirs<F: Fixture>(fixture: &F) {
    const ADA: AccountNumber = 7;
    const PHONE: &[u8] = b"ada's phone";
    let network = Network::founded(fixture, &[1, 2]);
    network.chain.profile(Profile {
        number: ADA,
        name: "ada".into(),
        kind: Kind::User,
    });
    network.chain.hold(key(1), ADA);
    network.chain.hold(PHONE, ADA);
    let Reply::Voters(voters) = network.ask(Query::Voters) else {
        panic!("validators: Voters answers Voters");
    };
    let voters = voters.iter().map(|voter| voter.read().expect("a voter"));
    let told = voters.map(|voter| (voter.key, voter.computer, voter.votes));
    let told: Vec<_> = told.collect();
    let hers = (key(1), Some(ADA), Some(ADA));
    assert_eq!(told, [hers, (key(2), None, None)]);
    let opens = answers(QueryPolicy::Open);
    network.votes(PHONE, &opens).unwrap();
    assert_eq!(network.vote(&opens).unwrap().voters, [key(1)]);
}

/// What a role's op of the vote comes to is kept and announced, and the vote stands either way.
pub fn what_a_vote_sends_comes_as_the_vote_and_its_end_is_told<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    let nobody = Motion::Role {
        role: "nobody's".into(),
        op: Vec::new(),
    };
    code_of(
        network.votes(&key(1), &nobody),
        "an op for a role nobody fills",
    );
    let op = |op: &[u8]| Motion::Role {
        role: HEEDS.into(),
        op: op.to_vec(),
    };
    let ended = |motion: &Motion| {
        let below = format!(
            "/{}/{}",
            validators_role::OBJECT,
            abi::hex(&network.id(motion))
        );
        let mut heard = network.heard::<VoteEnd>(VOTED_KIND, &below);
        assert_eq!(
            heard.len(),
            1,
            "validators: the end is told once at {below}"
        );
        heard.remove(0)
    };
    let done = op(b"yes");
    network.all_vote(&done);
    network.goes_on(EPOCH);
    let heeded: Vec<Vec<u8>> = network.chain.query(&MockHost::role(HEEDS), &()).unwrap();
    assert_eq!(heeded, [b"yes"]);
    assert_eq!(network.outcome(&done), Some(Outcome::Applied));
    let end = ended(&done);
    assert_eq!((end.role.as_str(), end.op.as_slice()), (HEEDS, &b"yes"[..]));
    assert_eq!(end.came, VoteCame::Applied);

    let refused = op(REFUSED);
    network.all_vote(&refused);
    network.goes_on(EPOCH);
    let outcome = network.outcome(&refused);
    assert!(
        matches!(&outcome, Some(Outcome::Refused { why, .. }) if why.contains("it stays as it is")),
        "validators: a refused op is kept with why, not {outcome:?}"
    );
    let came = ended(&refused).came;
    assert!(matches!(came, VoteCame::Refused { .. }), "{came:?}");
}

pub fn a_web_app_the_vote_puts_up_is_served_and_told_of<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture, &[1, 2]);
    let archive = network.chain.put_blob(web::KIND, b"app".to_vec()).unwrap();
    network.all_vote(&Motion::WebUpdate(WebUpdate {
        previous: None,
        archive,
    }));
    let served = Web {
        archive,
        before: None,
    };
    assert_eq!(network.settings(None).web, Some(served));
    assert_eq!(WEB.get(&network.ctx()).unwrap(), Some(served));
    network.goes_on(2);
    let heard = network.heard::<Adopted>(ADOPTED_KIND, "/web");
    assert_eq!(heard, [Adopted::Web(served)]);
}
