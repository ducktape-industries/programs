//! A turn from the request to its end. One that goes on in a talk is handed to the computer the talk began
//! on, and any other waits until a computer with a command for it takes it. From then on the word of that
//! computer counts. It is begun once: from `Began` on it only ends, by what the computer says or by the
//! computer going away.
use ::program::{
    Ctx, Error, ExecCtx, QueryCtx, decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::BlobId;
use abi::role::halo::MAX_PAGE;
use halo_queue::{Call, Delivery, End, Queue};
use harness_provider_trait::Request;
use model_wire::{Block, sse};

use crate::commands::{Place, Stands, stands};
use crate::plans;
use crate::{
    Event, FIRST_WORDS, Handed, Op, PROGRAM, RETURNED, SESSIONS, STOPPING, Session, Stage, TOLD,
    TURNS, Talk, Turn, UNDER_WAY, Wanted, questions,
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

fn handed_by(ctx: &QueryCtx, wanted: Wanted, place: &Place) -> Result<Vec<u8>, Error> {
    let Wanted {
        agent,
        provider,
        body,
        ..
    } = wanted;
    Ok(abi::encode(&Handed {
        agent,
        provider,
        command: place.command.name.clone(),
        by: place.command.by,
        questions_allowed: questions::are_allowed(ctx, agent, place)?,
        body,
    }))
}

pub(crate) async fn asked(ctx: &Ctx, request: Request) -> Result<(), Error> {
    let Request {
        provider,
        talk,
        body,
        delivery,
        ..
    } = request;
    if delivery.whole() {
        return Err(invalid(
            "a turn is answered as it goes on: ask for it with Delivery::Events or Delivery::Batches",
        ));
    }
    let talk = talk.ok_or_else(|| invalid("a turn names the talk it goes on in"))?;
    let agent = ctx.sender_account()?;
    let stands = stands(ctx, agent, &provider, Some(&talk))?;
    let wanted = Wanted {
        agent,
        provider,
        talk,
        body: body.clone(),
    };
    let id = match stands {
        Stands::Refused(why) => return Err(wrong_state(why)),
        Stands::At(place) => {
            let queue = Queue {
                ask: handed_by(ctx, wanted, &place)?,
                delivery,
                wait: None,
                unclaimed: None,
            };
            let never_expires = |_| ();
            halo_queue::queue_to(ctx, queue, Some(place.node), never_expires).await?
        }
        Stands::AnyOf { .. } | Stands::Awaits(_) => {
            halo_queue::queue_untimed(ctx, abi::encode(&wanted), delivery).await?
        }
    };
    halo_queue::hold(ctx, id, &body)?;
    let stage = Stage::Handed;
    TURNS.put(ctx, &id, &Turn { agent, stage });
    Ok(())
}

/// What a computer that asks after a waiting turn has to do with it.
enum Waits {
    /// It takes the turn, by this command. Of two that fit, the one approved last.
    ForThis(Wanted, Box<Place>),
    /// Nothing: the turn waits for another computer or for a person, or waits no more.
    ForNothingHere,
    /// It ends the turn. What a turn is refused for may come about only while it waits.
    InVain(String),
}

fn waits(ctx: &QueryCtx, id: u64, node: &[u8]) -> Result<Waits, Error> {
    let Some(waiting) = halo_queue::waiting(ctx, id)? else {
        return Ok(Waits::ForNothingHere);
    };
    let wanted: Wanted = decoded(PROGRAM, "Wanted", &waiting.ask)?;
    let places = match stands(ctx, wanted.agent, &wanted.provider, Some(&wanted.talk))? {
        Stands::At(place) => vec![*place],
        Stands::AnyOf { places, .. } => places,
        Stands::Awaits(_) => Vec::new(),
        Stands::Refused(why) => return Ok(Waits::InVain(why)),
    };
    let here = places.into_iter().filter(|place| place.node == node);
    Ok(match here.max_by_key(|place| place.command.at) {
        Some(place) => Waits::ForThis(wanted, Box::new(place)),
        None => Waits::ForNothingHere,
    })
}

pub(crate) fn takes(ctx: &QueryCtx, node: &[u8], ids: Vec<u64>) -> Result<Vec<u64>, Error> {
    let mut takes = Vec::new();
    for id in ids {
        match waits(ctx, id, node)? {
            Waits::ForThis(..) | Waits::InVain(_) => takes.push(id),
            Waits::ForNothingHere => {}
        }
    }
    Ok(takes)
}

pub(crate) async fn take(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    match waits(ctx, id, &node)? {
        Waits::ForThis(wanted, place) => {
            let handed = handed_by(ctx, wanted, &place)?;
            halo_queue::assign_untimed_as(ctx, id, node, handed)
                .await
                .map(drop)
        }
        Waits::InVain(why) => {
            TURNS.remove(ctx, &id);
            halo_queue::fail_queued(ctx, id, why).await
        }
        Waits::ForNothingHere => Err(wrong_state(format!(
            "turn {id} waits for no command on computer {}: another took it, or it is over, or nothing approved there fits it",
            abi::hex(&node)
        ))),
    }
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
    let session = Session {
        session,
        command: handed_of(&call)?.command,
        node: call.node,
    };
    let talk = (turn.agent, name);
    if SESSIONS.get(ctx, &talk)?.as_ref() != Some(&session) {
        FIRST_WORDS.put(ctx, &id, &talk.1);
    }
    SESSIONS.put(ctx, &talk, &session);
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
    halo_queue::hold(ctx, id, &result)?;
    RETURNED.put(ctx, &(id, call), &result);
    Ok(())
}

pub(crate) fn goes_on_without(
    ctx: &ExecCtx,
    delivery: &Delivery,
    calls: Vec<String>,
) -> Result<(), Error> {
    let id = halo_queue::open_call(ctx, delivery)?;
    for call in calls {
        let of_the_turn = (id, call);
        if !RETURNED.has(ctx, &of_the_turn) {
            UNDER_WAY.insert(ctx, &of_the_turn);
        }
    }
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

pub(crate) fn is_enough(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let open = halo_queue::call_of(ctx, id)?;
    Ok(open.is_some_and(|call| asker_trait::enough(ctx, &call.requester, call.delivery)))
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
        SESSIONS.remove(ctx, &(turn.agent, name));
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
        if turn.stage != Stage::Handed {
            plans::used(ctx, call)?;
        }
        if let Some(name) = FIRST_WORDS.get(ctx, &id)? {
            SESSIONS.remove(ctx, &(turn.agent, name));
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
    match halo_queue::call_of(ctx, id)? {
        Some(call) => {
            STOPPING.insert(ctx, &(call.node.clone(), id));
            over(ctx, &call)?;
        }
        None => TURNS.remove(ctx, &id),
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
