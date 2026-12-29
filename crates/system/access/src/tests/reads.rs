//! Read lists beside a stand-in ownership whose one policy admits ADA alone and whose one item is
//! `post`: who sets a list, what a reader reads, and how a rename carries a list along.

use crate::{PolicyId, ReadList, Readable, Reader};
use ownership_contract::{
    Party as OwnershipParty, Query as OwnershipQuery, Record, Reply as OwnershipReply,
};

use super::*;

const ADA_ALONE: PolicyId = 7;
const VOTE: &str = "valset";

pub(super) struct Owners;

impl Program for Owners {
    const NAME: &'static str = "ownership";
    type Op = ();
    type Query = OwnershipQuery;
    type Reply = OwnershipReply;

    fn init(_: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn execute(_: &ExecCtx, _: ()) -> Result<(), Error> {
        Ok(())
    }

    fn access(_: &QueryCtx, _: &()) -> Result<Vec<Need>, Error> {
        Ok(Vec::new())
    }

    fn resource(_: &QueryCtx, _: &str) -> Result<Resource, Error> {
        Ok(Resource::default())
    }

    fn query(_: &QueryCtx, query: OwnershipQuery) -> Result<OwnershipReply, Error> {
        match query {
            OwnershipQuery::Admits { policy, account } => {
                let admitted = (policy, account) == (ADA_ALONE, ADA);
                Ok(OwnershipReply::Admits(admitted))
            }
            OwnershipQuery::Record { key, .. } => {
                let record = Record {
                    owner: OwnershipParty::Account(ADA),
                    policy: ADA_ALONE,
                    kind: None,
                };
                Ok(OwnershipReply::Record((key == b"post").then_some(record)))
            }
            other => Err(Error::new(
                ::program::code::UNSUPPORTED,
                format!("{other:?}"),
            )),
        }
    }
}

fn reading_chain() -> MockChain {
    let mut chain = chain();
    chain.seat::<Owners>("ownership");
    chain.register(VOTE, 902);
    chain
}

fn set_readers(
    chain: &MockChain,
    by: Origin,
    program: &str,
    policy: Option<PolicyId>,
) -> Result<Vec<u8>, Error> {
    let op = Op::SetReaders {
        program: program.into(),
        policy,
    };
    chain.submit(by, PROGRAM, &op)
}

fn by_the_vote() -> Origin {
    Origin::Program(VOTE.into())
}

fn readable(chain: &MockChain, reader: Reader) -> Readable {
    match chain.query(PROGRAM, &Query::Readable { reader }).unwrap() {
        Reply::Readable(readable) => readable,
        other => panic!("{other:?}"),
    }
}

fn key_of(account: u64) -> Reader {
    Reader::Key(vec![account as u8])
}

fn names(names: &[&str]) -> Vec<ProgramId> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn readers(chain: &MockChain) -> Vec<ReadList> {
    let asked = Query::Readers {
        page: PageRequest::first(10),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Readers(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_name_no_read_list_covers_is_everyones_to_read() {
    let chain = reading_chain();
    let unsigned = readable(&chain, Reader::Key(Vec::new()));
    let reads_everything = Readable {
        account: None,
        unread: Vec::new(),
    };
    assert_eq!(unsigned, reads_everything);
    assert_eq!(readable(&chain, key_of(BEA)), reads_everything);
    set_readers(&chain, by_the_vote(), "compute", Some(ADA_ALONE)).unwrap();
    assert_eq!(readable(&chain, key_of(BEA)).account, Some(BEA));
}

#[test]
fn only_the_vote_sets_or_clears_a_read_list() {
    let chain = reading_chain();
    let by_ada = set_readers(&chain, signed(ADA), "compute", Some(ADA_ALONE));
    assert_eq!(refused(by_ada), code::UNAUTHORIZED);
    let notes = Origin::Program("notes".into());
    let by_notes = set_readers(&chain, notes, "compute", Some(ADA_ALONE));
    assert_eq!(refused(by_notes), code::UNAUTHORIZED);
    assert!(readers(&chain).is_empty());
    set_readers(&chain, by_the_vote(), "compute", Some(ADA_ALONE)).unwrap();
    let listed = ReadList {
        program: "compute".into(),
        policy: ADA_ALONE,
    };
    assert_eq!(readers(&chain), vec![listed]);
    set_readers(&chain, by_the_vote(), "compute", None).unwrap();
    assert!(readers(&chain).is_empty());
}

#[test]
fn a_listed_name_is_read_only_by_the_accounts_its_policy_admits() {
    let chain = reading_chain();
    set_readers(&chain, by_the_vote(), "compute", Some(ADA_ALONE)).unwrap();
    set_readers(&chain, by_the_vote(), "explorer", Some(ADA_ALONE + 1)).unwrap();
    let ada = Readable {
        account: Some(ADA),
        unread: names(&["explorer"]),
    };
    assert_eq!(readable(&chain, key_of(ADA)), ada);
    let both = names(&["compute", "explorer"]);
    assert_eq!(readable(&chain, key_of(BEA)).unread, both);
    let unsigned = readable(&chain, Reader::Key(Vec::new()));
    assert_eq!(unsigned.unread, both);
    let stranger = Readable {
        account: None,
        unread: both,
    };
    assert_eq!(readable(&chain, Reader::Key(vec![99])), stranger);
}

#[test]
fn a_program_reads_for_an_account_by_its_number() {
    let chain = reading_chain();
    set_readers(&chain, by_the_vote(), "compute", Some(ADA_ALONE)).unwrap();
    assert!(readable(&chain, Reader::Account(ADA)).unread.is_empty());
    let cy = readable(&chain, Reader::Account(CY));
    assert_eq!(cy.unread, names(&["compute"]));
}

#[test]
fn a_renamed_name_keeps_its_read_list_and_one_set_at_the_new_name_stays() {
    let chain = reading_chain();
    let list = |program: &str, policy| ReadList {
        program: program.into(),
        policy,
    };
    set_readers(&chain, by_the_vote(), "compute", Some(ADA_ALONE)).unwrap();
    chain.rename("compute", "pods").unwrap();
    assert_eq!(readers(&chain), vec![list("pods", ADA_ALONE)]);
    let cy = readable(&chain, Reader::Account(CY));
    assert_eq!(cy.unread, names(&["pods"]));
    set_readers(&chain, by_the_vote(), "o/pods", Some(ADA_ALONE + 1)).unwrap();
    chain.rename("pods", "o/pods").unwrap();
    assert_eq!(readers(&chain), vec![list("o/pods", ADA_ALONE + 1)]);
    set_readers(&chain, by_the_vote(), "o/pods", None).unwrap();
    assert_eq!(readers(&chain), vec![]);
}

#[test]
fn a_node_asks_readable_in_these_bytes() {
    let asked = Query::Readable {
        reader: Reader::Key(vec![9]),
    };
    assert_eq!(abi::encode(&asked), [4, 0, 1, 0, 0, 0, 9]);
    let answered = Reply::Readable(Readable {
        account: Some(5),
        unread: names(&["x"]),
    });
    let bytes = [4, 1, 5, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, b'x'];
    assert_eq!(abi::encode(&answered), bytes);
}

struct Keys;

const ADAS_READER_KEY: u8 = 77;

impl Program for Keys {
    const NAME: &'static str = "keys";
    type Op = ();
    type Query = identity_contract::Query;
    type Reply = identity_contract::Reply;

    fn execute(_: &ExecCtx, _: ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(
        _: &QueryCtx,
        query: identity_contract::Query,
    ) -> Result<identity_contract::Reply, Error> {
        match query {
            identity_contract::Query::ReadsAs { key } if key == [ADAS_READER_KEY] => {
                Ok(identity_contract::Reply::Number(Some(ADA)))
            }
            identity_contract::Query::OfKey { key } if key == [ADAS_READER_KEY] => {
                Ok(identity_contract::Reply::Number(None))
            }
            other => Err(Error::new(code::CORRUPT, format!("{other:?}"))),
        }
    }
}

#[test]
fn a_reader_key_reads_what_its_account_reads_and_a_fault_is_no_answer() {
    let mut chain = reading_chain();
    set_readers(&chain, by_the_vote(), "compute", Some(ADA_ALONE)).unwrap();
    let identity = MockHost::role(abi::role::IDENTITY);
    chain.seat::<Keys>(&identity);
    let read = readable(&chain, Reader::Key(vec![ADAS_READER_KEY]));
    assert_eq!((read.account, read.unread), (Some(ADA), Vec::new()));
    let faulted = Query::Readable {
        reader: Reader::Key(vec![1]),
    };
    let refused = chain.query::<_, Reply>(PROGRAM, &faulted);
    assert_eq!(refused.unwrap_err().code, code::CORRUPT);
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let chain = reading_chain();
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
}
