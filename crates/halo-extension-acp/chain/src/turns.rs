//! A turn from the request to its end. One that goes on in a talk is handed to the computer the talk began
//! on, and any other waits until a computer with a command for it takes it. From then on the word of that
//! computer counts. It is begun once: from `Began` on it only ends, by what the computer says or by the
//! computer going away. Before that it also ends where the command it was handed to is its agent's no more,
//! of which a computer that is off says nothing: whoever asked for it asks anew then.
use ::program::{
    Ctx, Error, ExecCtx, QueryCtx, decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::BlobId;
use abi::role::halo::MAX_PAGE;
use halo_queue::{Call, Delivery, End, Queue};
use harness_provider_trait::Request;
use model_wire::{Block, sse};

use crate::commands::{self, Place, Stands, stands};
use crate::plans;
use crate::{
    Event, FIRST_WORDS, HOMES, Handed, Op, PROGRAM, RETURNED, SESSIONS, STOPPING, Session, Stage,
    TOLD, TURNS, Talk, Turn, UNDER_WAY, Wanted, questions, staying,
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

/// The turn of this number a computer has.
fn open(ctx: &QueryCtx, id: u64) -> Result<Option<(Call, Turn)>, Error> {
    Ok(halo_queue::call_of(ctx, id)?.zip(TURNS.get(ctx, &id)?))
}

/// The open turn a computer speaks of, which is on that computer.
pub(crate) fn mine(ctx: &ExecCtx, id: u64) -> Result<(Call, Turn), Error> {
    let (call, turn) = open(ctx, id)?.ok_or_else(|| not_found(format!("turn {id} is over")))?;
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
    ForThis {
        wanted: Wanted,
        place: Box<Place>,
        begins_a_talk: bool,
    },
    /// Nothing: the turn waits for another computer or for a person, or waits no more.
    ForNothingHere,
    /// It ends the turn. What a turn is refused for may come about only while it waits.
    InVain(String),
    /// It ends the turn, so that it is asked for anew: the command it was handed to is its agent's no more.
    ForWhoAsksAnew(Call),
}

/// A turn that waits for a computer, and where it runs.
fn waiting(ctx: &QueryCtx, id: u64) -> Result<Option<(Wanted, Stands)>, Error> {
    let Some(waiting) = halo_queue::waiting(ctx, id)? else {
        return Ok(None);
    };
    let wanted: Wanted = decoded(PROGRAM, "Wanted", &waiting.ask)?;
    let stands = stands(ctx, wanted.agent, &wanted.provider, Some(&wanted.talk))?;
    Ok(Some((wanted, stands)))
}

fn waits(ctx: &QueryCtx, id: u64, node: &[u8]) -> Result<Waits, Error> {
    let Some((wanted, stands)) = waiting(ctx, id)? else {
        let left = open(ctx, id)?;
        return Ok(match left {
            Some((call, turn)) if is_left(ctx, &call, &turn)? => Waits::ForWhoAsksAnew(call),
            Some(_) | None => Waits::ForNothingHere,
        });
    };
    let begins_a_talk = matches!(stands, Stands::AnyOf { .. });
    let places = match stands {
        Stands::At(place) => vec![*place],
        Stands::AnyOf { places, .. } => places,
        Stands::Awaits(_) => Vec::new(),
        Stands::Refused(why) => return Ok(Waits::InVain(why)),
    };
    let here = places.into_iter().filter(|place| place.node == node);
    Ok(match here.max_by_key(|place| place.command.at) {
        Some(place) => Waits::ForThis {
            wanted,
            place: Box::new(place),
            begins_a_talk,
        },
        None => Waits::ForNothingHere,
    })
}

/// Whether a turn that has not begun may not begin any more: the command it was handed to is taken back,
/// or its agent is another person's now, is paused, or runs on nobody's computer.
fn is_left(ctx: &QueryCtx, call: &Call, turn: &Turn) -> Result<bool, Error> {
    let waits_to_begin = turn.stage == Stage::Handed;
    if !waits_to_begin {
        return Ok(false);
    }
    let handed = handed_of(call)?;
    let is_its_agents =
        commands::is_its_agents(ctx, &call.node, handed.agent, handed.by, &handed.command)?;
    Ok(!is_its_agents)
}

/// Ends such a turn as lost with its computer, which has whoever asked for it ask anew.
async fn lose(ctx: &Ctx, call: &Call) -> Result<(), Error> {
    over(ctx, call)?;
    let why = format!(
        "the command turn {} was handed to on computer {} is its agent's no more",
        call.id,
        abi::hex(&call.node)
    );
    halo_queue::lose(ctx, call.id, why).await
}

/// The one computer that may take a waiting turn, where there is just one.
pub(crate) fn waits_for(ctx: &QueryCtx, id: u64) -> Result<Option<Vec<u8>>, Error> {
    let Some((_, stands)) = waiting(ctx, id)? else {
        return Ok(None);
    };
    Ok(stands.one_computer().map(<[u8]>::to_vec))
}

pub(crate) fn takes(ctx: &QueryCtx, node: &[u8], ids: Vec<u64>) -> Result<Vec<u64>, Error> {
    let mut takes = Vec::new();
    for id in ids {
        match waits(ctx, id, node)? {
            Waits::ForThis { .. } | Waits::InVain(_) | Waits::ForWhoAsksAnew(_) => {
                takes.push(id);
            }
            Waits::ForNothingHere => {}
        }
    }
    Ok(takes)
}

pub(crate) async fn take(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    match waits(ctx, id, &node)? {
        Waits::ForThis {
            wanted,
            place,
            begins_a_talk,
        } => {
            if begins_a_talk {
                HOMES.put(ctx, &wanted.agent, &node);
            }
            let handed = handed_by(ctx, wanted, &place)?;
            halo_queue::assign_untimed_as(ctx, id, node, handed)
                .await
                .map(drop)
        }
        Waits::InVain(why) => {
            TURNS.remove(ctx, &id);
            halo_queue::fail_queued(ctx, id, why).await
        }
        Waits::ForWhoAsksAnew(call) => lose(ctx, &call).await,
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
    if is_left(ctx, &call, &turn)? {
        return Err(wrong_state(format!(
            "the command turn {id} was handed to is its agent's no more: End it, and it is asked for anew"
        )));
    }
    let handed = handed_of(&call)?;
    let Talk { name, session } = talk;
    let talk = (turn.agent, name);
    let before = SESSIONS.get(ctx, &talk)?;
    staying::begins(ctx, &call, &handed, &talk.1, before.as_ref())?;
    let session = Session {
        session,
        command: handed.command,
        node: call.node,
    };
    if before.as_ref() != Some(&session) {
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
    for event in &events {
        if let Some(call) = took_the_result_of(event) {
            let_go_of_a_call(ctx, event.id, call);
        }
    }
    halo_queue::events_untimed(ctx, events).await
}

fn took_the_result_of(event: &Event) -> Option<String> {
    let said = model_wire::event_data(&event.data)?;
    match serde_json::from_str(&said).ok()? {
        model_wire::Event::Had { call } => Some(call),
        _ => None,
    }
}

fn let_go_of_a_call(ctx: &ExecCtx, id: u64, call: String) {
    halo_queue::let_go_of_a_part(ctx, id, &call);
    let of_the_turn = (id, call);
    RETURNED.remove(ctx, &of_the_turn);
    UNDER_WAY.remove(ctx, &of_the_turn);
}

pub(crate) fn returned(
    ctx: &ExecCtx,
    delivery: &Delivery,
    call: String,
    result: Vec<BlobId>,
) -> Result<(), Error> {
    let id = halo_queue::open_call(ctx, delivery)?;
    halo_queue::hold_for_a_part(ctx, id, &call, &result)?;
    RETURNED.put(ctx, &(id, call), &result);
    Ok(())
}

pub(crate) fn goes_on_without(
    ctx: &ExecCtx,
    delivery: &Delivery,
    call: String,
) -> Result<(), Error> {
    let of_the_turn = (halo_queue::open_call(ctx, delivery)?, call);
    if !RETURNED.has(ctx, &of_the_turn) {
        UNDER_WAY.insert(ctx, &of_the_turn);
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

pub(crate) fn is_interrupted(ctx: &QueryCtx, id: u64, has_worked: bool) -> Result<bool, Error> {
    let open = halo_queue::call_of(ctx, id)?;
    Ok(open.is_some_and(|call| {
        asker_trait::interrupts(ctx, &call.requester, call.delivery, has_worked)
    }))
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
    if is_left(ctx, &call, &turn)? {
        return lose(ctx, &call).await;
    }
    FIRST_WORDS.remove(ctx, &id);
    if let Some(name) = forgets {
        SESSIONS.remove(ctx, &(turn.agent, name));
    }
    answered(ctx, &call, last, events, answer).await
}

pub(crate) async fn stays_open(
    ctx: &Ctx,
    id: u64,
    last: Vec<Event>,
    events: u64,
    answer: Vec<u8>,
    kept: Vec<u8>,
) -> Result<(), Error> {
    let (call, _) = mine(ctx, id)?;
    staying::rests(ctx, &call, &handed_of(&call)?, kept)?;
    FIRST_WORDS.remove(ctx, &id);
    answered(ctx, &call, last, events, answer).await
}

async fn answered(
    ctx: &Ctx,
    call: &Call,
    last: Vec<Event>,
    events: u64,
    answer: Vec<u8>,
) -> Result<(), Error> {
    let id = call.id;
    if !last.is_empty() {
        halo_queue::events_untimed(ctx, last).await?;
    }
    halo_queue::end(ctx, id, events, End::Complete(answer)).await?;
    if halo_queue::call_of(ctx, id)?.is_some() {
        return Err(invalid(format!(
            "turn {id} said fewer events than the {events} its end counts"
        )));
    }
    over(ctx, call).map(drop)
}

/// Lets go of all that stood for a turn, whoever ended it, and of the talk it began where its agent had
/// said nothing yet. Answers the number that names its command on its computer.
fn over(ctx: &ExecCtx, call: &Call) -> Result<u64, Error> {
    let id = call.id;
    let mut started_by = id;
    if let Some(turn) = TURNS.get(ctx, &id)? {
        started_by = staying::ends(ctx, call, turn.agent)?;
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
    Ok(started_by)
}

pub(crate) async fn withdrawn(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    let id = halo_queue::open_call(ctx, &delivery)?;
    match halo_queue::call_of(ctx, id)? {
        Some(call) => {
            let started_by = over(ctx, &call)?;
            STOPPING.insert(ctx, &(call.node, started_by));
        }
        None => TURNS.remove(ctx, &id),
    }
    halo_queue::withdraw_delivering(ctx, &delivery)
        .await
        .map(drop)
}

pub(crate) fn stopped(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    staying::stopped(ctx, &node, id)?;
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
        more |= staying::lost(ctx, &node, limit)?;
    }
    halo_queue::lost_on(ctx, more, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&more));
    Ok(())
}
