//! Call membership and per-account live seats.
//! Private invitations and explicit public rooms share lifecycle cleanup.
use ::program::live::{grant, revoke};
use ::program::{
    Cause, Error, ExecCtx, QueryCtx, already_exists, capacity, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};

use crate::state::{ASKS, CALLS, HERE, KNOCKS, MINE, PLACES, PUBLIC, SEEN, WAITS, spot};
use crate::{
    Answer, Ask, Asking, Call, Invitee, KNOCK_BLOCKS, Knock, Knocker, LET_IN_BLOCKS, MAX_CALL_ID,
    MAX_PEOPLE, Op, Place, RING_BLOCKS, Standing, WAIT_SECONDS, seat,
};

pub(crate) fn start(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    invited: Vec<u64>,
    now: u64,
) -> Result<(), Error> {
    valid_id(&id)?;
    if CALLS.has(ctx, &id) {
        return Err(already_exists(format!("there is a call {id} already")));
    }
    let mut call = Call {
        caller: me,
        invited: Vec::new(),
        joined: vec![me],
        declined: Vec::new(),
        started: now,
        ended: None,
    };
    let rung = ask_in(&mut call, invited, now)?;
    CALLS.put(ctx, &id, &call);
    SEEN.put(ctx, &(id.clone(), me), &now);
    // alone or not, the call waits for knocks from its start
    WAITS.put(ctx, &id, &(now + WAIT_SECONDS));
    for account in call.people() {
        sit(ctx, &id, &call, account);
    }
    for account in rung {
        ask(ctx, &id, account, Asking::Ring)?;
    }
    Ok(())
}

pub(crate) fn start_public(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    title: Option<String>,
    now: u64,
) -> Result<(), Error> {
    let title = title.and_then(|title| {
        let title = title.trim();
        (!title.is_empty()).then(|| title.to_owned())
    });
    start(ctx, me, id.clone(), Vec::new(), now)?;
    PUBLIC.put(ctx, &id, &title);
    Ok(())
}

pub(crate) fn start_in(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    place: Place,
    invited: Vec<u64>,
    now: u64,
) -> Result<(), Error> {
    if !admitted_at(ctx, &place, me)? {
        return Err(unauthorized(format!(
            "channel {} is not a room you may post in",
            place.channel
        )));
    }
    if let Some(held) = HERE.get(ctx, &spot(&place))? {
        let held_call = open(ctx, &held)?;
        if !over(ctx, &held, &held_call, now)? {
            return Err(already_exists(format!("call {held} is live there already")));
        }
    }
    start(ctx, me, id.clone(), invited, now)?;
    PLACES.put(ctx, &id, &place);
    HERE.put(ctx, &spot(&place), &id);
    Ok(())
}

pub(crate) fn invite(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    accounts: Vec<u64>,
    now: u64,
) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    in_the_call(&call, me, "asks people into it")?;
    // a call no one answered is over for a Join, not for its caller still
    // in the room: their Invite rings again
    not_ended(&call, &id)?;
    drop_unheard(ctx, &id, &mut call, me, now)?;
    let asked = ask_in(&mut call, accounts, now)?;
    if asked.is_empty() {
        return Ok(());
    }
    CALLS.put(ctx, &id, &call);
    for account in asked {
        sit(ctx, &id, &call, account);
        ask(ctx, &id, account, Asking::Ring)?;
    }
    Ok(())
}

pub(crate) fn join(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    let known = call.asked(me) || call.joined.contains(&me) || PUBLIC.has(ctx, &id);
    let allowed = match known {
        true => true,
        false => admitted_by_place(ctx, &id, me)?,
    };
    if !allowed {
        return Err(unauthorized(format!("you were not asked into call {id}")));
    }
    // one in it already says they are still there: over with no write, the
    // call is theirs to keep until it ends
    let over = match call.joined.contains(&me) {
        true => call.ended.is_some(),
        false => over(ctx, &id, &call, now)?,
    };
    if over {
        return Err(wrong_state(format!("call {id} is over")));
    }
    drop_unheard(ctx, &id, &mut call, me, now)?;
    let counted = call.asked(me) || call.joined.contains(&me);
    if !counted && call.people().count() >= MAX_PEOPLE {
        return Err(capacity(format!(
            "a call holds at most {MAX_PEOPLE} people"
        )));
    }
    if !call.joined.contains(&me) {
        call.joined.push(me);
    }
    call.declined.retain(|account| *account != me);
    CALLS.put(ctx, &id, &call);
    SEEN.put(ctx, &(id.clone(), me), &now);
    sit(ctx, &id, &call, me);
    // someone is in it: it waits for knocks from now
    WAITS.put(ctx, &id, &(now + WAIT_SECONDS));
    ask_ends(ctx, &id, me);
    // in: the knock that let them in has done its work
    KNOCKS.remove(ctx, &(id, me));
    Ok(())
}

pub(crate) fn leave(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    not_ended(&call, &id)?;
    if !call.joined.contains(&me) {
        // not in it: a knocker withdraws their knock, and one let in
        // already says no as a Decline does, so nothing rings them;
        // anyone else has nothing to leave
        let Some(knock) = KNOCKS.get(ctx, &(id.clone(), me))? else {
            return Err(wrong_state(format!("you are not in call {id}")));
        };
        if knock.answer == Some(Answer::Admitted) {
            decline(ctx, me, id.clone())?;
        }
        ask_ends(ctx, &id, me);
        KNOCKS.remove(ctx, &(id, me));
        return Ok(());
    }
    call.joined.retain(|account| *account != me);
    SEEN.remove(ctx, &(id.clone(), me));
    stand(ctx, &id, &call, me);
    if call.joined.is_empty() {
        close(ctx, &id, call, now)?;
    } else {
        CALLS.put(ctx, &id, &call);
        // the one left may be alone now: it waits for knocks from now
        WAITS.put(ctx, &id, &(now + WAIT_SECONDS));
    }
    Ok(())
}

pub(crate) fn decline(ctx: &ExecCtx, me: u64, id: String) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    let invited = call.invited.iter().any(|invitee| invitee.account == me);
    if !invited {
        return Err(unauthorized(format!("you were not invited to call {id}")));
    }
    not_ended(&call, &id)?;
    if call.joined.contains(&me) {
        return Err(wrong_state(format!("you are in call {id}: leave it")));
    }
    if !call.declined.contains(&me) {
        call.declined.push(me);
    }
    CALLS.put(ctx, &id, &call);
    stand(ctx, &id, &call, me);
    ask_ends(ctx, &id, me);
    Ok(())
}

pub(crate) fn end(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let call = open(ctx, &id)?;
    if call.caller != me {
        return Err(unauthorized(format!("only its caller ends call {id}")));
    }
    not_ended(&call, &id)?;
    close(ctx, &id, call, now)
}

pub(crate) fn knock(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    if call.asked(me) {
        return Err(wrong_state(format!(
            "you were asked into call {id}: join it"
        )));
    }
    if over(ctx, &id, &call, now)? {
        return Err(wrong_state(format!("call {id} is over")));
    }
    drop_unheard(ctx, &id, &mut call, me, now)?;
    // the door holds as many as the call has room for: a knock past that
    // could never be let in
    let waiting = waiting(ctx, &id)?
        .into_iter()
        .filter(|knocker| knocker.account != me)
        .count();
    if call.people().count() + waiting >= MAX_PEOPLE {
        return Err(capacity(format!(
            "a call holds at most {MAX_PEOPLE} people, and as many wait at its door"
        )));
    }
    KNOCKS.put(
        ctx,
        &(id.clone(), me),
        &Knock {
            at: now,
            answer: None,
        },
    );
    WAITS.put(ctx, &id, &(now + WAIT_SECONDS));
    ask(ctx, &id, me, Asking::Knock)
}

pub(crate) fn admit(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    account: u64,
    now: u64,
) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    in_the_call(&call, me, "lets people into it")?;
    not_ended(&call, &id)?;
    drop_unheard(ctx, &id, &mut call, me, now)?;
    let mut knock = knocking(ctx, &id, account)?;
    ask_in(&mut call, vec![account], now)?;
    knock.answer = Some(Answer::Admitted);
    CALLS.put(ctx, &id, &call);
    sit(ctx, &id, &call, account);
    KNOCKS.put(ctx, &(id.clone(), account), &knock);
    ask(ctx, &id, account, Asking::LetIn)
}

pub(crate) fn turn_away(ctx: &ExecCtx, me: u64, id: String, account: u64) -> Result<(), Error> {
    let call = open(ctx, &id)?;
    in_the_call(&call, me, "turns people away from it")?;
    not_ended(&call, &id)?;
    let mut knock = knocking(ctx, &id, account)?;
    knock.answer = Some(Answer::TurnedAway);
    KNOCKS.put(ctx, &(id.clone(), account), &knock);
    ask_ends(ctx, &id, account);
    Ok(())
}

pub(crate) fn run_out(ctx: &ExecCtx, id: String, account: u64, booked: Ask) -> Result<(), Error> {
    let env = ctx.env();
    let scheduled = matches!(env.cause, Cause::Scheduled { .. });
    let sent_by_this_program = env.sending_program().ok() == Some(env.program.clone());
    let by_its_own_scheduled_run = scheduled && sent_by_this_program;
    if !by_its_own_scheduled_run {
        return Err(unauthorized(
            "what was asked at a call runs out in this program's own scheduled run alone",
        ));
    }
    let asked_then = ASKS
        .get(ctx, &(id.clone(), account))?
        .is_some_and(|ask| ask == booked);
    if asked_then {
        ask_ends(ctx, &id, account);
    }
    Ok(())
}

/// A call id as a room and a link segment take it: 1 to [`MAX_CALL_ID`]
/// bytes of ASCII letters, digits, `-` and `_` (what `host.id` mints).
fn valid_id(id: &str) -> Result<(), Error> {
    let fits = (1..=MAX_CALL_ID).contains(&id.len());
    let plain = id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    match fits && plain {
        true => Ok(()),
        false => Err(invalid(format!(
            "a call id is 1 to {MAX_CALL_ID} letters, digits, - and _"
        ))),
    }
}

/// The call `id`, ended or not.
fn open(ctx: &ExecCtx, id: &str) -> Result<Call, Error> {
    CALLS
        .get(ctx, &id.to_owned())?
        .ok_or_else(|| not_found(format!("there is no call {id}")))
}

fn not_ended(call: &Call, id: &str) -> Result<(), Error> {
    match call.ended {
        Some(_) => Err(wrong_state(format!("call {id} has ended"))),
        None => Ok(()),
    }
}

/// Only someone in the call `does` what Invite, Admit and TurnAway do.
fn in_the_call(call: &Call, me: u64, does: &str) -> Result<(), Error> {
    match call.joined.contains(&me) {
        true => Ok(()),
        false => Err(unauthorized(format!("only someone in a call {does}"))),
    }
}

/// Whether `call` is over at `now`, its door read ([`Call::over`]).
pub(crate) fn over(ctx: &QueryCtx, id: &str, call: &Call, now: u64) -> Result<bool, Error> {
    let waits_until = WAITS.get(ctx, &id.to_owned())?;
    Ok(!call.active(
        PUBLIC.has(ctx, &id.to_owned()),
        rung_or_knocking(ctx, id)?,
        waits_until,
        present(ctx, id, call, now)?,
        now,
    ))
}

pub(crate) fn present(ctx: &QueryCtx, id: &str, call: &Call, now: u64) -> Result<usize, Error> {
    let mut present = 0;
    for account in &call.joined {
        let seen = SEEN
            .get(ctx, &(id.to_owned(), *account))?
            .unwrap_or(call.started);
        if now < seen + WAIT_SECONDS {
            present += 1;
        }
    }
    Ok(present)
}

/// Whether the place call `id` is held at lets `account` in; held at no
/// place, it lets no one in this way.
fn admitted_by_place(ctx: &QueryCtx, id: &str, account: u64) -> Result<bool, Error> {
    match PLACES.get(ctx, &id.to_owned())? {
        Some(place) => admitted_at(ctx, &place, account),
        None => Ok(false),
    }
}

/// Whether `account` may post at `place`: its channel is there, not
/// archived, and lets them post ([`chat::ChannelRow::admits`]).
fn admitted_at(ctx: &QueryCtx, place: &Place, account: u64) -> Result<bool, Error> {
    let asked = chat::Query::Channel {
        channel_id: place.channel.clone(),
    };
    let found = match ctx.query::<chat::Query, chat::Reply>(chat::PROGRAM, &asked)? {
        chat::Reply::Channel(found) => found,
        other => return Err(unexpected_reply(chat::PROGRAM, "Channel", &other)),
    };
    let Some(info) = found else {
        return Ok(false);
    };
    if info.channel.archived {
        return Ok(false);
    }
    let principal = chat::Principal::Account(account);
    let seated = match info.channel.members_only() {
        true => seated_in(ctx, &place.channel, &principal)?,
        false => false,
    };
    Ok(info.channel.admits(&principal, seated))
}

fn seated_in(ctx: &QueryCtx, channel: &str, principal: &chat::Principal) -> Result<bool, Error> {
    let asked = chat::Query::Seated {
        principal: principal.clone(),
        channel_ids: vec![channel.to_owned()],
    };
    match ctx.query::<chat::Query, chat::Reply>(chat::PROGRAM, &asked)? {
        chat::Reply::Seated(seated) => Ok(!seated.is_empty()),
        other => Err(unexpected_reply(chat::PROGRAM, "Seated", &other)),
    }
}

/// Every knock at `id`'s door.
pub(crate) fn knocks(ctx: &::program::QueryCtx, id: &str) -> Result<Vec<Knocker>, Error> {
    let rows = KNOCKS.scan(ctx, KNOCKS.prefix_of(&id.to_owned()))?;
    Ok(rows
        .into_iter()
        .map(|((_, account), knock)| Knocker { account, knock })
        .collect())
}

fn knocking(ctx: &ExecCtx, id: &str, account: u64) -> Result<Knock, Error> {
    let knock = KNOCKS
        .get(ctx, &(id.to_owned(), account))?
        .ok_or_else(|| not_found(format!("account {account} is not knocking at call {id}")))?;
    match standing(ctx, id, &Knocker { account, knock })? {
        Standing::Waiting => Ok(knock),
        Standing::RanOut => Err(wrong_state(format!(
            "account {account}'s knock at call {id} ran out"
        ))),
        Standing::Admitted | Standing::TurnedAway => Err(wrong_state(format!(
            "account {account}'s knock at call {id} was answered"
        ))),
    }
}

/// Asks each of `accounts` into `call` at `now`, the caller and those in
/// it already aside, each once: one asked before is rung again from now,
/// one who declined is asked again. Returns who was asked; refused, past
/// [`MAX_PEOPLE`], with `call` left half-changed (the caller drops it).
fn ask_in(call: &mut Call, accounts: Vec<u64>, now: u64) -> Result<Vec<u64>, Error> {
    let mut asked = Vec::new();
    for account in accounts {
        if account == call.caller || call.joined.contains(&account) || asked.contains(&account) {
            continue;
        }
        asked.push(account);
        call.declined.retain(|declined| *declined != account);
        match call
            .invited
            .iter_mut()
            .find(|invitee| invitee.account == account)
        {
            Some(invitee) => invitee.at = now,
            None => call.invited.push(Invitee { account, at: now }),
        }
    }
    if call.people().count() > MAX_PEOPLE {
        return Err(capacity(format!(
            "a call holds at most {MAX_PEOPLE} people"
        )));
    }
    Ok(asked)
}

/// Ends `call` at `now`: every row in its room goes, and its door's.
fn close(ctx: &ExecCtx, id: &str, mut call: Call, now: u64) -> Result<(), Error> {
    call.ended = Some(now);
    CALLS.put(ctx, &id.to_owned(), &call);
    for account in call.people() {
        stand(ctx, id, &call, account);
    }
    for knocker in knocks(ctx, id)? {
        KNOCKS.remove(ctx, &(id.to_owned(), knocker.account));
    }
    for ((_, account), _) in ASKS.scan(ctx, ASKS.prefix_of(&id.to_owned()))? {
        ask_ends(ctx, id, account);
    }
    PUBLIC.remove(ctx, &id.to_owned());
    WAITS.remove(ctx, &id.to_owned());
    for account in &call.joined {
        SEEN.remove(ctx, &(id.to_owned(), *account));
    }
    if let Some(place) = PLACES.get(ctx, &id.to_owned())? {
        let held_here = HERE.get(ctx, &spot(&place))?.is_some_and(|held| held == id);
        if held_here {
            HERE.remove(ctx, &spot(&place));
        }
    }
    Ok(())
}

fn drop_unheard(
    ctx: &ExecCtx,
    id: &str,
    call: &mut Call,
    keep: u64,
    now: u64,
) -> Result<(), Error> {
    let mut unheard = Vec::new();
    for account in &call.joined {
        let seen = SEEN
            .get(ctx, &(id.to_owned(), *account))?
            .unwrap_or(call.started);
        if *account != keep && now >= seen + WAIT_SECONDS {
            unheard.push(*account);
        }
    }
    if unheard.is_empty() {
        return Ok(());
    }
    call.joined.retain(|account| !unheard.contains(account));
    for account in unheard {
        SEEN.remove(ctx, &(id.to_owned(), account));
        stand(ctx, id, call, account);
    }
    CALLS.put(ctx, &id.to_owned(), call);
    Ok(())
}

/// `account` has a row in `call`'s room and the call among theirs.
fn sit(ctx: &ExecCtx, id: &str, call: &Call, account: u64) {
    grant(ctx, id, Some(account), seat());
    MINE.insert(ctx, &(account, call.started, id.to_owned()));
}

/// `account`'s row in `call`'s room taken back, and the call off theirs.
fn stand(ctx: &ExecCtx, id: &str, call: &Call, account: u64) {
    revoke(ctx, id, Some(account));
    MINE.remove(ctx, &(account, call.started, id.to_owned()));
}

fn ask(ctx: &ExecCtx, id: &str, account: u64, asking: Asking) -> Result<(), Error> {
    ask_ends(ctx, id, account);
    let env = ctx.env();
    let height = env.height;
    ASKS.put(ctx, &(id.to_owned(), account), &Ask { asking, height });
    let blocks = match asking {
        Asking::Ring => RING_BLOCKS,
        Asking::Knock => KNOCK_BLOCKS,
        Asking::LetIn => LET_IN_BLOCKS,
    };
    let run_out = Op::RunOut {
        call: id.to_owned(),
        account,
        asking,
        height,
    };
    let booking = scheduler_contract::Op::Schedule {
        height: height + blocks,
        target: env.program.clone(),
        payload: abi::encode(&run_out),
    };
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &booking, ::program::Reply::None);
    Ok(())
}

fn ask_ends(ctx: &ExecCtx, id: &str, account: u64) {
    ASKS.remove(ctx, &(id.to_owned(), account));
}

pub(crate) fn asking(ctx: &QueryCtx, id: &str, account: u64) -> Result<Option<Asking>, Error> {
    let ask = ASKS.get(ctx, &(id.to_owned(), account))?;
    Ok(ask.map(|ask| ask.asking))
}

fn rung_or_knocking(ctx: &QueryCtx, id: &str) -> Result<bool, Error> {
    let asks = ASKS.scan(ctx, ASKS.prefix_of(&id.to_owned()))?;
    Ok(asks.iter().any(|(_, ask)| ask.asking != Asking::LetIn))
}

pub(crate) fn standing(ctx: &QueryCtx, id: &str, knocker: &Knocker) -> Result<Standing, Error> {
    let knocking = asking(ctx, id, knocker.account)? == Some(Asking::Knock);
    Ok(match (knocker.knock.answer, knocking) {
        (Some(Answer::Admitted), _) => Standing::Admitted,
        (Some(Answer::TurnedAway), _) => Standing::TurnedAway,
        (None, true) => Standing::Waiting,
        (None, false) => Standing::RanOut,
    })
}

pub(crate) fn waiting(ctx: &QueryCtx, id: &str) -> Result<Vec<Knocker>, Error> {
    let mut waiting = Vec::new();
    for knocker in knocks(ctx, id)? {
        if standing(ctx, id, &knocker)? == Standing::Waiting {
            waiting.push(knocker);
        }
    }
    Ok(waiting)
}
