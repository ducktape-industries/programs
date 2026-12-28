//! halo for the tests of a link, as crosspond asks it: the lanes crosspond opens, the coordinators a
//! test names, the nodes it placed crosspond on and those of them that sit idle, which halo passes
//! over within a page. Every node it is asked about is one an account claimed.
use std::collections::BTreeSet;

use abi::BlobId;
use halo_contract::{
    Class, Coordinators, Lane, MAX_PAGE, Node, Op, PROGRAM, Placement, Query, Reply,
};
use program::{Error, ExecCtx, MockChain, MockHost, Program, QueryCtx, code};
use store::Item;

const PLACED: Item<BTreeSet<Vec<u8>>> = Item::new("placed");
const IDLE: Item<BTreeSet<Vec<u8>>> = Item::new("idle");
const NAMED: Item<Coordinators> = Item::new("coordinators");
const LANES: Item<Vec<Lane>> = Item::new("lanes");

pub struct Halo;

fn slot(program: &str, node: Vec<u8>) -> Placement {
    Placement {
        id: 1,
        node,
        program: program.to_owned(),
        code: BlobId::Sha256([3; 32]),
        grants: Vec::new(),
        folder: None,
        by: 1,
        since: 1,
    }
}

pub fn lane(name: String, cap: Class) -> Lane {
    Lane {
        name,
        id: 1,
        cap,
        enabled: true,
        pinned: false,
        since: 0,
    }
}

impl Program for Halo {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let Op::Open { name, cap } = op else {
            return Err(Error::new(
                code::UNSUPPORTED,
                format!("this halo takes no {op:?}"),
            ));
        };
        let mut lanes = LANES.get(ctx)?.unwrap_or_default();
        lanes.push(lane(name, cap));
        LANES.put(ctx, &lanes);
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let placed = PLACED.get(ctx)?.unwrap_or_default();
        let idle = IDLE.get(ctx)?.unwrap_or_default();
        match query {
            Query::Lane { name } => {
                let lanes = LANES.get(ctx)?.unwrap_or_default();
                let listed = lanes.into_iter().find(|lane| lane.name == name);
                Ok(Reply::Lane(listed))
            }
            Query::Node { key } => Ok(Reply::Node(Some(Node {
                key,
                owner: Some(1),
                asks: None,
                since: 1,
            }))),
            Query::Coordinators => Ok(Reply::Coordinators(NAMED.get(ctx)?.unwrap_or_default())),
            Query::SlotOf { program, node } => {
                let runs = placed.contains(&node) && !idle.contains(&node);
                Ok(Reply::SlotOf(runs.then(|| slot(&program, node))))
            }
            Query::SlotsOf {
                program,
                after,
                limit,
            } => {
                let limit = limit.unwrap_or(MAX_PAGE).min(MAX_PAGE) as usize;
                let mut nodes = placed
                    .into_iter()
                    .filter(|node| after.as_ref().is_none_or(|after| node > after));
                let page: Vec<Vec<u8>> = nodes.by_ref().take(limit).collect();
                let last = page.last().cloned();
                let placements = page
                    .into_iter()
                    .filter(|node| !idle.contains(node))
                    .map(|node| slot(&program, node))
                    .collect();
                Ok(Reply::SlotsOf {
                    height: ctx.env().height,
                    placements,
                    next: nodes.next().and(last),
                })
            }
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("this halo answers no {other:?}"),
            )),
        }
    }
}

pub fn place(chain: &MockChain, node: &[u8]) {
    keep(chain, &PLACED, |placed| placed.insert(node.to_vec()));
}

pub fn unplace(chain: &MockChain, node: &[u8]) {
    keep(chain, &PLACED, |placed| placed.remove(node));
}

pub fn idle(chain: &MockChain, node: &[u8]) {
    keep(chain, &IDLE, |idle| idle.insert(node.to_vec()));
}

fn keep(
    chain: &MockChain,
    nodes: &Item<BTreeSet<Vec<u8>>>,
    change: impl FnOnce(&mut BTreeSet<Vec<u8>>) -> bool,
) {
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    let mut kept = nodes.get(&ctx).unwrap().unwrap_or_default();
    change(&mut kept);
    nodes.put(&ctx, &kept);
}

pub fn lanes(chain: &MockChain) -> Vec<Lane> {
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    LANES.get(&ctx).unwrap().unwrap_or_default()
}

pub fn coordinate(chain: &MockChain, coordinators: &Coordinators) {
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    NAMED.put(&ctx, coordinators);
}
