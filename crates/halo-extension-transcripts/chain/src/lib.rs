//! The transcripts extension's chain side: a sound goes to the node that holds the fewest, of equals
//! the one placed first, whoever asks meanwhile waits for the same writing, and what the node says it
//! says is kept and told to each. A node says once what computer it is, kept while it is placed.
#[cfg(test)]
mod tests;

use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, Cause, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, Reply as Sent,
    decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::open::Open;
use abi::role::halo::{Capability, MAX_PAGE, PlacementId};
use awaits_role::Resolve as _;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use contract::*;
use placed_trait::Placed;
use std::future::Future;
use store::{Counted, Map, Renamed, Set};

pub type Key = [u8; 32];

/// A sound a node is asked to write down: its blobs, what the params said to write it down with, and
/// where it is since when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Handed {
    pub sound: Vec<BlobId>,
    pub with: Config,
    pub node: Vec<u8>,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Kept {
    On(Handed) = 0,
    Over(Said) = 1,
}

pub const SOUNDS: Map<Key, Kept> = Map::new("sounds/");
pub const ON_NODE: Counted<Vec<u8>, (u64, Key)> = Counted::new("on/", "held/");
pub const COMPUTERS: Map<Vec<u8>, String> = Map::new("computers/");
const WAITING: Set<(Key, u64)> = Set::new("waiting/");
const TOLD: Set<(Key, ProgramId, Vec<u8>)> = Set::new("told/");
const NAMES: Renamed = Renamed::new("program-name/");
const OWN: &[Table] = &[
    SOUNDS.table(),
    ON_NODE.pairs_table(),
    ON_NODE.counts_table(),
    COMPUTERS.table(),
    WAITING.table(),
    TOLD.table(),
    NAMES.table(),
];

pub struct Transcripts;

impl Program for Transcripts {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Transcripts: placed_trait, transcripts_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["halo"];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[],
        halo: Some(Halo {
            grants: &[Capability::Process, Capability::Submit],
            targets: &["blobs"],
            optional: &[Capability::Upload],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Voice to text",
        says: "Writes down what voice messages say.",
        works_for: WorksFor::Network,
    });

    const TABLES: &'static [Table] =
        &joined::<{ OWN.len() + halo_queue::TABLES.len() }>(&[OWN, halo_queue::TABLES]);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Said { sounds } => said(ctx, sounds).map(Reply::Said),
        }
    }
}

impl transcripts_trait::Transcripts for Transcripts {
    fn write(ctx: &ExecCtx, sound: Vec<BlobId>, tell: Option<Vec<u8>>) -> Result<(), Error> {
        write(ctx, sound, tell)
    }

    fn said(ctx: &QueryCtx, sounds: Vec<Vec<BlobId>>) -> Result<Vec<Option<Open<Said>>>, Error> {
        said(ctx, sounds)
    }
}

impl Placed for Transcripts {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

impl Awaiting for Transcripts {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Write { sound, tell } => write(&ctx, sound, tell),
            Op::Written { key, said } => {
                let said =
                    (said.read()).ok_or_else(|| invalid("what a sound says does not read"))?;
                written(&ctx, key, said)
            }
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            #[allow(deprecated)]
            Op::Hear => Ok(()),
            Op::Computer { system } => computer(&ctx, system),
        }
    }
}

fn key_of(ctx: &QueryCtx, sound: &[BlobId]) -> Key {
    ctx.sha256(abi::encode(&sound.to_vec()))
}

fn said(ctx: &QueryCtx, sounds: Vec<Vec<BlobId>>) -> Result<Vec<Option<Open<Said>>>, Error> {
    if sounds.len() > MAX_PAGE as usize {
        return Err(invalid(format!(
            "Said answers at most {MAX_PAGE} sounds at once, and {} were named",
            sounds.len()
        )));
    }
    let says = |sound: &Vec<BlobId>| {
        let kept = SOUNDS.get(ctx, &key_of(ctx, sound))?;
        Ok(kept.map(|kept| match kept {
            Kept::On(_) => Said::Writing,
            Kept::Over(said) => said,
        }))
    };
    let said: Vec<Option<Said>> = sounds.iter().map(says).collect::<Result<_, Error>>()?;
    let needs_a_computer = |said: &Option<Said>| matches!(said, None | Some(Said::Unwritten(_)));
    let off = said.iter().any(needs_a_computer) && freest(ctx, &config(ctx)?.labels)?.is_none();
    let now = |said| match off && needs_a_computer(&said) {
        true => Some(Said::Off.into()),
        false => said.map(Open::from),
    };
    Ok(said.into_iter().map(now).collect())
}

fn write(ctx: &ExecCtx, sound: Vec<BlobId>, tell: Option<Vec<u8>>) -> Result<(), Error> {
    if sound.is_empty() {
        return Err(invalid(
            "a sound is named by the blobs its bytes are in, and none was named",
        ));
    }
    let key = key_of(ctx, &sound);
    let said = match SOUNDS.get(ctx, &key)? {
        Some(Kept::On(_)) => Said::Writing,
        Some(Kept::Over(said)) if !may_get_words(&said) => said,
        Some(Kept::Over(_)) | None => begun(ctx, key, sound)?,
    };
    let writing = said == Said::Writing;
    if let Some(op) = tell {
        let program = ctx.env().sending_program()?;
        if may_get_words(&said) {
            TOLD.insert(ctx, &(key, NAMES.stored(ctx, &program)?, op.clone()));
        }
        if !writing {
            told(ctx, program, op, &said);
        }
    }
    let called = matches!(ctx.env().cause, Cause::Call { .. });
    match called & writing {
        true => WAITING.insert(ctx, &(key, ctx.defer()?)),
        false => ctx.set_return_data(abi::encode(&Open::of(&said))),
    }
    Ok(())
}

/// Whether who asked for a sound may be told of it again: one that could not be written down is
/// tried again when anyone asks for it.
fn may_get_words(said: &Said) -> bool {
    matches!(said, Said::Writing | Said::Unwritten(_))
}

fn begun(ctx: &ExecCtx, key: Key, sound: Vec<BlobId>) -> Result<Said, Error> {
    let with = config(ctx)?;
    let Some(node) = freest(ctx, &with.labels)? else {
        SOUNDS.remove(ctx, &key);
        return Ok(Said::Off);
    };
    let since = ctx.env().height;
    ON_NODE.keep(ctx, &(node.clone(), (since, key)), true)?;
    let handed = Handed {
        sound,
        with,
        node,
        since,
    };
    SOUNDS.put(ctx, &key, &Kept::On(handed));
    Ok(Said::Writing)
}

fn freest(ctx: &QueryCtx, labels: &[String]) -> Result<Option<Vec<u8>>, Error> {
    let mut freest: Option<((u64, PlacementId), Vec<u8>)> = None;
    let mut after = None;
    loop {
        let (slots, next) = halo_queue::slots(ctx, after, MAX_PAGE)?;
        for halo_queue::Working { placement, terms } in slots {
            if !terms.takes(labels, None) {
                continue;
            }
            let holds = (ON_NODE.count(ctx, &placement.node)?, placement.id);
            if freest.as_ref().is_none_or(|(least, _)| holds < *least) {
                freest = Some((holds, placement.node));
            }
        }
        match next {
            Some(next) => after = Some(next),
            None => return Ok(freest.map(|(_, node)| node)),
        }
    }
}

fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs_role::Query::Program(ctx.env().program.clone());
    match ctx.query::<::programs_role::Query, ::programs_role::Reply>(programs, &asked)? {
        ::programs_role::Reply::Program {
            entry: Some(entry), ..
        } if !entry.params.is_empty() => decoded(PROGRAM, "Config", &entry.params),
        ::programs_role::Reply::Program { .. } => Ok(Config::default()),
        _ => Err(wrong_state("programs answered Program with another reply")),
    }
}

fn written(ctx: &ExecCtx, key: Key, said: Said) -> Result<(), Error> {
    let Some(Kept::On(handed)) = SOUNDS.get(ctx, &key)? else {
        return Err(not_found(format!(
            "no node is writing sound {} down",
            abi::hex(&key)
        )));
    };
    if ctx.env().signer()? != handed.node {
        return Err(unauthorized(format!(
            "sound {} is said of by the node it is on alone",
            abi::hex(&key)
        )));
    }
    if matches!(said, Said::Writing | Said::Off) {
        return Err(invalid(
            "a node says what became of a sound once it is over",
        ));
    }
    left(ctx, key, &handed)?;
    SOUNDS.put(ctx, &key, &Kept::Over(said.clone()));
    over(ctx, key, &said)
}

fn left(ctx: &ExecCtx, key: Key, handed: &Handed) -> Result<(), Error> {
    ON_NODE.keep(ctx, &(handed.node.clone(), (handed.since, key)), false)
}

fn over(ctx: &ExecCtx, key: Key, said: &Said) -> Result<(), Error> {
    for waiting in WAITING.scan(ctx, WAITING.prefix_of(&key))? {
        WAITING.remove(ctx, &waiting);
        ctx.resolve(waiting.1, Ok(abi::encode(&Open::of(said))))?;
    }
    for asked in TOLD.scan(ctx, TOLD.prefix_of(&key))? {
        if !may_get_words(said) {
            TOLD.remove(ctx, &asked);
        }
        let (_, program, op) = asked;
        told(ctx, NAMES.now(ctx, &program)?, op, said);
    }
    Ok(())
}

fn told(ctx: &ExecCtx, program: ProgramId, mut op: Vec<u8>, said: &Said) {
    op.extend(abi::encode(&Open::of(said)));
    ctx.emit_raw(program, op, Sent::Wanted);
}

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let (handed_on, more) = match halo_queue::placed_on(ctx, &node)? {
        Some(_) => (Vec::new(), false),
        None => {
            COMPUTERS.remove(ctx, &node);
            let limit = limit.clamp(1, MAX_PAGE.into());
            let held = ON_NODE.pairs().prefix_of(&node).limit(limit + 1);
            let mut held = ON_NODE.pairs().scan(ctx, held)?;
            let more = held.len() as u64 > limit;
            held.truncate(limit as usize);
            (held, more)
        }
    };
    for (_, (_, key)) in handed_on {
        let Some(Kept::On(handed)) = SOUNDS.get(ctx, &key)? else {
            return Err(wrong_state(format!(
                "sound {} is on no node",
                abi::hex(&key)
            )));
        };
        left(ctx, key, &handed)?;
        let said = begun(ctx, key, handed.sound)?;
        if said != Said::Writing {
            over(ctx, key, &said)?;
        }
    }
    halo_queue::lost_on(ctx, more, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&more));
    Ok(())
}

fn computer(ctx: &ExecCtx, system: String) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(unauthorized(format!(
            "a node this program is placed on says what computer it is, and {} is none",
            abi::hex(&node)
        )));
    }
    COMPUTERS.put(ctx, &node, &system);
    Ok(())
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let sound = |key: &Key| vec![field("sound", Value::Hash(key.to_vec()))];
    let (title, fields) = match op {
        Op::Write { .. } => ("Write a sound down", Vec::new()),
        Op::Written { key, said } => match said.read() {
            Some(Said::Words(_)) => ("A sound is written down", sound(key)),
            Some(Said::Nothing) => ("Nobody speaks in a sound", sound(key)),
            Some(Said::Unwritten(_)) => ("A sound was not written down", sound(key)),
            Some(Said::Writing | Said::Off) | None => ("Say what became of a sound", sound(key)),
        },
        Op::Lost { node, limit } => (
            "Hand on the sounds a computer left",
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
        #[allow(deprecated)]
        Op::Hear => (
            "Do nothing: halo tells transcripts of its computers by itself",
            Vec::new(),
        ),
        Op::Computer { system } => (
            "Say what kind of computer this is",
            vec![field("system", Value::text(system))],
        ),
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}
