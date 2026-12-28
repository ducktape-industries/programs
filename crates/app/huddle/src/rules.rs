//! Call membership and per-account live seats.
//! Private invitations and explicit public rooms share lifecycle cleanup.
use std::collections::BTreeSet;

use ::program::live::{grant, nodes, revoke, through, through_any};
use ::program::{
    Cause, Error, ExecCtx, QueryCtx, already_exists, capacity, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};

use abi::open::Open;
use identity_contract::{AsksAccount as _, CallsAccount as _, Moderation as _};

use crate::heard::announce_progress;
use awaits_contract::WorkEnd;

use crate::state::{
    ANSWERED, ANSWERS, ASKS, CALLS, DEVICES, HERE, KNOCKS, MINE, OUT, PLACES, PUBLIC, WINDOWS, spot,
};
use crate::{
    Answer, Ask, Asking, Call, Invitee, KNOCK_MS, Knock, Knocker, LET_IN_MS, MAX_CALL_ID,
    MAX_PEOPLE, Op, Place, RING_MS, Standing, seat,
};

pub(crate) fn start(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    invited: Vec<u64>,
    now: u64,
) -> Result<(), Error> {
    let rung = started(ctx, me, id.clone(), invited, now)?;
    ends_once_answered(ctx, &id, &rung)
}

fn started(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    invited: Vec<u64>,
    now: u64,
) -> Result<Vec<u64>, Error> {
    valid_id("a call id", &id)?;
    if let Some(there) = CALLS.get(ctx, &id)? {
        return Err(already_exists(taken(&id, &there, me)));
    }
    let mut call = Call {
        caller: me,
        invited: Vec::new(),
        joined: vec![me],
        declined: Vec::new(),
        started: now,
        ended: None,
    };
    let rung = ask_in(ctx, &id, &mut call, reached(ctx, me, invited)?, now)?;
    CALLS.put(ctx, &id, &call);
    sit(ctx, &id, &call, me)?;
    for account in rung.iter().copied() {
        expect(ctx, &id, &call, account);
        ask(ctx, &id, account, Asking::Ring)?;
    }
    Ok(rung)
}

fn taken(id: &str, there: &Call, me: u64) -> String {
    let its_own = there.caller == me && !there.over();
    match its_own {
        true => format!(
            "you have started call {id} already, and a call stays the kind it was started as: Start, StartIn and StartPublic each start one whole. If this is not the kind you want, End it and send that one op alone, with an id never used"
        ),
        false => format!("there is a call {id} already: start yours with an id never used"),
    }
}

fn ends_once_answered(ctx: &ExecCtx, id: &str, asked: &[u64]) -> Result<(), Error> {
    let asked: Vec<(String, u64)> = (asked.iter())
        .map(|account| (id.to_owned(), *account))
        .collect();
    let call = ducklink::path(&ctx.env().program, &["call", id]);
    ANSWERS.ending(ctx, &asked, call)
}

fn reached(ctx: &QueryCtx, me: u64, accounts: Vec<u64>) -> Result<Vec<u64>, Error> {
    somebody_answers_at(ctx, &accounts)?;
    let blocking = ctx.those_who_block(me, accounts.iter().copied())?;
    Ok(accounts
        .into_iter()
        .filter(|account| !blocking.contains(account))
        .collect())
}

fn somebody_answers_at(ctx: &QueryCtx, accounts: &[u64]) -> Result<(), Error> {
    if accounts.is_empty() {
        return Ok(());
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Faces {
        accounts: accounts.to_vec(),
    };
    let faces = match ctx.query::<_, identity_contract::Reply>(&identity, &asked)? {
        identity_contract::Reply::Faces(faces) => faces,
        other => return Err(unexpected_reply(&identity, "Faces", &other)),
    };
    let nobodies: Vec<String> = (accounts.iter().zip(faces))
        .filter_map(|(account, face)| why_nobody_answers(*account, face))
        .collect();
    if nobodies.is_empty() {
        return Ok(());
    }
    Err(invalid(format!(
        "nobody was rung: {}. Look up whom you mean by name with {identity}'s query Named, and send this again with the number it answers",
        nobodies.join(", and ")
    )))
}

fn why_nobody_answers(account: u64, held: Option<Open<identity_contract::Face>>) -> Option<String> {
    let Some(held) = held else {
        return Some(format!("there is no account {account}"));
    };
    let face = held.read()?;
    let is_nobody = face.being == Some(identity_contract::Being::Program);
    is_nobody.then(|| {
        let named = identity_contract::name_and_number(&face.called(), account);
        format!("{named} is no person's and no agent's account, so nobody answers a call there")
    })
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
    started(ctx, me, id.clone(), Vec::new(), now)?;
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
            "a call is held only in a room you may post in, and {} is none: it is not there, it is archived, or its owner has not seated you",
            place.channel
        )));
    }
    if let Some(held) = HERE.get(ctx, &spot(&place))? {
        let held_call = open(ctx, &held)?;
        if !held_call.over() {
            return Err(already_exists(format!(
                "call {held} is on there already, and a place has one at a time: join it"
            )));
        }
    }
    let rung = started(ctx, me, id.clone(), invited, now)?;
    PLACES.put(ctx, &id, &place);
    HERE.put(ctx, &spot(&place), &id);
    ends_once_answered(ctx, &id, &rung)?;
    crate::heard::hear(ctx, &place.channel)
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
    not_ended(&call)?;
    let asked = ask_in(ctx, &id, &mut call, reached(ctx, me, accounts)?, now)?;
    for account in asked.iter().copied() {
        let Some(knock) = KNOCKS.get(ctx, &(id.clone(), account))? else {
            continue;
        };
        let knocker = Knocker { account, knock };
        match standing(ctx, &id, &knocker)? {
            Standing::Waiting => let_in(ctx, me, &id, knocker)?,
            Standing::RanOut | Standing::Admitted | Standing::TurnedAway => {
                answer(ctx, me, &id, knocker, Answer::Admitted)
            }
        }
    }
    ends_once_answered(ctx, &id, &asked)?;
    if asked.is_empty() {
        return Ok(());
    }
    CALLS.put(ctx, &id, &call);
    for account in asked {
        expect(ctx, &id, &call, account);
        ask(ctx, &id, account, Asking::Ring)?;
    }
    Ok(())
}

pub(crate) fn join(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    node: Option<[u8; 32]>,
) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    not_ended(&call)?;
    let allowed = call.joined.contains(&me) || may_be_in(ctx, &id, &call, me)?;
    if !allowed {
        return Err(kept_out(ctx, &id, &call, me)?);
    }
    let mut places = places(ctx, &id, &call)?;
    places.insert(me);
    has_room(&places)?;
    let entering = !call.joined.contains(&me);
    if entering {
        call.joined.push(me);
    }
    call.declined.retain(|account| *account != me);
    CALLS.put(ctx, &id, &call);
    if entering {
        announce_progress(ctx, &id, &call);
    }
    sit(ctx, &id, &call, me)?;
    speak_through(ctx, &id, me, node, entering)?;
    let came = format!(
        "account {me} joined, and the call goes on until everyone in it, you too, sends Leave"
    );
    ask_ends(ctx, &id, me, WorkEnd::done(came))?;
    tell_door(ctx, &id, &call)?;
    // in: the knock that let them in has done its work
    knock_ends(ctx, &id, me);
    Ok(())
}

pub(crate) fn join_from(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    node: [u8; 32],
    window: String,
) -> Result<(), Error> {
    valid_id("a window's name", &window)?;
    let device = ctx.env().signer()?;
    join(ctx, me, id.clone(), Some(node))?;
    let row = (id, me);
    let mut windows = WINDOWS.get(ctx, &row)?.unwrap_or_default();
    windows.retain(|(joined, _)| *joined != device);
    windows.push((device, window));
    WINDOWS.put(ctx, &row, &windows);
    Ok(())
}

pub(crate) fn leave(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    if call.over() {
        return Ok(());
    }
    if !call.joined.contains(&me) {
        // not in it: a knocker withdraws their knock, and one let in
        // already says no as a Decline does, so nothing rings them;
        // anyone else has nothing to leave
        let Some(knock) = KNOCKS.get(ctx, &(id.clone(), me))? else {
            return Ok(());
        };
        if knock.answer == Some(Answer::Admitted) {
            decline(ctx, me, id.clone())?;
        }
        let gone = format!("account {me} took their knock back");
        ask_ends(ctx, &id, me, WorkEnd::withdrawn(gone))?;
        knock_ends(ctx, &id, me);
        return Ok(());
    }
    go(ctx, &id, &mut call, &[me], now)
}

pub(crate) fn after_leaving(ctx: &ExecCtx, me: u64, id: &str) -> Result<String, Error> {
    let call = open(ctx, id)?;
    if call.over() {
        return Ok(format!(
            "you, account {me}, are out of call {id}, and it is over"
        ));
    }
    let still_in: Vec<String> = (call.joined.iter())
        .map(|account| format!("account {account}"))
        .collect();
    Ok(format!(
        "you, account {me}, are out of call {id}. Leave takes out its sender alone, so still in it are {}. Its caller, account {}, takes one of them out with TakeOut",
        still_in.join(", "),
        call.caller
    ))
}

pub(crate) fn leave_here(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let device = ctx.env().signer()?;
    let row = (id.clone(), me);
    let mut devices = DEVICES.get(ctx, &row)?.unwrap_or_default();
    devices.retain(|joined| *joined != device);
    if devices.is_empty() {
        return leave(ctx, me, id, now);
    }
    DEVICES.put(ctx, &row, &devices);
    let mut windows = WINDOWS.get(ctx, &row)?.unwrap_or_default();
    windows.retain(|(joined, _)| *joined != device);
    WINDOWS.put(ctx, &row, &windows);
    Ok(())
}

pub(crate) fn leave_from(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    window: String,
    now: u64,
) -> Result<(), Error> {
    let device = ctx.env().signer()?;
    let row = (id.clone(), me);
    let devices = DEVICES.get(ctx, &row)?.unwrap_or_default();
    let windows = WINDOWS.get(ctx, &row)?.unwrap_or_default();
    let joined_from = windows.iter().find(|(joined, _)| *joined == device);
    let is_from_another = joined_from.is_some_and(|(_, last)| *last != window);
    let is_gone_already = is_from_another || !devices.contains(&device);
    match is_gone_already {
        true => Ok(()),
        false => leave_here(ctx, me, id, now),
    }
}

pub(crate) fn take_out(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    account: u64,
    now: u64,
) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    if call.caller != me {
        return Err(unauthorized(format!(
            "only its caller takes people out of call {id}. {}",
            ctx.ask_account_to_sign(call.caller, "this op")?
        )));
    }
    if call.over() {
        return Ok(());
    }
    if account == me {
        return Err(wrong_state("you are its caller: leave the call or end it"));
    }
    if !call.people().any(|person| person == account) {
        OUT.insert(ctx, &(id, account));
        return Ok(());
    }
    call.invited.retain(|invitee| invitee.account != account);
    call.declined.retain(|declined| *declined != account);
    OUT.insert(ctx, &(id.clone(), account));
    knock_ends(ctx, &id, account);
    let out = format!("the caller took account {account} out of the call");
    ask_ends(ctx, &id, account, WorkEnd::withdrawn(out))?;
    go(ctx, &id, &mut call, &[account], now)
}

pub(crate) fn access_changed(
    ctx: &ExecCtx,
    changed: conversations_contract::AccessChanged,
    now: u64,
) -> Result<(), Error> {
    let resource = changed.resource;
    let of_chat = ctx.same_program(&resource.program, chat_contract::PROGRAM)?;
    let is_a_channel = of_chat && resource.kind == chat_contract::ROOM;
    if !is_a_channel {
        return Ok(());
    }
    for (_, id) in HERE.scan(ctx, HERE.prefix_of(&resource.id))? {
        let mut call = open(ctx, &id)?;
        if call.over() {
            continue;
        }
        let judged = call.joined.iter().copied();
        let judged = judged.filter(|joined| changed.account.is_none_or(|one| one == *joined));
        let mut gone = Vec::new();
        for account in judged {
            if !may_be_in(ctx, &id, &call, account)? {
                gone.push(account);
            }
        }
        if !gone.is_empty() {
            go(ctx, &id, &mut call, &gone, now)?;
        }
    }
    Ok(())
}

pub(crate) fn decline(ctx: &ExecCtx, me: u64, id: String) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    let taken_out = OUT.has(ctx, &(id.clone(), me));
    let said_already = call.declined.contains(&me);
    let nothing_asked = call.over() || taken_out || said_already;
    if nothing_asked {
        return Ok(());
    }
    let invited = call.invited.iter().any(|invitee| invitee.account == me);
    if !invited {
        return Err(unauthorized(format!(
            "you were not asked into call {id}, so there is nothing to decline"
        )));
    }
    if call.joined.contains(&me) {
        return Err(wrong_state("you are in the call already: leave it"));
    }
    call.declined.push(me);
    CALLS.put(ctx, &id, &call);
    stand(ctx, &id, &call, me);
    let declined = format!("account {me} declined");
    ask_ends(ctx, &id, me, WorkEnd::failed(declined))
}

pub(crate) fn end(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    if call.caller != me {
        return Err(unauthorized(format!(
            "only its caller ends call {id}; leave it, and it goes on without you. {}",
            ctx.ask_account_to_sign(call.caller, "this op")?
        )));
    }
    match call.over() {
        true => Ok(()),
        false => close(ctx, &id, &mut call, now),
    }
}

pub(crate) fn knock(ctx: &ExecCtx, me: u64, id: String, now: u64) -> Result<(), Error> {
    let call = open(ctx, &id)?;
    not_ended(&call)?;
    if call.asked(me) {
        return Err(wrong_state("you were asked into the call: join it"));
    }
    // the door holds as many as the call has room for: a knock past that
    // could never be let in
    let waiting = waiting(ctx, &id)?
        .into_iter()
        .filter(|knocker| knocker.account != me)
        .count();
    if places(ctx, &id, &call)?.len() + waiting >= MAX_PEOPLE {
        return Err(capacity(format!(
            "a call holds at most {MAX_PEOPLE} people, and as many wait at its door"
        )));
    }
    let row = (id.clone(), me);
    KNOCKS.put(
        ctx,
        &row,
        &Knock {
            at: now,
            answer: None,
        },
    );
    ANSWERED.remove(ctx, &row);
    ask(ctx, &id, me, Asking::Knock)?;
    ends_once_answered(ctx, &id, &[me])
}

pub(crate) fn admit(
    ctx: &ExecCtx,
    me: u64,
    id: String,
    account: u64,
    now: u64,
) -> Result<(), Error> {
    let mut call = open(ctx, &id)?;
    not_ended(&call)?;
    in_the_call(&call, me, "lets people into it")?;
    let in_already = call.asked(account) || call.joined.contains(&account);
    if in_already {
        return Ok(());
    }
    let knock = KNOCKS.get(ctx, &(id.clone(), account))?;
    let Some(knock) = knock else {
        let who = ctx.called(account)?;
        let waits = who_waits(ctx, &id)?;
        return Err(not_found(format!(
            "{who} is not at the door: invite them instead. {waits}"
        )));
    };
    let knocker = Knocker { account, knock };
    match standing(ctx, &id, &knocker)? {
        Standing::Waiting => {}
        Standing::RanOut | Standing::Admitted => {
            let who = ctx.called(account)?;
            return Err(wrong_state(format!(
                "{who} no longer waits at the door: invite them instead"
            )));
        }
        Standing::TurnedAway => {
            let (by, who) = answered(ctx, &id, account)?;
            return Err(wrong_state(format!("{by} turned {who} away already")));
        }
    }
    ask_in(ctx, &id, &mut call, vec![account], now)?;
    CALLS.put(ctx, &id, &call);
    expect(ctx, &id, &call, account);
    let_in(ctx, me, &id, knocker)?;
    ask(ctx, &id, account, Asking::LetIn)
}

pub(crate) fn turn_away(ctx: &ExecCtx, me: u64, id: String, account: u64) -> Result<(), Error> {
    let call = open(ctx, &id)?;
    not_ended(&call)?;
    in_the_call(&call, me, "turns people away from it")?;
    if call.joined.contains(&account) {
        let who = ctx.called(account)?;
        return Err(wrong_state(format!("{who} is in the call already")));
    }
    let Some(knock) = KNOCKS.get(ctx, &(id.clone(), account))? else {
        let who = ctx.called(account)?;
        let waits = who_waits(ctx, &id)?;
        return Err(not_found(format!("{who} is not at the door. {waits}")));
    };
    let knocker = Knocker { account, knock };
    match standing(ctx, &id, &knocker)? {
        Standing::RanOut | Standing::TurnedAway => Ok(()),
        Standing::Admitted => {
            let (by, who) = answered(ctx, &id, account)?;
            Err(wrong_state(format!("{by} let {who} in already")))
        }
        Standing::Waiting => {
            answer(ctx, me, &id, knocker, Answer::TurnedAway);
            let turned = format!("account {me} turned account {account} away");
            ask_ends(ctx, &id, account, WorkEnd::failed(turned))
        }
    }
}

fn let_in(ctx: &ExecCtx, me: u64, id: &str, knocker: Knocker) -> Result<(), Error> {
    let row = (id.to_owned(), knocker.account);
    let who = knocker.account;
    answer(ctx, me, id, knocker, Answer::Admitted);
    let let_in = format!("account {me} let account {who} in: they join the call to be in it");
    ANSWERS.over(ctx, &row, WorkEnd::done(let_in))?;
    Ok(())
}

fn answer(ctx: &ExecCtx, me: u64, id: &str, knocker: Knocker, answer: Answer) {
    let row = (id.to_owned(), knocker.account);
    let knock = Knock {
        answer: Some(answer),
        ..knocker.knock
    };
    KNOCKS.put(ctx, &row, &knock);
    ANSWERED.put(ctx, &row, &me);
}

fn answered(ctx: &QueryCtx, id: &str, account: u64) -> Result<(String, String), Error> {
    let by = match ANSWERED.get(ctx, &(id.to_owned(), account))? {
        Some(by) => ctx.called(by)?,
        None => "someone in the call".to_owned(),
    };
    Ok((by, ctx.called(account)?))
}

fn knock_ends(ctx: &ExecCtx, id: &str, account: u64) {
    let row = (id.to_owned(), account);
    KNOCKS.remove(ctx, &row);
    ANSWERED.remove(ctx, &row);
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
    if !asked_then {
        return Ok(());
    }
    let nobody = match booked.asking {
        Asking::Ring => format!("account {account} did not answer"),
        Asking::Knock => format!("nobody in the call answered account {account}'s knock"),
        Asking::LetIn => format!("account {account} was let in and did not join"),
    };
    ask_ends(ctx, &id, account, WorkEnd::failed(nobody))
}

/// A call id as a room and a link segment take it: 1 to [`MAX_CALL_ID`]
/// bytes of ASCII letters, digits, `-` and `_` (what the view SDK's `fresh_id` mints).
fn valid_id(what: &str, id: &str) -> Result<(), Error> {
    let fits = (1..=MAX_CALL_ID).contains(&id.len());
    let plain = id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    match fits && plain {
        true => Ok(()),
        false => Err(invalid(format!(
            "{what} is 1 to {MAX_CALL_ID} letters, digits, - and _"
        ))),
    }
}

/// The call `id`, ended or not.
fn open(ctx: &ExecCtx, id: &str) -> Result<Call, Error> {
    CALLS
        .get(ctx, &id.to_owned())?
        .ok_or_else(|| not_found(format!("there is no call {id}")))
}

fn not_ended(call: &Call) -> Result<(), Error> {
    match call.ended {
        Some(_) => Err(wrong_state("the call has ended: start another")),
        None => Ok(()),
    }
}

/// Only someone in the call `does` what Invite, Admit and TurnAway do.
fn in_the_call(call: &Call, me: u64, does: &str) -> Result<(), Error> {
    match call.joined.contains(&me) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only someone in a call {does}, and you are not in this one: join it first"
        ))),
    }
}

fn kept_out(ctx: &QueryCtx, id: &str, call: &Call, account: u64) -> Result<Error, Error> {
    let taken_out = OUT.has(ctx, &(id.to_owned(), account));
    Ok(unauthorized(match taken_out {
        true => format!("{} took you out of the call", ctx.called(call.caller)?),
        false => "nobody asked you into this call: knock, and someone in it lets you in".to_owned(),
    }))
}

fn may_be_in(ctx: &QueryCtx, id: &str, call: &Call, account: u64) -> Result<bool, Error> {
    if OUT.has(ctx, &(id.to_owned(), account)) {
        return Ok(false);
    }
    let invited = call.invited.iter().any(|one| one.account == account);
    let asked_in_or_public = invited || PUBLIC.has(ctx, &id.to_owned());
    if asked_in_or_public {
        return Ok(true);
    }
    match PLACES.get(ctx, &id.to_owned())? {
        Some(place) => admitted_at(ctx, &place, account),
        None => Ok(call.caller == account),
    }
}

fn go(ctx: &ExecCtx, id: &str, call: &mut Call, leaving: &[u64], now: u64) -> Result<(), Error> {
    call.joined.retain(|account| !leaving.contains(account));
    for account in leaving {
        stand(ctx, id, call, *account);
    }
    if call.joined.is_empty() {
        return close(ctx, id, call, now);
    }
    CALLS.put(ctx, &id.to_owned(), call);
    announce_progress(ctx, id, call);
    tell_door(ctx, id, call)
}

/// Whether `account` may post at `place`: its channel is there, not
/// archived, and lets them post ([`chat_contract::ChannelRow::admits`]).
fn admitted_at(ctx: &QueryCtx, place: &Place, account: u64) -> Result<bool, Error> {
    let asked = chat_contract::Query::Channel {
        channel_id: place.channel.clone(),
    };
    let found = match ctx
        .query::<chat_contract::Query, chat_contract::Reply>(chat_contract::PROGRAM, &asked)?
    {
        chat_contract::Reply::Channel(found) => found,
        other => return Err(unexpected_reply(chat_contract::PROGRAM, "Channel", &other)),
    };
    let Some(info) = found else {
        return Ok(false);
    };
    if info.channel.archived {
        return Ok(false);
    }
    let principal = chat_contract::Principal::Account(account);
    let seated = match info.channel.members_only() {
        true => seated_in(ctx, &place.channel, &principal)?,
        false => false,
    };
    Ok(info.channel.admits(&principal, seated))
}

fn seated_in(
    ctx: &QueryCtx,
    channel: &str,
    principal: &chat_contract::Principal,
) -> Result<bool, Error> {
    let asked = chat_contract::Query::Seated {
        principal: principal.clone(),
        channel_ids: vec![channel.to_owned()],
    };
    match ctx.query::<chat_contract::Query, chat_contract::Reply>(chat_contract::PROGRAM, &asked)? {
        chat_contract::Reply::Seated(seated) => Ok(!seated.is_empty()),
        other => Err(unexpected_reply(chat_contract::PROGRAM, "Seated", &other)),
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

/// Asks each of `accounts` into `call` at `now`, the caller and those in
/// it already aside, each once: one asked before is rung again from now,
/// one who declined is asked again. Returns who was asked; refused, past
/// [`MAX_PEOPLE`], with `call` left half-changed (the caller drops it).
fn ask_in(
    ctx: &QueryCtx,
    id: &str,
    call: &mut Call,
    accounts: Vec<u64>,
    now: u64,
) -> Result<Vec<u64>, Error> {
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
    let mut places = places(ctx, id, call)?;
    places.extend(&asked);
    has_room(&places)?;
    Ok(asked)
}

/// Who holds one of a call's places: each one in it, and each one rung or let in who may still come.
pub(crate) fn places(ctx: &QueryCtx, id: &str, call: &Call) -> Result<BTreeSet<u64>, Error> {
    let asks = ASKS.scan(ctx, ASKS.prefix_of(&id.to_owned()))?;
    let coming = (asks.into_iter())
        .filter(|(_, ask)| matches!(ask.asking, Asking::Ring | Asking::LetIn))
        .map(|((_, account), _)| account);
    Ok(coming.chain(call.joined.iter().copied()).collect())
}

fn has_room(places: &BTreeSet<u64>) -> Result<(), Error> {
    match places.len() <= MAX_PEOPLE {
        true => Ok(()),
        false => Err(capacity(format!(
            "a call holds at most {MAX_PEOPLE} people"
        ))),
    }
}

/// Ends `call` at `now`: every row in its room goes, and its door's.
fn close(ctx: &ExecCtx, id: &str, call: &mut Call, now: u64) -> Result<(), Error> {
    call.ended = Some(now);
    let call: &Call = call;
    CALLS.put(ctx, &id.to_owned(), call);
    announce_progress(ctx, id, call);
    for account in call.people() {
        stand(ctx, id, call, account);
    }
    for knocker in knocks(ctx, id)? {
        knock_ends(ctx, id, knocker.account);
    }
    for ((_, account), _) in ASKS.scan(ctx, ASKS.prefix_of(&id.to_owned()))? {
        let first = format!("the call ended before account {account} was in it");
        ask_ends(ctx, id, account, WorkEnd::withdrawn(first))?;
    }
    for out in OUT.scan(ctx, OUT.prefix_of(&id.to_owned()))? {
        OUT.remove(ctx, &out);
    }
    PUBLIC.remove(ctx, &id.to_owned());
    if let Some(place) = PLACES.get(ctx, &id.to_owned())? {
        let held_here = HERE.get(ctx, &spot(&place))?.is_some_and(|held| held == id);
        if held_here {
            HERE.remove(ctx, &spot(&place));
        }
        let held_in_the_room = HERE.scan(ctx, HERE.prefix_of(&place.channel).limit(1))?;
        if held_in_the_room.is_empty() {
            crate::heard::hear_no_more(ctx, &place.channel)?;
        }
    }
    Ok(())
}

fn expect(ctx: &ExecCtx, id: &str, call: &Call, account: u64) {
    OUT.remove(ctx, &(id.to_owned(), account));
    MINE.insert(ctx, &(account, call.started, id.to_owned()));
}

fn sit(ctx: &ExecCtx, id: &str, call: &Call, account: u64) -> Result<(), Error> {
    grant(ctx, id, Some(account), seat());
    MINE.insert(ctx, &(account, call.started, id.to_owned()));
    let Ok(device) = ctx.env().signer() else {
        return Ok(());
    };
    let row = (id.to_owned(), account);
    let mut devices = DEVICES.get(ctx, &row)?.unwrap_or_default();
    if !devices.contains(&device) {
        devices.push(device);
        DEVICES.put(ctx, &row, &devices);
    }
    Ok(())
}

/// `me` speaks and hears in the call through `node`, beside the nodes they
/// named since they entered it: one app of theirs may be on each. One who
/// enters naming none does so through any.
fn speak_through(
    ctx: &ExecCtx,
    id: &str,
    me: u64,
    node: Option<[u8; 32]>,
    entering: bool,
) -> Result<(), Error> {
    let Some(node) = node else {
        if entering {
            through_any(ctx, id, me);
        }
        return Ok(());
    };
    let node = node.to_vec();
    let mut named = match entering {
        true => Vec::new(),
        false => nodes(ctx, id, me)?.unwrap_or_default(),
    };
    if !named.contains(&node) {
        named.push(node);
        through(ctx, id, me, &named);
    }
    Ok(())
}

/// `account`'s row in `call`'s room taken back, and the call off theirs.
fn stand(ctx: &ExecCtx, id: &str, call: &Call, account: u64) {
    revoke(ctx, id, Some(account));
    through_any(ctx, id, account);
    MINE.remove(ctx, &(account, call.started, id.to_owned()));
    DEVICES.remove(ctx, &(id.to_owned(), account));
    WINDOWS.remove(ctx, &(id.to_owned(), account));
}

fn tell_door(ctx: &ExecCtx, id: &str, call: &Call) -> Result<(), Error> {
    for knocker in waiting(ctx, id)? {
        crate::told::still_knocks(ctx, id, knocker.account, call.joined.clone());
    }
    Ok(())
}

fn ask(ctx: &ExecCtx, id: &str, account: u64, asking: Asking) -> Result<(), Error> {
    let env = ctx.env();
    let height = env.height;
    ASKS.put(ctx, &(id.to_owned(), account), &Ask { asking, height });
    let lasts = match asking {
        Asking::Ring => RING_MS,
        Asking::Knock => KNOCK_MS,
        Asking::LetIn => LET_IN_MS,
    };
    let run_out = Op::RunOut {
        call: id.to_owned(),
        account,
        asking,
        height,
    };
    let booking = scheduler_contract::Op::ScheduleAt {
        time: env.time.saturating_add(lasts),
        target: env.program.clone(),
        payload: abi::encode(&run_out),
    };
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &booking, ::program::Reply::None);
    match asking {
        Asking::Knock => {
            let call = CALLS
                .get(ctx, &id.to_owned())?
                .ok_or_else(|| not_found(format!("there is no call {id}")))?;
            crate::told::knock(ctx, id, account, call.joined)
        }
        Asking::Ring | Asking::LetIn => crate::told::asked(ctx, id, account, asking),
    }
}

fn ask_ends(ctx: &ExecCtx, id: &str, account: u64, how: WorkEnd) -> Result<(), Error> {
    let key = (id.to_owned(), account);
    if !ASKS.has(ctx, &key) {
        return Ok(());
    }
    ASKS.remove(ctx, &key);
    crate::told::ended(ctx, id, account);
    ANSWERS.over(ctx, &key, how)?;
    Ok(())
}

pub(crate) fn asking(ctx: &QueryCtx, id: &str, account: u64) -> Result<Option<Asking>, Error> {
    let ask = ASKS.get(ctx, &(id.to_owned(), account))?;
    Ok(ask.map(|ask| ask.asking))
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
    let asks = ASKS.scan(ctx, ASKS.prefix_of(&id.to_owned()))?;
    let mut waiting = Vec::new();
    for ((_, account), _) in (asks.into_iter()).filter(|(_, ask)| ask.asking == Asking::Knock) {
        let Some(knock) = KNOCKS.get(ctx, &(id.to_owned(), account))? else {
            continue;
        };
        if knock.answer.is_none() {
            waiting.push(Knocker { account, knock });
        }
    }
    Ok(waiting)
}

fn who_waits(ctx: &QueryCtx, id: &str) -> Result<String, Error> {
    let mut named = Vec::new();
    for Knocker { account, .. } in waiting(ctx, id)? {
        named.push(identity_contract::name_and_number(
            &ctx.called(account)?,
            account,
        ));
    }
    Ok(match named.is_empty() {
        true => "Nobody waits there now".into(),
        false => format!("Waiting there now: {}", named.join(", ")),
    })
}
