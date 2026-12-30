//! A turn from the request to its end, by the word of the computer it is on. It is begun once: from
//! `Began` on it only ends, by what the computer says or by the computer going away.
use ::program::{
    Ctx, Error, ExecCtx, QueryCtx, decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::BlobId;
use abi::role::halo::MAX_PAGE;
use halo_queue::{Call, Delivery, End, Queue};
use model_wire::{Block, sse};

use crate::{
    Event, FIRST_WORDS, Handed, Op, PROGRAM, RETURNED, Remembered, STOPPING, Stage, TALKS, TOLD,
    TURNS, Talk, Turn, UNDER_WAY, questions, ties,
};

/// One event of an answer as it goes to whoever asked, `said` in the words of the harness wire.
pub fn event(id: u64, seq: u64, said: &model_wire::Event) -> Event {
    let said = sse(said);
    let data = said.strip_suffix('\n').unwrap_or(&said).as_bytes().to_vec();
    Event { id, seq, data }
}

/// The first event of every answer, which stands on the chain before the command is told anything: who
/// asked reads by it that the turn has begun. It says nothing, so the computer's own events go on from
/// the second and their blocks from place 1.
pub fn begins(id: u64) -> Event {
    let says_nothing = model_wire::Event::Block {
        index: 0,
        block: Block::Unknown,
    };
    event(id, 0, &says_nothing)
}

pub(crate) fn handed_of(call: &Call) -> Result<Handed, Error> {
    decoded(PROGRAM, "Handed", &call.ask)
}

/// The open turn a computer speaks of, which is on that computer.
pub(crate) fn mine(ctx: &ExecCtx, id: u64) -> Result<(Call, Turn), Error> {
    let open = halo_queue::call_of(ctx, id)?.zip(TURNS.get(ctx, &id)?);
    let (call, turn) = open.ok_or_else(|| not_found(format!("turn {id} is over")))?;
    match ctx.env().signer()? == call.node {
        true => Ok((call, turn)),
        false => Err(unauthorized(format!(
            "turn {id} is said of by the computer it is on alone"
        ))),
    }
}

pub(crate) async fn asked(ctx: &Ctx, body: Vec<BlobId>, delivery: Delivery) -> Result<(), Error> {
    if delivery.whole() {
        return Err(invalid(
            "a turn is answered as it goes on: ask for it with Delivery::Events or Delivery::Batches",
        ));
    }
    let agent = ctx.sender_account()?;
    let tie = ties::runs_by(ctx, agent)?;
    let handed = Handed {
        agent,
        command: tie.command,
        by: tie.by,
        questions_allowed: tie.questions_allowed,
        since: tie.since,
        body: body.clone(),
    };
    let queue = Queue {
        ask: abi::encode(&handed),
        delivery,
        wait: None,
        unclaimed: None,
    };
    let never_expires = |_| ();
    let id = halo_queue::queue_to(ctx, queue, Some(tie.node), never_expires).await?;
    halo_queue::hold(ctx, id, &body)?;
    let stage = Stage::Handed;
    TURNS.put(ctx, &id, &Turn { agent, stage });
    Ok(())
}

pub(crate) fn has_begun(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let turn = TURNS.get(ctx, &id)?;
    Ok(turn.is_some_and(|turn| turn.stage != Stage::Handed))
}

pub(crate) async fn began(ctx: &Ctx, id: u64, talk: Talk) -> Result<(), Error> {
    let (call, turn) = mine(ctx, id)?;
    if turn.stage != Stage::Handed {
        return Err(wrong_state(format!("turn {id} has begun already")));
    }
    let Talk { name, session } = talk;
    let since = handed_of(&call)?.since;
    let talk = (turn.agent, name);
    let known = TALKS.get(ctx, &talk)?;
    if known.is_none_or(|known| known.session != session) {
        FIRST_WORDS.put(ctx, &id, &talk.1);
    }
    TALKS.put(ctx, &talk, &Remembered { session, since });
    let stage = Stage::Begun;
    TURNS.put(ctx, &id, &Turn { stage, ..turn });
    halo_queue::events_untimed(ctx, vec![begins(id)]).await
}

pub(crate) async fn events(ctx: &Ctx, events: Vec<Event>) -> Result<(), Error> {
    let mut ids: Vec<u64> = events.iter().map(|event| event.id).collect();
    ids.dedup();
    for id in ids {
        let (_, turn) = mine(ctx, id)?;
        if turn.stage != Stage::Begun {
            return Err(wrong_state(format!("turn {id} says nothing now")));
        }
        FIRST_WORDS.remove(ctx, &id);
    }
    halo_queue::events_untimed(ctx, events).await
}

pub(crate) fn returned(
    ctx: &ExecCtx,
    delivery: &Delivery,
    call: String,
    result: Vec<BlobId>,
) -> Result<(), Error> {
    let id = halo_queue::open_call(ctx, delivery)?;
    let of_the_turn = (id, call);
    if UNDER_WAY.has(ctx, &of_the_turn) {
        return Err(wrong_state(format!(
            "turn {id} goes on without the result of call {}",
            of_the_turn.1
        )));
    }
    halo_queue::hold(ctx, id, &result)?;
    RETURNED.put(ctx, &of_the_turn, &result);
    Ok(())
}

pub(crate) fn what_returned(
    ctx: &QueryCtx,
    id: u64,
    calls: Vec<String>,
) -> Result<Vec<Option<Vec<BlobId>>>, Error> {
    let of_each = calls.into_iter();
    of_each.map(|call| RETURNED.get(ctx, &(id, call))).collect()
}

pub(crate) fn under_way(ctx: &ExecCtx, id: u64, call: String) -> Result<(), Error> {
    mine(ctx, id)?;
    let of_the_turn = (id, call);
    if RETURNED.has(ctx, &of_the_turn) {
        return Err(wrong_state(format!(
            "the result of call {} is here",
            of_the_turn.1
        )));
    }
    UNDER_WAY.insert(ctx, &of_the_turn);
    Ok(())
}

pub(crate) async fn end(
    ctx: &Ctx,
    id: u64,
    last: Vec<Event>,
    events: u64,
    answer: Vec<u8>,
    forgets: Option<String>,
) -> Result<(), Error> {
    let (call, turn) = mine(ctx, id)?;
    FIRST_WORDS.remove(ctx, &id);
    if let Some(name) = forgets {
        TALKS.remove(ctx, &(turn.agent, name));
    }
    if !last.is_empty() {
        halo_queue::events_untimed(ctx, last).await?;
    }
    halo_queue::end(ctx, id, events, End::Complete(answer)).await?;
    if halo_queue::call_of(ctx, id)?.is_some() {
        return Err(invalid(format!(
            "turn {id} said fewer events than the {events} its end counts"
        )));
    }
    over(ctx, &call)
}

/// Lets go of all that stood for a turn, whoever ended it, and of the talk it began where its agent had
/// said nothing yet.
fn over(ctx: &ExecCtx, call: &Call) -> Result<(), Error> {
    let id = call.id;
    if let Some(turn) = TURNS.get(ctx, &id)? {
        questions::over(ctx, id, &turn.stage);
        if let Some(name) = FIRST_WORDS.get(ctx, &id)? {
            TALKS.remove(ctx, &(turn.agent, name));
        }
    }
    FIRST_WORDS.remove(ctx, &id);
    TURNS.remove(ctx, &id);
    TOLD.remove(ctx, &(call.node.clone(), id));
    for (returned, _) in RETURNED.scan(ctx, RETURNED.prefix_of(&id))? {
        RETURNED.remove(ctx, &returned);
    }
    for under_way in UNDER_WAY.scan(ctx, UNDER_WAY.prefix_of(&id))? {
        UNDER_WAY.remove(ctx, &under_way);
    }
    Ok(())
}

pub(crate) async fn withdrawn(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    let id = halo_queue::open_call(ctx, &delivery)?;
    if let Some(call) = halo_queue::call_of(ctx, id)? {
        STOPPING.insert(ctx, &(call.node.clone(), id));
        over(ctx, &call)?;
    }
    halo_queue::withdraw_delivering(ctx, &delivery)
        .await
        .map(drop)
}

pub(crate) fn stopped(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    STOPPING.remove(ctx, &(node, id));
    Ok(())
}

pub(crate) async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let (left, mut more) = halo_queue::left_by(ctx, &node, limit)?;
    for id in left {
        if let Some(call) = halo_queue::call_of(ctx, id)? {
            over(ctx, &call)?;
        }
        halo_queue::lose_left(ctx, &node, id).await?;
    }
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        let limit = limit.clamp(1, u64::from(MAX_PAGE));
        let page = STOPPING.prefix_of(&node).limit(limit + 1);
        let stopping = STOPPING.scan(ctx, page)?;
        more |= stopping.len() as u64 > limit;
        for stopping in stopping.iter().take(limit as usize) {
            STOPPING.remove(ctx, stopping);
        }
    }
    halo_queue::lost_on(ctx, more, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&more));
    Ok(())
}

pub(crate) fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::hear_lost(ctx, &lost)
}
