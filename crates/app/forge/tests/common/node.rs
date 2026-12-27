//! A node the validators' vote placed forge on, and the collection it steps: forge lets go of every
//! object no ref reaches.

use super::*;
use forge::UnreachedStep;
use forge::tables::{OBJECTS, REFS, SPINES};
use halo_contract::{Hosting, Node, Placement};
use program::{Error, QueryCtx};

const NODE: &[u8] = b"node-key";
const NODE_ACCOUNT: u64 = 907;
const VOTE: u64 = 908;

struct Halo;

impl Program for Halo {
    const NAME: &'static str = halo_contract::PROGRAM;
    type Op = ();
    type Query = halo_contract::Query;
    type Reply = halo_contract::Reply;

    fn query(_: &QueryCtx, asked: Self::Query) -> Result<Self::Reply, Error> {
        match asked {
            halo_contract::Query::SlotOf { program, node } => {
                let slot = Placement {
                    id: 1,
                    node,
                    program,
                    code: BlobId::Sha256([1; 32]),
                    grants: Vec::new(),
                    folder: None,
                    by: VOTE,
                    since: 1,
                };
                Ok(halo_contract::Reply::SlotOf(Some(slot)))
            }
            halo_contract::Query::Hosting { key } => {
                let node = Node {
                    key,
                    owner: None,
                    asks: None,
                    since: 1,
                };
                Ok(halo_contract::Reply::Hosting(Some(Hosting {
                    node,
                    chain_places: true,
                    allowed: Vec::new(),
                    takes: Vec::new(),
                })))
            }
            _ => Err(program::wrong_state("it is asked of forge's node alone")),
        }
    }
}

pub fn placed(sandbox: &mut MemorySandbox) {
    sandbox.chain.seat::<Halo>(halo_contract::PROGRAM);
    sandbox
        .chain
        .register(&MockHost::role(abi::role::VALIDATORS), VOTE);
    sandbox.hold(NODE, NODE_ACCOUNT);
}

fn named_by(sandbox: &MemorySandbox, oids: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let asked = oids.len();
    let answer = ask(sandbox, &Query::Reaches { oids }).unwrap();
    match abi::decode(&answer).unwrap() {
        Reply::Reaches { children, .. } => {
            assert_eq!(children.len(), asked);
            children.into_iter().flatten().collect()
        }
        other => panic!("Reaches answered {other:?}"),
    }
}

pub fn collected(sandbox: &MemorySandbox) {
    give_places(sandbox);
    let ctx = sandbox.reads(1);
    let refs = REFS.all(&ctx).unwrap().into_iter();
    let mut found: Vec<Vec<u8>> = refs.map(|(_, target)| target).collect();
    let mut reached = BTreeSet::new();
    while !found.is_empty() {
        found.retain(|oid| reached.insert(oid.clone()));
        found = named_by(sandbox, found);
    }
    let mut places = SPINES.all(&ctx).unwrap();
    places.sort_by_key(|(_, row)| std::cmp::Reverse(row.rank));
    let mut unreached: Vec<Vec<u8>> = places.into_iter().map(|(oid, _)| oid).collect();
    unreached.extend(OBJECTS.all(&ctx).unwrap());
    unreached.retain(|oid| !reached.contains(oid));
    let let_go = UnreachedStep::Let {
        base: 1,
        read: 1,
        oids: unreached,
        unstaged: Vec::new(),
    };
    let close = UnreachedStep::Close { base: 1, read: 1 };
    for step in [UnreachedStep::Open, let_go, close] {
        act(sandbox, NODE, &Op::Unreached { step }).unwrap();
    }
    let mut left = SPINES.all(&sandbox.reads(1)).unwrap();
    left.retain(|(oid, _)| !reached.contains(oid));
    assert!(left.is_empty(), "{left:?}");
}

pub fn holds(sandbox: &MemorySandbox, oid: Oid) -> bool {
    OBJECTS.has(&sandbox.reads(1), &oid.as_bytes().to_vec())
}
