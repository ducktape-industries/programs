//! Requests whose words stand encrypted (`contract::talk`): who may ask one, which of them an app of a
//! person's has to tell, by which key and to which computer, and that what lands of one is encrypted under
//! the key its talk has now. A computer that lands anything else is refused as it does, since whoever
//! asked would refuse it once the call is over and its answer lost.
use ::program::ProgramId;
use contract::talk::{Asks, At, Own, OwnRound, Telling};
use harness_provider_trait::Lookup;
use sealed_words::is_item;

use super::*;

const OWN: Map<u64, AccountNumber> = Map::new("own/");
const OWN_OF: Set<(AccountNumber, u64)> = Set::new("own-of/");

pub(super) const TABLES: &[Table] = &[OWN.table(), OWN_OF.table()];

/// `own` as it goes into the ask of a request, whose sender has to be the program that runs the agent, as
/// that agent: a person's app gives the words it names to whoever answers.
pub(super) fn ask(
    ctx: &ExecCtx,
    own: Own,
    looks_up: Option<Lookup>,
    delivery: &Delivery,
) -> Result<OwnAsk, Error> {
    let sender = ctx.env().sending_program()?;
    let is_its_agents = identity_role::asker(ctx)? == Some(own.agent);
    if !is_its_agents || !identity_role::is_run_by(ctx, own.agent, &sender)? {
        return Err(unauthorized(format!(
            "{sender} asks this for account {}, whose words only the program that runs it asks with",
            own.agent
        )));
    }
    if !(is_item(&own.item) && own.is_told(&own.item)) {
        return Err(invalid(format!(
            "the parts of an answer go by names that begin with the agent's number, like {}/12, and not by {:?}",
            own.agent, own.item
        )));
    }
    if !delivery.whole() {
        return Err(invalid(
            "a request whose words are encrypted is answered whole: ask it with Delivery::Named",
        ));
    }
    Ok(OwnAsk { own, looks_up })
}

pub(super) fn asked(ctx: &ExecCtx, call: u64, ask: &Ask) {
    if let Some(OwnAsk { own, .. }) = &ask.own.0 {
        OWN.put(ctx, &call, &own.person);
        OWN_OF.insert(ctx, &(own.person, call));
    }
}

pub(super) fn forgotten(ctx: &ExecCtx, call: u64) -> Result<(), Error> {
    if let Some(person) = OWN.get(ctx, &call)? {
        OWN_OF.remove(ctx, &(person, call));
        OWN.remove(ctx, &call);
    }
    Ok(())
}

fn round(ctx: &QueryCtx, call: u64) -> Result<OwnRound, Error> {
    let (ask, at) = match halo_queue::waiting(ctx, call)? {
        Some(waiting) => (abi::decode(&waiting.ask).map_err(error_from)?, None),
        None => {
            let open = open_call(ctx, call)?;
            let turn = feeds::turn_of(ctx, call)?;
            let ask = ask_of(&open)?;
            let at = turn.map(|turn| At {
                node: open.node,
                turn,
                since: open.assigned,
            });
            (ask, at)
        }
    };
    let Ask { body, own, .. } = ask;
    let OwnAsk { own, looks_up } =
        (own.0).ok_or_else(|| wrong_state(format!("call {call} says its words in the clear")))?;
    let asks = looks_up.map_or(Asks::Model(body), Asks::LooksUp);
    Ok(OwnRound {
        call,
        own,
        asks,
        at,
    })
}

pub(super) fn rounds(
    ctx: &QueryCtx,
    person: AccountNumber,
    page: &PageRequest,
) -> Result<PageRows<Open<OwnRound>>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let calls = OWN_OF.range_of(ctx, &person, &page)?;
    let rounds = calls.try_map(|(_, call)| Ok(Open::of(&round(ctx, call)?)));
    Ok(rounds?.into())
}

pub(super) fn may_tell(
    ctx: &QueryCtx,
    (id, turn): (u64, u64),
    node: &[u8],
    key: Vec<u8>,
) -> Result<Option<Telling>, Error> {
    let assigned = ASSIGNMENTS.get(ctx, &id)?.and_then(AttemptState::active);
    let assigned = assigned.filter(|assigned| assigned.attempt.turn == turn);
    let (Some(call), Some(assigned)) = (halo_queue::call_of(ctx, id)?, assigned) else {
        return Ok(None);
    };
    let Some(OwnAsk { own, .. }) = ask_of(&call)?.own.0.filter(|_| call.node == node) else {
        return Ok(None);
    };
    let teller = feeds::acting(ctx, key)?.filter(|(account, _)| *account == own.person);
    Ok(teller.map(|(_, scheme)| Telling {
        scheme,
        call,
        attempt: assigned.attempt,
    }))
}

/// Refuses what lands of a request but its whole answer, each part of that by a name of its own and under
/// the key its talk has now.
pub(super) fn may_land(ctx: &QueryCtx, own: &Own, report: &Report) -> Result<(), Error> {
    let output = match report {
        Report::Answer(Answer::Output(output), _) => output,
        Report::Events(_)
        | Report::End { .. }
        | Report::Completed { .. }
        | Report::Rested { .. } => {
            return Err(invalid(
                "a request whose words are encrypted is answered whole",
            ));
        }
        Report::Answer(Answer::Failed(_) | Answer::Lost(_), _)
        | Report::Limited { .. }
        | Report::LimitedBy { .. }
        | Report::Refused { .. }
        | Report::RefusedAccess { .. }
        | Report::Unsent { .. } => return Ok(()),
    };
    let landed = String::from_utf8_lossy(output);
    sealed_words::landing::check(ctx, &own.of, &own.item, &landed)
}

/// The computer that answers the request of `asker` delivered so.
pub(super) fn answered_at(
    ctx: &QueryCtx,
    asker: &ProgramId,
    delivery: &Delivery,
) -> Result<Option<Vec<u8>>, Error> {
    let page = PageRequest::first(u64::from(MAX_PAGE));
    let open = halo_queue::open_calls(ctx, asker, delivery, &page)?.items;
    Ok(open.into_iter().rev().find_map(|call| call.node))
}
