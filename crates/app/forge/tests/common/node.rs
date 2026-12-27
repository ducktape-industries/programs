//! A node the validators' vote placed forge on: forge's own node code run beside the sandbox, whose
//! rows and answers it reads and whose blocks take its steps, one after another.

use std::cell::RefCell;

use abi::role::halo::{Event, HOLD, LAND, QUERY, QueryAsk, Row, Rows};
use borsh::io::{Read, Write};
use borsh::{BorshDeserialize, BorshSerialize};
use forge::tables::{OBJECTS, PLACES, SPINES};
use forge::{ForgeHalo, UnreachedStep};
use halo_contract::{Hosting, Node, Placement};
use program::{Awaiting, Ctx, Error, ExecCtx, MockChain, QueryCtx};

use super::*;

const NODE: &[u8] = b"node-key";
const NODE_ACCOUNT: u64 = 907;
const VOTE: u64 = 908;

struct HaloProgram;

impl Program for HaloProgram {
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
    sandbox.chain.seat::<HaloProgram>(halo_contract::PROGRAM);
    sandbox
        .chain
        .register(&MockHost::role(abi::role::VALIDATORS), VOTE);
    sandbox.hold(NODE, NODE_ACCOUNT);
}

pub fn sent(sandbox: &MemorySandbox, height: u64, step: UnreachedStep) -> Result<Vec<u8>, Error> {
    let signed = Origin::Signed(NODE.to_vec());
    sandbox.frame(signed, height, TIME, &Op::Unreached { step })
}

/// What a node read of forge and sent it from the first look at a collection until none was left.
#[derive(Default)]
pub struct Pass {
    pub scanned: BTreeMap<String, usize>,
    pub asked: Vec<Vec<u8>>,
    pub steps: Vec<UnreachedStep>,
    pub refused: Vec<Error>,
    pub height: u64,
}

/// What else happens on the network as a step is about to land, at the height the step lands at.
type Meanwhile = Box<dyn FnMut(&MemorySandbox, u64, &UnreachedStep) -> Result<(), Error>>;

struct Halo {
    sandbox: MemorySandbox,
    meanwhile: Meanwhile,
    blocks_a_step: u64,
    pass: Pass,
}

thread_local! {
    static ON: RefCell<Option<Halo>> = const { RefCell::new(None) };
}

fn on<T>(run: impl FnOnce(&mut Halo) -> T) -> T {
    ON.with_borrow_mut(|halo| run(halo.as_mut().expect("a node runs")))
}

impl Halo {
    fn rows(&mut self, scan: abi::Scan) -> Rows {
        let limit = scan.limit.map_or(usize::MAX, |limit| limit as usize);
        let forge = self.sandbox.forge.borrow();
        let from = forge.state.range(scan.lo.clone()..);
        let rows: Vec<Row> = from
            .take_while(|(key, _)| scan.hi.as_ref().is_none_or(|end| *key < end))
            .take(limit)
            .map(|(key, value)| Row {
                key: key.clone(),
                value: value.clone(),
            })
            .collect();
        for row in &rows {
            let table = String::from_utf8_lossy(&row.key);
            let table = table.split('/').next().unwrap_or_default().to_owned();
            *self.pass.scanned.entry(table).or_default() += 1;
        }
        Rows { rows, next: None }
    }

    fn answers(&mut self, asked: &[u8]) -> Result<Vec<u8>, Error> {
        let QueryAsk { query, .. } = abi::decode(asked).unwrap();
        let query: Query = abi::decode(&query).unwrap();
        if let Query::Reaches { oids } = &query {
            self.pass.asked.extend(oids.iter().cloned());
        }
        Forge::answer(&self.sandbox.reads(self.pass.height), query)
    }

    fn lands(&mut self, asked: &[u8]) -> Result<(), Error> {
        let (_, op): (String, Vec<u8>) = abi::decode(asked).unwrap();
        let op: Op = abi::decode(&op).unwrap();
        let Op::Unreached { step } = &op else {
            panic!("the node sends {op:?}");
        };
        self.pass.height += self.blocks_a_step;
        let height = self.pass.height;
        (self.meanwhile)(&self.sandbox, height, step)?;
        sent(&self.sandbox, height, step.clone())?;
        self.pass.steps.push(step.clone());
        Ok(())
    }
}

#[derive(Debug)]
struct Asked(Vec<u8>);

impl BorshSerialize for Asked {
    fn serialize<W: Write>(&self, writer: &mut W) -> borsh::io::Result<()> {
        writer.write_all(&self.0)
    }
}

impl BorshDeserialize for Asked {
    fn deserialize_reader<R: Read>(reader: &mut R) -> borsh::io::Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(Self(bytes))
    }
}

/// A call of the node, seated under the call's name.
struct Call;

impl Program for Call {
    const NAME: &'static str = "node";
    type Op = Asked;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, Asked(asked): Asked) -> Result<(), Error> {
        let answer = match ctx.env().program.as_str() {
            HOLD => Vec::new(),
            QUERY => on(|halo| halo.answers(&asked))?,
            LAND => on(|halo| halo.lands(&asked)).map(|()| Vec::new())?,
            other => panic!("forge's node code called {other}"),
        };
        ctx.set_return_data(answer);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

/// Forge's node code, which reads forge's rows as a placement does.
struct Placed;

impl Program for Placed {
    const NAME: &'static str = forge::PROGRAM;
    type Op = Event;
    type Query = abi::Scan;
    type Reply = Rows;

    fn query(_: &QueryCtx, scan: abi::Scan) -> Result<Rows, Error> {
        Ok(on(|halo| halo.rows(scan)))
    }
}

impl Awaiting for Placed {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        <ForgeHalo as Awaiting>::execute(ctx, event).await
    }
}

const RUNS: usize = 32;

/// Collections in the block at `height`, until the node finds nothing to do.
pub fn collected(sandbox: &mut MemorySandbox, height: u64) -> Pass {
    ran(sandbox, (height, 0), Box::new(|_, _, _| Ok(())))
}

/// Collections after `height`, a block for each step, while `meanwhile` happens; a step it refuses
/// never lands, as when the node is cut off.
pub fn collected_while(
    sandbox: &mut MemorySandbox,
    height: u64,
    meanwhile: impl FnMut(&MemorySandbox, u64, &UnreachedStep) -> Result<(), Error> + 'static,
) -> Pass {
    ran(sandbox, (height, 1), Box::new(meanwhile))
}

fn ran(
    sandbox: &mut MemorySandbox,
    (height, blocks_a_step): (u64, u64),
    meanwhile: Meanwhile,
) -> Pass {
    ON.set(Some(Halo {
        sandbox: std::mem::take(sandbox),
        meanwhile,
        blocks_a_step,
        pass: Pass {
            height,
            ..Pass::default()
        },
    }));
    let mut node = MockChain::default();
    node.seat_awaiting::<Placed>(forge::PROGRAM);
    for call in [HOLD, QUERY, LAND] {
        node.seat::<Call>(call);
    }
    for _ in 0..RUNS {
        on(|halo| give_places(&halo.sandbox));
        let (height, landed) = on(|halo| (halo.pass.height, halo.pass.steps.len()));
        node.at(height, TIME);
        let changed = Event::Changed {
            id: 1,
            since: height,
            height,
            writes: Vec::new(),
        };
        let ended = node.submit(Origin::Root, forge::PROGRAM, &changed);
        let went_on = on(|halo| halo.pass.steps.len() > landed);
        match ended {
            Err(refused) => on(|halo| halo.pass.refused.push(refused)),
            Ok(_) if went_on => {}
            Ok(_) => {
                let halo = ON.take().expect("a node runs");
                only_what_is_held_has_a_place(&halo.sandbox);
                *sandbox = halo.sandbox;
                return halo.pass;
            }
        }
    }
    panic!("the node goes on collecting after {RUNS} runs");
}

#[track_caller]
fn only_what_is_held_has_a_place(sandbox: &MemorySandbox) {
    let ctx = sandbox.reads(1);
    let mut left = SPINES.all(&ctx).unwrap();
    left.retain(|(oid, _)| !OBJECTS.has(&ctx, oid) && !PLACES.has(&ctx, oid));
    assert!(left.is_empty(), "{left:?}");
}

pub fn holds(sandbox: &MemorySandbox, oid: Oid) -> bool {
    OBJECTS.has(&sandbox.reads(1), &oid.as_bytes().to_vec())
}
