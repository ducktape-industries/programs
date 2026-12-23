//! The ownership role: the kernel tells it every owned key a run wrote, and its refusal undoes the
//! run. A claimed create is its writer's, an owned key takes only its owner's writes until they
//! hand it on, and a deleted one is free again. [`run`] checks every rule below.

use abi::kernel::ownership::{Ask, Guard, Write, record_key};
use program::{AccountNumber, Error, MockChain, Origin, Principal, Program, code};

use crate::env;

pub trait Fixture {
    type Program: Program;

    // the program seated under the ownership role, with `OWNER`, `OTHER` and `LISTED` as accounts that act
    fn chain(&self) -> MockChain;

    // `OWNER` hands `program`'s `key`, which they own, to `OTHER`
    fn transfer(&self, chain: &MockChain, program: &str, key: &[u8]);

    // `OWNER` lets `LISTED` write `program`'s `key`, which they own
    fn let_in(&self, chain: &MockChain, program: &str, key: &[u8]);

    // `OWNER` lets anyone write whatever the rule `let_in` made still governs
    fn open_up(&self, chain: &MockChain);
}

pub const OWNER: AccountNumber = 1;
pub const OTHER: AccountNumber = 2;
pub const LISTED: AccountNumber = 3;

const KEEPER: &str = "keeper";
const KIND: &str = "keeper.note";

pub fn run(fixture: &impl Fixture) {
    only_the_kernel_has_writes_guarded(fixture);
    a_claimed_create_is_its_writers_alone_to_write(fixture);
    a_key_no_one_claimed_is_anyones_to_write(fixture);
    a_refused_run_records_nothing(fixture);
    a_deleted_key_is_its_next_creators(fixture);
    a_transferred_key_is_its_new_owners_alone_to_write(fixture);
    a_transferred_key_leaves_the_rule_its_former_owner_set(fixture);
}

#[derive(Clone, Copy)]
enum Change {
    Creates,
    Writes,
    Deletes,
}

fn wrote(key: &str, change: Change) -> Write {
    let creates = matches!(change, Change::Creates);
    Write {
        key: key.into(),
        claimed: creates.then(|| KIND.to_owned()),
        existed: !creates,
        kept: !matches!(change, Change::Deletes),
    }
}

fn ask(by: AccountNumber, writes: Vec<Write>) -> abi::kernel::Ask {
    abi::kernel::Ask::Ownership(Ask::Guard(Guard {
        program: KEEPER.into(),
        origin: abi::Origin::External(b"key".to_vec()),
        sender: Some(abi::Principal::Account(by)),
        writes,
    }))
}

fn role(chain: &MockChain) -> String {
    chain
        .env(KEEPER)
        .roles
        .bound(abi::role::OWNERSHIP)
        .unwrap()
        .clone()
}

fn guard(chain: &MockChain, by: AccountNumber, writes: Vec<Write>) -> Result<(), Error> {
    chain.kernel(role(chain), ask(by, writes)).map(drop)
}

fn admitted(chain: &MockChain, by: AccountNumber, writes: Vec<Write>, what: &str) {
    guard(chain, by, writes).unwrap_or_else(|e| panic!("ownership: {what} is admitted: {e:?}"));
}

fn refused(chain: &MockChain, by: AccountNumber, writes: Vec<Write>, what: &str) {
    assert_eq!(
        guard(chain, by, writes).map_err(|e| e.code),
        Err(code::UNAUTHORIZED.into()),
        "ownership: {what} is refused unauthorized"
    );
}

fn recorded(chain: &MockChain, key: &str) -> bool {
    let ownership = role(chain);
    let ctx = chain.host(&ownership).query(chain.env(ownership.clone()));
    ctx.get(record_key(KEEPER, key.as_bytes())).is_some()
}

pub fn only_the_kernel_has_writes_guarded<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    let ownership = role(&chain);
    for origin in [
        Origin::Signed(b"anyone".to_vec()),
        Origin::Program(KEEPER.into()),
    ] {
        let host = chain.host(&ownership);
        let from = env(
            &ownership,
            1,
            origin.clone(),
            Some(Principal::Account(OWNER)),
        );
        let writes = vec![wrote("note", Change::Creates)];
        let guarded = host.attempt(|| F::Program::kernel(&host.exec(from), ask(OWNER, writes)));
        assert_eq!(
            guarded.map_err(|e| e.code),
            Err(code::UNAUTHORIZED.into()),
            "ownership: a Guard from {origin:?} is refused unauthorized"
        );
    }
    assert!(!recorded(&chain, "note"), "ownership: it records nothing");
}

pub fn a_claimed_create_is_its_writers_alone_to_write<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    let created = vec![wrote("note", Change::Creates)];
    admitted(&chain, OWNER, created, "a claimed create");
    assert!(
        recorded(&chain, "note"),
        "ownership: an owned key's record is under `record_key`, where the kernel looks for it"
    );
    let write = || vec![wrote("note", Change::Writes)];
    admitted(&chain, OWNER, write(), "the owner's write");
    refused(&chain, OTHER, write(), "another account's write");
    let delete = vec![wrote("note", Change::Deletes)];
    refused(&chain, OTHER, delete, "another account's delete");
}

pub fn a_key_no_one_claimed_is_anyones_to_write<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    for by in [OWNER, OTHER] {
        let write = vec![wrote("count", Change::Writes)];
        admitted(&chain, by, write, "a write of a shared key");
    }
    assert!(
        !recorded(&chain, "count"),
        "ownership: a shared key has no record"
    );
}

pub fn a_refused_run_records_nothing<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    let created = vec![wrote("note", Change::Creates)];
    admitted(&chain, OWNER, created, "a claimed create");
    let run = vec![
        wrote("mine", Change::Creates),
        wrote("note", Change::Writes),
    ];
    refused(&chain, OTHER, run, "a run that writes one key of another's");
    assert!(
        !recorded(&chain, "mine"),
        "ownership: a refused run's own create is not recorded"
    );
}

pub fn a_deleted_key_is_its_next_creators<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    admitted(
        &chain,
        OWNER,
        vec![wrote("note", Change::Creates)],
        "a create",
    );
    admitted(
        &chain,
        OWNER,
        vec![wrote("note", Change::Deletes)],
        "a delete",
    );
    assert!(
        !recorded(&chain, "note"),
        "ownership: a deleted key has no record"
    );
    admitted(
        &chain,
        OTHER,
        vec![wrote("note", Change::Creates)],
        "a second create",
    );
    let write = || vec![wrote("note", Change::Writes)];
    admitted(&chain, OTHER, write(), "the second creator's write");
    refused(&chain, OWNER, write(), "the first creator's write");
}

pub fn a_transferred_key_is_its_new_owners_alone_to_write<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    admitted(
        &chain,
        OWNER,
        vec![wrote("note", Change::Creates)],
        "a create",
    );
    fixture.transfer(&chain, KEEPER, b"note");
    let write = || vec![wrote("note", Change::Writes)];
    admitted(&chain, OTHER, write(), "the new owner's write");
    refused(&chain, OWNER, write(), "the former owner's write");
}

pub fn a_transferred_key_leaves_the_rule_its_former_owner_set<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    admitted(
        &chain,
        OWNER,
        vec![wrote("note", Change::Creates)],
        "a create",
    );
    fixture.let_in(&chain, KEEPER, b"note");
    let write = || vec![wrote("note", Change::Writes)];
    admitted(&chain, LISTED, write(), "a write of whom the owner let in");
    fixture.transfer(&chain, KEEPER, b"note");
    let let_in = "a write of whom the former owner let in";
    refused(&chain, LISTED, write(), let_in);
    fixture.open_up(&chain);
    for by in [OWNER, LISTED] {
        let opened = "a write once the former owner opens their rule";
        refused(&chain, by, write(), opened);
    }
    admitted(&chain, OTHER, write(), "the new owner's write");
}
