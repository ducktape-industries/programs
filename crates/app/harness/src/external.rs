//! Conversations an agent keeps itself, outside harness: it opens one (`OpenExternal`) and records
//! its frames and what it is forming now (`Record`), and harness keeps and shows them as its own
//! but runs no model turn for them. While an agent harness doesn't run keeps one open, harness
//! writes down the answers it owes (`owed.rs`), which it reads there and gives with its own key.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, wrong_state};
use identity_contract::{AccountNumber, Face, Kind, Standing, face_of};
use store::Set;

use crate::agents::{Agent, thread};
use crate::conversations::{Opening, open};
use crate::gate::Act;
use crate::state::{OPEN_BY_AGENT, TALLIES, THREADS, TOPICS};
use crate::{Asking, Body, Configured, ListedSetup, Partial, Tally, ThreadRow};

pub(crate) const EXTERNAL: Set<u64> = Set::new("external/");
pub(crate) const EXTERNAL_AGENTS: Set<AccountNumber> = Set::new("external-agent/");

pub(crate) fn is_external(ctx: &QueryCtx, thread: u64) -> bool {
    EXTERNAL.has(ctx, &thread)
}

pub(crate) fn keeps_conversations(ctx: &QueryCtx, number: AccountNumber) -> bool {
    EXTERNAL_AGENTS.has(ctx, &number)
}

/// The newest conversation an agent keeps itself and has not closed.
pub(crate) fn open_one(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<u64>, Error> {
    if !keeps_conversations(ctx, agent) {
        return Ok(None);
    }
    let open = OPEN_BY_AGENT.pairs();
    let newest_first = || open.prefix_of(&agent).limit(1);
    let mut next = newest_first();
    while let Some(key) = open.scan(ctx, next)?.pop() {
        let id = u64::MAX - key.1;
        if is_external(ctx, id) {
            return Ok(Some(id));
        }
        next = newest_first().after(open.key(&key));
    }
    Ok(None)
}

fn keeper(face: Face) -> (Agent, Standing) {
    let (manager, standing) = match face.kind {
        Kind::Program {
            manager, standing, ..
        } => (manager, standing),
        Kind::User | Kind::Foreign { .. } | Kind::System(_) => (face.number, Standing::Active),
    };
    let agent = Agent {
        number: face.number,
        name: face.called(),
        manager,
        path: String::new(),
    };
    (agent, standing)
}

pub(crate) fn set_up(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<ListedSetup>, Error> {
    if !keeps_conversations(ctx, number) {
        return Ok(None);
    }
    let Some(face) = face_of(ctx, number)? else {
        return Ok(None);
    };
    let (agent, standing) = keeper(face);
    Ok(Some(ListedSetup {
        agent: agent.number,
        manager: agent.manager,
        standing,
        path: agent.path,
        configured: Configured::External,
    }))
}

pub(crate) fn begun(ctx: &ExecCtx, row: &ThreadRow) {
    EXTERNAL.insert(ctx, &row.id);
    EXTERNAL_AGENTS.insert(ctx, &row.agent);
}

pub(crate) fn open_external(
    ctx: &ExecCtx,
    number: AccountNumber,
    place: String,
    topic: String,
) -> Result<(), Error> {
    let Some(face) = face_of(ctx, number)? else {
        return Err(not_found(format!("no account {number}")));
    };
    let (agent, _) = keeper(face);
    if !crate::gate::sent_by_agent(ctx, number) {
        crate::gate::stewarded(ctx, number, None, Act::Run)?;
    }
    let mut row = open(ctx, &agent, place, &Opening::External)?;
    row.last_height = ctx.env().height;
    row.last_time = ctx.env().time;
    THREADS.put(ctx, &row.id, &row);
    TALLIES.put(ctx, &row.id, &Tally::default());
    let has_topic = !topic.is_empty();
    if has_topic {
        TOPICS.put(ctx, &row.id, &topic);
    }
    ctx.set_return_data(abi::encode(&row.id));
    Ok(())
}

pub(crate) fn kept_outside(ctx: &ExecCtx, id: u64) -> Result<ThreadRow, Error> {
    let row = thread(ctx, id)?;
    if !is_external(ctx, id) {
        return Err(wrong_state(format!(
            "conversation {id} is one harness runs: only a conversation its agent keeps outside harness (OpenExternal) takes Record"
        )));
    }
    if row.closed {
        return Err(wrong_state(format!("conversation {id} is closed")));
    }
    if !crate::gate::sent_by_agent(ctx, row.agent) {
        crate::gate::stewarded(ctx, row.agent, Some(row.manager), Act::SpeakAsTheAgent)?;
    }
    Ok(row)
}

fn recordable(body: &Body) -> Result<(), Error> {
    match body {
        Body::Post { .. }
        | Body::Turn { .. }
        | Body::Refused { .. }
        | Body::Result { .. }
        | Body::Notice { .. } => Ok(()),
        #[allow(deprecated)]
        Body::Compaction { .. }
        | Body::Light { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Heard { .. }
        | Body::Harness { .. } => Err(invalid(
            "a recorded frame is a post, a turn, a refusal, a result or a notice: summaries, receipts, arrivals and reads name harness's own calls and blobs, a heard input is harness's own reading of the place it was said in, a harness notice is harness's own word, and light inputs are retired",
        )),
    }
}

pub(crate) fn record(
    ctx: &ExecCtx,
    id: u64,
    from: u64,
    bodies: Vec<Body>,
    forming: Option<Partial>,
) -> Result<(), Error> {
    let mut row = kept_outside(ctx, id)?;
    if row.frames != from {
        return Err(wrong_state(format!(
            "conversation {id} holds {} frames, not {from}",
            row.frames
        )));
    }
    for body in &bodies {
        recordable(body)?;
    }
    for body in bodies {
        if let Body::Turn { usage, .. } = &body {
            crate::tallies::turned(ctx, id, usage)?;
        }
        crate::turns::append(ctx, &mut row, body)?;
    }
    row.asking = match forming {
        Some(partial) => {
            crate::replies::fresh(ctx, id, &partial)?;
            Asking::Running
        }
        None => {
            crate::replies::clear(ctx, id)?;
            Asking::Idle
        }
    };
    THREADS.put(ctx, &id, &row);
    Ok(())
}

pub(crate) fn closing(ctx: &ExecCtx, row: &mut ThreadRow) -> Result<(), Error> {
    if !is_external(ctx, row.id) {
        return Ok(());
    }
    crate::replies::clear(ctx, row.id)?;
    crate::gateways::forget(ctx, row.id);
    row.asking = Asking::Idle;
    crate::owed::closing_outside(ctx, row)
}
