//! The access role's read half: a node asks it which listed names a reader may not read before it
//! answers them. A name no list covers is everyone's; a listed one is read by the accounts its
//! list admits, whether the reader is named by its key or its account. [`run`] checks every rule.

use abi::carrier;
use abi::carrier::access::{Answer, Read, Readable, Reader};
use program::{AccountNumber, MockChain, Program};

use crate::carried;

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

pub fn key(account: AccountNumber) -> Vec<u8> {
    format!("the key of {account}").into_bytes()
}

pub fn run(fixture: &impl Fixture) {
    a_name_no_list_covers_is_everyones_to_read(fixture);
    a_listed_name_is_unread_by_all_but_those_it_admits(fixture);
    each_listed_name_is_judged_and_a_reader_reads_the_rest(fixture);
}

fn readable<F: Fixture>(chain: &MockChain, reader: Reader) -> Readable {
    let access = chain
        .env("reader")
        .roles
        .bound(abi::role::ACCESS)
        .unwrap()
        .clone();
    let read = carrier::Read::Access(Read::Readable {
        reader: reader.clone(),
    });
    match carried::<F::Program>(chain.host(&access), chain.env(access.clone()), read) {
        Ok(carrier::Answer::Access(Answer::Readable(readable))) => readable,
        other => panic!("access: {reader:?} is answered what it may read, not {other:?}"),
    }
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
