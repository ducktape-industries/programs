//! Role conformance: proof that a program fills a role the kernel or a node calls
//! (each role program's contract crate and `abi::role::halo`).
//!
//! Each role is a program here with a `Fixture` trait and a `run` that
//! checks the role's contract, one named function per rule. The suite
//! speaks the role's bytes alone: it encodes `abi::role` values, hands
//! them to the program's own decoding (`program::execute`, `program::query`)
//! over a [`MockHost`], and decodes the answer as the role's reply, so a
//! program whose variants drift from the role's tags fails here as it would
//! under the kernel. What the role leaves to the program (how an account
//! comes to hold a key, how a validator is seated, how code is scheduled)
//! the fixture does with the program's own ops.
//!
//! A role of `crates/roles` is one enum of ops, one of queries and one of replies, which
//! [`answers()`] holds a program's own to with no fixture.
//!
//! ```ignore
//! #[test]
//! fn fills_the_identity_role() {
//!     conformance::identity::run(&MyFixture);
//! }
//! ```

use abi::carrier;
use borsh::{BorshDeserialize, BorshSerialize};
use program::{
    AccountNumber, Env, Error, MockChain, MockHost, Origin, Principal, Program, ProgramId,
};
use programs_role::mock::Renamer;

pub mod access;
mod answers;
pub mod awaits;
pub mod blobs;
pub mod crosspond;
mod followed;
pub mod halo;
pub mod identity;
pub mod labels;
pub mod ownership;
pub mod programs;
pub mod scheduler;
pub mod sessions;
pub mod things;
pub mod validators;

use answers::has;
pub use answers::{answers, unanswered};
pub use followed::{followed, heard_to_change};

/// An env for `program` at `height`, as the kernel would send it.
pub fn env(program: &str, height: u64, origin: Origin, sender: Option<Principal>) -> Env {
    Env {
        chain_id: b"conformance".to_vec(),
        height,
        origin,
        sender,
        ..MockHost::env(program)
    }
}

/// The env of a founding or a kernel call: the chain itself.
pub fn root(program: &str, height: u64) -> Env {
    env(program, height, Origin::Root, Some(Principal::Root))
}

/// `K` runs as `to` from now on, on a chain whose programs role is a [`Renamer`], with every row it had as
/// `from` and the account it had.
fn rename<K: Program>(chain: &mut MockChain, from: &str, to: &str, account: AccountNumber) {
    let rows = chain.host(from).borrow().state.clone();
    chain.seat::<K>(to).borrow_mut().state = rows;
    chain.register(to, account);
    let renames: Vec<(ProgramId, ProgramId)> = vec![(from.into(), to.into())];
    let programs = MockHost::role(abi::role::PROGRAMS);
    chain.submit(Origin::Root, programs, &renames).unwrap();
    chain
        .rename(from, to)
        .unwrap_or_else(|e| panic!("every role follows {from} to its new name: {e:?}"));
}

fn init<M: Program>(host: &MockHost, program: &str, genesis: &impl BorshSerialize) {
    M::init(&host.exec(root(program, 0)), &abi::encode(genesis))
        .unwrap_or_else(|e| panic!("{program}: init refused the role's genesis: {e:?}"));
}

fn execute<M: Program>(host: &MockHost, env: Env, op: &impl BorshSerialize) -> Result<(), Error> {
    program::execute::<M>(&host.exec(env), &abi::encode(op))
}

fn ask<M: Program, R: BorshDeserialize + std::fmt::Debug>(
    host: &MockHost,
    program: &str,
    height: u64,
    query: &(impl BorshSerialize + std::fmt::Debug),
) -> Result<R, Error> {
    ask_in::<M, R>(host, env(program, height, Origin::Root, None), query)
}

fn ask_in<M: Program, R: BorshDeserialize + std::fmt::Debug>(
    host: &MockHost,
    env: Env,
    query: &(impl BorshSerialize + std::fmt::Debug),
) -> Result<R, Error> {
    let program = env.program.clone();
    program::query::<M>(&host.query(env), &abi::encode(query))?;
    let bytes = host.take_response();
    Ok(abi::decode(&bytes).unwrap_or_else(|e| {
        panic!("{program}: the answer to {query:?} is not the role's reply: {e}")
    }))
}

fn kernel<M: Program>(host: &MockHost, env: Env, ask: abi::kernel::Ask) -> Result<(), Error> {
    M::kernel(&host.exec(env), ask)
}

// What `read`, a node's own read of a role, is answered.
fn carried<M: Program>(
    host: &MockHost,
    env: Env,
    read: carrier::Read,
) -> Result<carrier::Answer, Error> {
    program::carried::<M>(&host.query(env), read.clone())?;
    let bytes = host.take_response();
    Ok(abi::decode(&bytes)
        .unwrap_or_else(|e| panic!("the answer to {read:?} is no carrier answer: {e}")))
}

// `keys` validate and are the members, as the validators role answers `host`'s program, and the newest
// rules hold.
fn seat_validators(host: &MockHost, keys: Vec<Vec<u8>>) {
    validators_role::mock::Network::of(keys).sits_in(host);
}

#[track_caller]
fn same_bytes<T: BorshSerialize + BorshDeserialize>(
    program: &str,
    what: &str,
    role: &(impl BorshSerialize + std::fmt::Debug),
) {
    let bytes = abi::encode(role);
    let ours: T = abi::decode(&bytes).unwrap_or_else(|e| {
        panic!("{program}: the role's {role:?} does not decode as the program's {what}: {e}")
    });
    assert_eq!(
        abi::encode(&ours),
        bytes,
        "{program}: the role's {role:?} is not the program's {what} byte for byte: \
         each role variant is the program's at the role's tag, with the same fields"
    );
}
