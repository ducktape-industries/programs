//! What a request asks, judged as it is asked: bytes that are no op of the program they go to, a role
//! nothing fills, a vote around a vote, a program that runs nowhere and a signer nobody signs for are
//! refused to whoever asked; a program whose code says no schema has its bytes kept as they came.
use std::cell::RefCell;

use ::program::roster::{Carried, Read, Reply as Row};
use ::program::schema::{SECTION, interface};
use ::program::section::{CUSTOM, MODULE};
use ::program::{BlobId, Error, MockChain, MockHost, Program, QueryCtx, carried_in, code};
use abi::kernel::programs::Entry;
use identity_role::mock::Profiles as _;
use identity_role::{Category, Kind, Profile, Standing};
use validators_role::Motion;

use super::{
    ASKER, COMPUTER, ORTHORY, PROBE, PROGRAM, TASK, chain, choice, from_probe, key, signed,
    waiting_for,
};
use crate::{AccountNumber, Approvals, Op, ProgramOp, Target};

const MUTE: &str = "mute";
const EGRESS: &str = "ducktape-industries/egress";
const VALSET: &str = "valset";

thread_local! {
    static RUNS: RefCell<Vec<(&'static str, BlobId)>> = const { RefCell::new(Vec::new()) };
}

struct Roster;

impl Program for Roster {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = Read;
    type Reply = Row;

    fn query(ctx: &QueryCtx, asked: Read) -> Result<Row, Error> {
        let runs = |asked: &str| {
            RUNS.with_borrow(|runs| runs.iter().find(|(name, _)| *name == asked).copied())
        };
        Ok(match asked {
            Read::Program(asked) => Row::Program {
                height: ctx.env().height,
                entry: runs(&asked).map(|(name, code)| Entry {
                    program: name.into(),
                    code,
                    params: Vec::new(),
                }),
            },
            Read::Carries {
                programs, sections, ..
            } => {
                let items = programs.into_iter().filter_map(|program| {
                    let (_, code) = runs(&program)?;
                    let sections = carried_in(&ctx.blob_get(code)?.body, &sections);
                    Some(Carried { program, sections })
                });
                Row::Carries {
                    items: items.collect(),
                    next: None,
                }
            }
            Read::Renames(_) => Row::Renames(Vec::new()),
        })
    }
}

fn leb(mut value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while value > 0x7f {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

fn coded() -> Vec<u8> {
    let schema = borsh::to_vec(&interface::<Approvals>()).unwrap();
    let body = [leb(SECTION.len()), SECTION.into(), schema].concat();
    [MODULE.to_vec(), vec![CUSTOM], leb(body.len()), body].concat()
}

fn network() -> MockChain {
    let mut chain = chain();
    chain.seat::<Roster>(&MockHost::role(abi::role::PROGRAMS));
    let said = chain.put_blob("program", coded()).unwrap();
    let mute = chain.put_blob("program", MODULE.to_vec()).unwrap();
    RUNS.set(vec![
        ("probe", said),
        (MUTE, mute),
        (EGRESS, said),
        (VALSET, mute),
    ]);
    chain
}

fn asked_of(chain: &MockChain, target: Target, signer: AccountNumber) -> Result<Vec<u8>, Error> {
    asked_all(chain, target, vec![signer])
}

fn asked_all(
    chain: &MockChain,
    target: Target,
    signers: Vec<AccountNumber>,
) -> Result<Vec<u8>, Error> {
    let asked = Op::AskFrom {
        target,
        why: "let tech write a file".into(),
        signers,
        from: TASK.into(),
    };
    chain.submit(signed(ASKER), PROGRAM, &asked)
}

fn refused(chain: &MockChain, target: Target, signer: AccountNumber) -> String {
    let refused = asked_of(chain, target, signer).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(waiting_for(chain, ORTHORY).is_empty());
    refused.message
}

fn op_of(program: &str, payload: Vec<u8>) -> Target {
    Target::Op {
        program: program.into(),
        payload,
    }
}

fn vote(role: &str, op: Vec<u8>) -> Target {
    Target::Vote {
        role: role.into(),
        op,
    }
}

fn withdraw() -> Vec<u8> {
    abi::encode(&Op::Withdraw { n: 7 })
}

#[test]
fn bytes_that_are_no_op_of_their_program_are_refused_saying_what_did_not_read() {
    let chain = network();
    let json = br#"{"withdraw":{"n":7}}"#.to_vec();
    let said = refused(&chain, op_of("probe", json), ORTHORY);
    assert!(said.starts_with("payload is no op of probe: "), "{said}");
    assert!(said.contains("takes probe's op here as JSON"), "{said}");
    let several = [withdraw(), vec![250]].map(|payload| ProgramOp {
        program: "probe".into(),
        payload,
    });
    let said = refused(&chain, Target::Ops(several.into()), ORTHORY);
    let named = "the payload of op 2 is no op of probe: at op: no variant has tag 250";
    assert!(said.starts_with(named), "{said}");
    asked_of(&chain, op_of("probe", withdraw()), ORTHORY).unwrap();
    assert_eq!(waiting_for(&chain, ORTHORY).len(), 1);
}

#[test]
fn a_votes_op_reads_as_one_of_the_program_that_fills_its_role() {
    let chain = network();
    let said = refused(&chain, vote("programs Owner", withdraw()), ORTHORY);
    let named = "no program fills a role \"programs Owner\"";
    assert!(said.starts_with(named), "{said}");
    assert!(
        said.contains("egress by ducktape-industries/egress"),
        "{said}"
    );
    let own = "is no role's op: ask it with valset's own Propose, which asks everyone who casts a vote at once. \
               The validators' votes are cast here by account 15";
    assert!(said.contains(own), "{said}");
    let said = refused(&chain, vote("egress", vec![250]), ORTHORY);
    let named = "the role egress is filled by ducktape-industries/egress, and the vote's op is no op of ducktape-industries/egress: ";
    assert!(said.starts_with(named), "{said}");
    asked_of(&chain, vote("egress", withdraw()), ORTHORY).unwrap();
    assert_eq!(waiting_for(&chain, ORTHORY).len(), 1);
}

#[test]
fn a_vote_around_a_vote_is_refused_saying_what_to_ask() {
    let chain = network();
    let motion = Motion::Role {
        role: "egress".into(),
        op: withdraw(),
    };
    let around = abi::encode(&validators_role::Op::Vote(motion));
    let said = refused(&chain, vote(abi::role::VALIDATORS, around), ORTHORY);
    let inner =
        "role is the one that program fills and op is its op as it stands, with no Vote around it";
    assert!(said.contains(inner), "{said}");
    assert!(
        said.contains("egress by ducktape-industries/egress"),
        "{said}"
    );
    assert!(said.contains("ask it with valset's own Propose"), "{said}");
}

#[test]
fn a_vote_asked_as_valsets_own_op_holds_an_op_of_the_program_its_role_names() {
    let chain = network();
    let asked = |role: &str, op| {
        let motion = Motion::Role {
            role: role.into(),
            op,
        };
        op_of(VALSET, abi::encode(&validators_role::Op::Vote(motion)))
    };
    let said = refused(&chain, asked(abi::role::VALIDATORS, withdraw()), ORTHORY);
    assert!(said.starts_with("a vote is no role's op"), "{said}");
    let said = refused(&chain, asked("egress", vec![250]), ORTHORY);
    let named = "the vote's op is no op of ducktape-industries/egress: ";
    assert!(said.contains(named), "{said}");
    asked_of(&chain, asked("egress", withdraw()), ORTHORY).unwrap();
    assert_eq!(waiting_for(&chain, ORTHORY).len(), 1);
}

#[test]
fn a_vote_is_asked_of_who_casts_one() {
    let chain = network();
    let votes = "The validators' votes are cast here by account 15, account 18, account 99";
    let said = refused(&chain, vote("egress", withdraw()), ASKER);
    let voteless =
        "no vote of the validators is cast by account 21, so nothing would come of asking there";
    assert_eq!(said, format!("{voteless}. {votes}"));
    let beside = asked_all(&chain, vote("egress", withdraw()), vec![ORTHORY, ASKER]);
    assert_eq!(beside.unwrap_err().message, said);
    let nobody = asked_all(&chain, vote("egress", withdraw()), Vec::new()).unwrap_err();
    let none = "a vote's signers are who casts it, and this names none";
    assert_eq!(nobody.message, format!("{none}. {votes}"));
}

#[test]
fn a_program_that_runs_nowhere_is_refused_and_one_that_says_no_schema_keeps_its_bytes() {
    let chain = network();
    let said = refused(&chain, op_of("Gone", withdraw()), ORTHORY);
    assert!(said.starts_with("no program named Gone runs"), "{said}");
    asked_of(&chain, op_of(MUTE, vec![250]), ORTHORY).unwrap();
    assert_eq!(waiting_for(&chain, ORTHORY).len(), 1);
}

#[test]
fn a_signer_nobody_signs_for_is_refused() {
    let chain = network();
    let asked = || op_of("probe", withdraw());
    let said = refused(&chain, asked(), PROBE);
    assert!(
        said.starts_with("Nobody signs for account 903 here"),
        "{said}"
    );
    assert_eq!(refused(&chain, asked(), 4096), "there is no account 4096");
}

#[test]
fn whom_a_program_asks_its_own_choice_is_its_to_say_with_a_link_or_without() {
    let chain = network();
    let (target, why, signers) = (choice("7"), "a phone asks".to_owned(), vec![PROBE]);
    let plain = Op::Ask {
        target,
        why: why.clone(),
        signers: signers.clone(),
    };
    let linked = Op::AskFrom {
        target: choice("8"),
        why,
        signers,
        from: TASK.into(),
    };
    for asked in [plain, linked] {
        from_probe(&chain, &asked).unwrap();
    }
    assert_eq!(waiting_for(&chain, PROBE).len(), 2);
}

struct NobodyVotes;

impl Program for NobodyVotes {
    const NAME: &'static str = "council";
    type Op = ();
    type Query = validators_role::Query;
    type Reply = validators_role::Reply;

    fn query(_: &QueryCtx, _: Self::Query) -> Result<Self::Reply, Error> {
        Err(Error::new(code::UNSUPPORTED, "nobody votes here"))
    }
}

fn has_a_computer(chain: &MockChain, category: Category) {
    chain.hold(key(COMPUTER), COMPUTER);
    chain.profile(Profile {
        number: COMPUTER,
        name: "validator".into(),
        kind: Kind::Program {
            manager: ORTHORY,
            category,
            standing: Standing::Active,
            script: None,
        },
    });
}

#[test]
fn where_nobody_votes_for_a_validator_a_program_account_is_asked_as_any_other() {
    let mut chain = network();
    chain.seat::<NobodyVotes>(&MockHost::role(abi::role::VALIDATORS));
    has_a_computer(&chain, Category::Agent);
    let asked = asked_of(&chain, op_of("probe", withdraw()), COMPUTER);
    assert!(!asked.is_err_and(|refused| refused.code == code::UNSUPPORTED));
}

#[test]
fn a_validators_computer_is_asked_nothing_and_who_manages_it_is_named() {
    for category in [Category::Computer, Category::Agent] {
        let chain = network();
        has_a_computer(&chain, category);
        let said = refused(&chain, op_of("probe", withdraw()), COMPUTER);
        let named = "validator (account 35) is a validator's computer and no person signs as it";
        assert!(said.starts_with(named), "{said}");
        let instead = "ask account 15 instead, who manages it";
        assert!(said.contains(instead), "{said}");
        asked_of(&chain, op_of("probe", withdraw()), ORTHORY).unwrap();
    }
}
