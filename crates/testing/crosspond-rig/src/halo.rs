//! halo for the tests of a link, as crosspond asks it: the lanes crosspond opens, the coordinators a
//! test names, the nodes it placed crosspond on, with every power but those a test keeps from one, and
//! those of them that sit idle, which halo passes over within a page. Every node it is asked about is one
//! an account claimed.
use std::collections::BTreeSet;

use abi::BlobId;
use abi::open::Open;
use abi::role::HALO as PROGRAM;
use halo_role::{
    Capability, Class, Computer, Coordinators, Lane, Later, Lent, MAX_PAGE, Op, Permitted,
    Placement, Query, Reply, Share, Terms, Which, Working, given,
};
use program::{Error, ExecCtx, MockChain, MockHost, Program, QueryCtx, code};
use store::{Item, Map};

const PLACED: Item<BTreeSet<Vec<u8>>> = Item::new("placed");
const IDLE: Item<BTreeSet<Vec<u8>>> = Item::new("idle");
const KEPT_FROM: Map<Vec<u8>, Vec<Capability>> = Map::new("kept-from/");
const NAMED: Item<Coordinators> = Item::new("coordinators");
const LANES: Item<Vec<Lane>> = Item::new("lanes");

pub struct Halo;

fn slot(program: &str, node: Vec<u8>) -> Open<Working> {
    let placement = Placement {
        id: 1,
        node,
        program: program.to_owned(),
        code: BlobId::Sha256([3; 32]),
        grants: Vec::new(),
        folder: None,
        by: 1,
        since: 1,
    };
    let terms = Terms::default();
    Open::of(&Working { placement, terms })
}

fn computer(key: Vec<u8>) -> Open<Computer> {
    let lent = Lent {
        share: Open::of(&Share::default()),
        most: None,
        anyone: Later(false),
    };
    Open::of(&Computer {
        key,
        owner: Some(1),
        since: 1,
        beside: None,
        runs: None,
        lent: Open::of(&lent),
    })
}

fn permitted(placed: bool, kept_from: &[Capability]) -> Open<Permitted> {
    let mut powers = vec![
        Capability::Lane,
        Capability::Submit,
        Capability::Abroad,
        Capability::Upload,
    ];
    powers.retain(|power| !kept_from.contains(power));
    Open::of(&Permitted {
        placed,
        given: Later(Some(Open::of(&given::powers(&powers)))),
        ..Permitted::default()
    })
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
            Query::Computers {
                which: Which::Keys(keys),
                ..
            } => Ok(Reply::Computers {
                computers: keys.into_iter().map(computer).collect(),
                next: None,
            }),
            Query::Permits { programs, node } => {
                let node = node.unwrap_or_default();
                let kept_from = KEPT_FROM.get(ctx, &node)?.unwrap_or_default();
                let permitted = permitted(placed.contains(&node), &kept_from);
                Ok(Reply::Permits(vec![Some(permitted); programs.len()]))
            }
            Query::Coordinators => Ok(Reply::Coordinators(NAMED.get(ctx)?.unwrap_or_default())),
            Query::Slots {
                program,
                node,
                after,
                limit,
                ..
            } => {
                let limit = limit.unwrap_or(MAX_PAGE).min(MAX_PAGE) as usize;
                let mut nodes = placed
                    .into_iter()
                    .filter(|placed| node.as_ref().is_none_or(|node| node == placed))
                    .filter(|placed| after.as_ref().is_none_or(|after| placed > after));
                let page: Vec<Vec<u8>> = nodes.by_ref().take(limit).collect();
                let last = page.last().cloned();
                let slots = page
                    .into_iter()
                    .filter(|node| !idle.contains(node))
                    .map(|node| slot(&program, node))
                    .collect();
                Ok(Reply::Slots {
                    slots,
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

/// Crosspond runs on `node`, whose owner gave it all but `powers`.
pub fn keeps_from(chain: &MockChain, node: &[u8], powers: &[Capability]) {
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    KEPT_FROM.put(&ctx, &node.to_vec(), &powers.to_vec());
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
