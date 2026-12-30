//! The access role: who may write under each key of a program that names one, which the kernel asks
//! before an op runs, and which listed programs a reader may not read, which a node asks before it answers
//! them. Lists are set by the role's own ops. [`run`] checks every rule below.
use std::marker::PhantomData;

use abi::carrier;
use abi::carrier::access::{Answer, Read, Readable, Reader};
use access_role::{
    Contract, Letting, Need, Op, Ownership, Party, Query, Resource, Writers, ask, judge_own,
};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{
    AccountNumber, Ask, Error, ExecCtx, MockChain, MockHost, Origin, Principal, Program, ProgramId,
    QueryCtx, code,
};

use crate::{Renamer, carried, env, rename};

pub trait Fixture {
    type Program: Program;

    // the program seated under the access role, with `ADMITTED` and `OTHER` as accounts that act,
    // each by its `key`
    fn chain(&self) -> MockChain;

    // from now on only `ADMITTED` reads `name`
    fn list(&self, chain: &MockChain, name: &str);
}

pub const ADMITTED: AccountNumber = 1;
pub const OTHER: AccountNumber = 2;

const OWNER: AccountNumber = 1;
const THIRD: AccountNumber = 3;
const NOBODY: AccountNumber = 404;
const ITS_OWN: AccountNumber = 100;

const KEEPER: &str = "keeper";
const DOCS: &str = "docs";
const PLAN: &str = "docs/plan";

pub fn key(account: AccountNumber) -> Vec<u8> {
    format!("the key of {account}").into_bytes()
}

pub fn run(fixture: &impl Fixture) {
    a_name_no_list_covers_is_everyones_to_read(fixture);
    a_listed_name_is_unread_by_all_but_those_it_admits(fixture);
    each_listed_name_is_judged_and_a_reader_reads_the_rest(fixture);
    only_the_kernel_has_an_op_checked(fixture);
    a_key_no_list_covers_is_everyones_to_write(fixture);
    an_owner_says_who_writes_a_key(fixture);
    an_owner_lets_some_in_and_takes_some_out(fixture);
    a_list_covers_what_stands_below_its_key(fixture);
    a_deleted_keys_list_goes_with_it(fixture);
    a_program_says_who_writes_its_own_keys(fixture);
    a_program_moves_the_lists_of_its_keys(fixture);
    a_renamed_program_keeps_its_lists(fixture);
    only_a_program_is_judged_by_whose_it_says_a_key_is(fixture);
}

fn program() -> ProgramId {
    MockHost::role(abi::role::ACCESS)
}

#[track_caller]
fn asks<A: Ask<Program = Contract>>(chain: &MockChain, ask: A) -> A::Reply {
    let query: Query = ask.into();
    let answered = chain
        .query(&program(), &query)
        .unwrap_or_else(|e| panic!("access: {query:?}: {e:?}"));
    A::answer(answered).unwrap_or_else(|| panic!("access: {query:?} has its own answer"))
}

fn readable<F: Fixture>(chain: &MockChain, reader: Reader) -> Readable {
    let access = program();
    let read = carrier::Read::Access(Read::Readable {
        reader: reader.clone(),
    });
    let told = match carried::<F::Program>(chain.host(&access), chain.env(access.clone()), read) {
        Ok(carrier::Answer::Access(Answer::Readable(readable))) => readable,
        other => panic!("access: {reader:?} is answered what it may read, not {other:?}"),
    };
    let asked = asks(chain, ask::Readable { reader });
    assert_eq!(
        asked, told,
        "access: a node and whoever asks are told alike"
    );
    told
}

fn everyone() -> [Reader; 6] {
    [
        Reader::Key(key(ADMITTED)),
        Reader::Account(ADMITTED),
        Reader::Key(key(OTHER)),
        Reader::Account(OTHER),
        Reader::Key(b"a key no account holds".to_vec()),
        Reader::Key(Vec::new()),
    ]
}

fn admits(reader: &Reader) -> bool {
    *reader == Reader::Key(key(ADMITTED)) || *reader == Reader::Account(ADMITTED)
}

pub fn a_name_no_list_covers_is_everyones_to_read<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    for reader in everyone() {
        assert!(
            readable::<F>(&chain, reader.clone()).unread.is_empty(),
            "access: with no name listed {reader:?} reads every one"
        );
    }
}

pub fn a_listed_name_is_unread_by_all_but_those_it_admits<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    fixture.list(&chain, "compute");
    for reader in everyone() {
        let read = readable::<F>(&chain, reader.clone());
        let unread: &[&str] = if admits(&reader) { &[] } else { &["compute"] };
        assert_eq!(read.unread, unread, "access: what {reader:?} may not read");
        let account = match &reader {
            Reader::Account(account) => Some(*account),
            Reader::Key(held) => [ADMITTED, OTHER].into_iter().find(|of| key(*of) == *held),
        };
        assert_eq!(
            read.account, account,
            "access: the account {reader:?} acts as, none for a key that holds none"
        );
    }
}

pub fn each_listed_name_is_judged_and_a_reader_reads_the_rest<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    fixture.list(&chain, "compute");
    fixture.list(&chain, "explorer");
    let mut unread = readable::<F>(&chain, Reader::Key(key(OTHER))).unread;
    unread.sort();
    assert_eq!(
        unread,
        ["compute", "explorer"],
        "access: each listed name, no other"
    );
    assert!(
        readable::<F>(&chain, Reader::Key(key(ADMITTED)))
            .unread
            .is_empty()
    );
}

/// A program whose keys are each its maker's.
struct Keeper;

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Does {
    Makes(String),
    Writes(String),
    Deletes(String),
}

fn whose(key: &str) -> String {
    format!("owner of {key}")
}

impl Program for Keeper {
    const NAME: &'static str = KEEPER;
    type Op = Does;
    type Query = (AccountNumber, String);
    type Reply = Option<String>;

    fn execute(ctx: &ExecCtx, op: Does) -> Result<(), Error> {
        match op {
            Does::Makes(key) => ctx.put(whose(&key), &Party::Account(ctx.sender_account()?)),
            Does::Writes(key) => ctx.set(key, b"written".to_vec()),
            Does::Deletes(key) => {
                ctx.delete(whose(&key));
                ctx.delete(key);
            }
        }
        Ok(())
    }

    fn access(_: &QueryCtx, op: &Does) -> Result<Vec<Need>, Error> {
        Ok(match op {
            Does::Makes(_) => Vec::new(),
            Does::Writes(key) => vec![Need::write(key.clone())],
            Does::Deletes(key) => vec![Need::delete(key.clone())],
        })
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
        let owner = ctx.record(whose(key))?;
        Ok(owner.map(Resource::owned).unwrap_or_default())
    }

    fn query(ctx: &QueryCtx, asked: (AccountNumber, String)) -> Result<Option<String>, Error> {
        let (account, key) = asked;
        judge_own(ctx, account, key, |at| Keeper::resource(ctx, at))
    }
}

fn listed(accounts: &[AccountNumber]) -> Ownership {
    Ownership::Listed(accounts.iter().copied().map(Party::Account).collect())
}

fn set(key: &str, list: Option<Ownership>) -> Op {
    Op::SetList {
        program: KEEPER.into(),
        key: key.into(),
        to: Letting::Whole(list),
    }
}

fn amend(key: &str, add: &[AccountNumber], remove: &[AccountNumber]) -> Op {
    let parties = |accounts: &[AccountNumber]| -> Vec<Party> {
        accounts.iter().copied().map(Party::Account).collect()
    };
    let (add, remove) = (parties(add), parties(remove));
    Op::SetList {
        program: KEEPER.into(),
        key: key.into(),
        to: Letting::Amended { add, remove },
    }
}

/// `OWNER` keeps the documents and the plan in them, by a program that may take another name.
struct Network<F> {
    chain: MockChain,
    keeper: ProgramId,
    of: PhantomData<F>,
}

impl<F: Fixture> Network<F> {
    fn founded(fixture: &F) -> Network<F> {
        let mut chain = fixture.chain();
        let programs = MockHost::role(abi::role::PROGRAMS);
        chain.seat::<Renamer>(programs);
        chain.seat::<Keeper>(KEEPER);
        chain.register(KEEPER, ITS_OWN);
        chain.hold(key(THIRD), THIRD);
        let network = Network {
            chain,
            keeper: KEEPER.into(),
            of: PhantomData,
        };
        for made in [DOCS, PLAN] {
            network.does(OWNER, Does::Makes(made.into())).unwrap();
        }
        network
    }

    fn does(&self, by: AccountNumber, does: Does) -> Result<(), Error> {
        let by = Origin::Signed(key(by));
        self.chain.submit(by, self.keeper.clone(), &does).map(drop)
    }

    fn sends(&self, from: Origin, op: &Op) -> Result<(), Error> {
        self.chain.submit(from, program(), op).map(drop)
    }

    #[track_caller]
    fn says(&self, from: Origin, op: Op) {
        self.sends(from.clone(), &op)
            .unwrap_or_else(|e| panic!("access: {op:?} from {from:?}: {e:?}"));
    }

    #[track_caller]
    fn refuses(&self, from: Origin, op: Op, why: &str) {
        let sent = self.sends(from, &op);
        assert!(sent.is_err(), "access: {why}: {op:?}");
    }

    fn owner(&self) -> Origin {
        Origin::Signed(key(OWNER))
    }

    fn writers(&self, key: &str) -> Writers {
        let (program, key) = (self.keeper.clone(), key.to_owned());
        asks(&self.chain, ask::Writers { program, key })
    }

    /// Just those of `who` write the key: as the kernel has it checked, as `JudgeOwn` tells the program
    /// whose key it is, and as `Writers` answers.
    #[track_caller]
    fn lets_write(&self, key: &str, who: &[AccountNumber]) {
        for by in [OWNER, OTHER, THIRD] {
            let written = self.does(by, Does::Writes(key.into()));
            let lets = match who.contains(&by) {
                true => Ok(()),
                false => Err(code::UNAUTHORIZED.into()),
            };
            let written = written.map_err(|e| e.code);
            assert_eq!(written, lets, "access: whether {by} writes {key}");
            let asked = (by, key.to_owned());
            let refusal: Option<String> = self.chain.query(&self.keeper, &asked).unwrap();
            let allowed = self.writers(key).allows(&[Party::Account(by)]);
            assert_eq!(
                (refusal.is_none(), allowed),
                (lets.is_ok(), lets.is_ok()),
                "access: whoever asks is told the same of {by} and {key}: {refusal:?}"
            );
        }
    }
}

pub fn only_the_kernel_has_an_op_checked<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let host = network.chain.host(&program());
    for origin in [network.owner(), Origin::Program(KEEPER.into())] {
        let check = abi::kernel::Ask::Access(abi::kernel::access::Ask::Check {
            program: KEEPER.into(),
            actor: vec![Party::Account(OWNER)],
            needs: vec![Need::delete(DOCS)],
        });
        let sender = Some(Principal::Account(OWNER));
        let from = env(&program(), 1, origin.clone(), sender);
        let checked = host.attempt(|| F::Program::kernel(&host.exec(from), check));
        assert_eq!(
            checked.map_err(|e| e.code),
            Err(code::UNAUTHORIZED.into()),
            "access: a check from {origin:?} is refused"
        );
    }
}

pub fn a_key_no_list_covers_is_everyones_to_write<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    network.lets_write(DOCS, &[OWNER, OTHER, THIRD]);
    assert_eq!(network.writers(DOCS), Writers::Anyone);
}

pub fn an_owner_says_who_writes_a_key<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let other = Origin::Signed(key(OTHER));
    let opens = || set(DOCS, Some(listed(&[OTHER])));
    network.refuses(other, opens(), "nobody lets themselves in");
    let nobody = set(DOCS, Some(listed(&[NOBODY])));
    network.refuses(network.owner(), nobody, "whom a list names is there");
    network.says(network.owner(), opens());
    network.lets_write(DOCS, &[OWNER, OTHER]);
    let says = Writers::Listed {
        at: DOCS.into(),
        owner: Some(Party::Account(OWNER)),
        list: listed(&[OTHER]),
    };
    assert_eq!(network.writers(DOCS), says);
    network.says(network.owner(), set(DOCS, Some(Ownership::Owner)));
    network.lets_write(DOCS, &[OWNER]);
    network.says(network.owner(), set(DOCS, Some(Ownership::Anyone)));
    network.lets_write(DOCS, &[OWNER, OTHER, THIRD]);
    network.says(network.owner(), set(DOCS, None));
    assert_eq!(network.writers(DOCS), Writers::Anyone);
}

pub fn an_owner_lets_some_in_and_takes_some_out<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    network.says(network.owner(), set(DOCS, Some(listed(&[OTHER]))));
    let other = Origin::Signed(key(OTHER));
    let lets_in = amend(DOCS, &[THIRD], &[]);
    network.refuses(
        other,
        lets_in.clone(),
        "whom a list names may write, no more",
    );
    network.says(network.owner(), lets_in);
    network.lets_write(DOCS, &[OWNER, OTHER, THIRD]);
    network.says(network.owner(), amend(DOCS, &[], &[OTHER]));
    network.lets_write(DOCS, &[OWNER, THIRD]);
    network.says(network.owner(), amend(DOCS, &[], &[THIRD]));
    network.lets_write(DOCS, &[OWNER]);
}

pub fn a_list_covers_what_stands_below_its_key<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    network.says(network.owner(), set(DOCS, Some(listed(&[OTHER]))));
    for below in [PLAN, "docs/nobody/made/this"] {
        network.lets_write(below, &[OWNER, OTHER]);
    }
    network.lets_write("docsets", &[OWNER, OTHER, THIRD]);
}

pub fn a_deleted_keys_list_goes_with_it<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    network.says(network.owner(), set(DOCS, Some(Ownership::Owner)));
    let deletes = || Does::Deletes(DOCS.into());
    let refused = network.does(OTHER, deletes()).map_err(|e| e.code);
    assert_eq!(refused, Err(code::UNAUTHORIZED.into()));
    network
        .does(OWNER, deletes())
        .unwrap_or_else(|e| panic!("access: an owner deletes their own: {e:?}"));
    network.does(OTHER, Does::Makes(DOCS.into())).unwrap();
    network.lets_write(DOCS, &[OWNER, OTHER, THIRD]);
}

pub fn a_program_says_who_writes_its_own_keys<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let keeper = Origin::Program(KEEPER.into());
    network.says(keeper, set(DOCS, Some(listed(&[THIRD]))));
    network.lets_write(DOCS, &[OWNER, THIRD]);
    network.chain.register("stranger", ITS_OWN + 1);
    let stranger = Origin::Program("stranger".into());
    let opens = set(DOCS, Some(Ownership::Anyone));
    network.refuses(stranger, opens, "another program has no say in it");
}

pub fn a_program_moves_the_lists_of_its_keys<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    network.says(network.owner(), set(DOCS, Some(listed(&[OTHER]))));
    let moves = || Op::Move {
        program: KEEPER.into(),
        from: DOCS.into(),
        to: "papers".into(),
    };
    network.refuses(network.owner(), moves(), "a program moves its own keys");
    network.says(Origin::Program(KEEPER.into()), moves());
    network.does(OWNER, Does::Makes("papers".into())).unwrap();
    network.lets_write("papers", &[OWNER, OTHER]);
    network.lets_write(DOCS, &[OWNER, OTHER, THIRD]);
}

pub fn a_renamed_program_keeps_its_lists<F: Fixture>(fixture: &F) {
    let mut network = Network::founded(fixture);
    network.says(network.owner(), set(DOCS, Some(listed(&[OTHER]))));
    network.keeper = "somebody/keeper".into();
    rename::<Keeper>(&mut network.chain, KEEPER, &network.keeper, ITS_OWN);
    network.lets_write(DOCS, &[OWNER, OTHER]);
}

pub fn only_a_program_is_judged_by_whose_it_says_a_key_is<F: Fixture>(fixture: &F) {
    let network = Network::founded(fixture);
    let asked: Query = ask::JudgeOwn {
        actor: vec![Party::Account(OTHER)],
        needs: vec![Need::write(DOCS)],
        kept: Vec::new(),
    }
    .into();
    let by = network.owner();
    let answered = network
        .chain
        .query_as::<_, access_role::Reply>(by, &program(), &asked);
    let refused = answered.map(drop).map_err(|e| e.code);
    assert_eq!(refused, Err(code::UNAUTHORIZED.into()));
}
