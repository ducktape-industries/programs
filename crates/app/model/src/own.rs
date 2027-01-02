//! Requests whose words stand encrypted (`contract::talk`): who may ask one, which of them an app of a
//! person's has to tell, by which key and to which computer, which computer has the words of a talk since,
//! what it has to answer by them and what the person says meanwhile, and that what lands of one is encrypted
//! under the key its talk has now. A computer that lands anything else is refused as it does, since whoever
//! asked would refuse it once the call is over and its answer lost.
//!
//! A computer has the words only while the program that asked with them runs the agent: once the agent is
//! paused or removed, or another program runs it, nobody may be told them and who has them lets go.
use ::program::ProgramId;
use contract::talk::{Asks, At, Called, Due, Now, Own, OwnRound, Telling, called};
use identity_role::{Asker, ReadsFor, ask as asked_of_identity};
use sealed_asks_trait::{Lookup, is_of};
use sealed_words::is_item;

use super::*;

/// The person whose words an open request holds, and the talk it is of. Each asks a model or looks one
/// thing up, so a page holds all that are open in a talk.
const OWN: Map<u64, (AccountNumber, Called)> = Map::new("own/");
const OWN_OF: Set<(AccountNumber, u64)> = Set::new("own-of/");
const OWN_IN: Set<(Called, u64)> = Set::new("own-in/");
/// The talks each computer has the words of, which it follows by its own key, and the block it was told them
/// in, by which this telling is known from a later one.
pub const TOLD_ON: Map<(Vec<u8>, Called), u64> = Map::new("own-told-on/");
/// The files a computer was told a talk by from that block on, each by the key it waits under, sealed to that
/// computer, those the talk began with first. All of them stand here until that computer says that it
/// removed them, also once the talk is another's or nobody's: no row else names a file that nobody took.
pub const FILES: Map<(Vec<u8>, Called, u64), Vec<Vec<u8>>> = Map::new("own-files/");
const TOLD: Map<Called, Told> = Map::new("own-told/");
const SAID: Map<Called, Said> = Map::new("own-said/");

pub(super) const TABLES: &[Table] = &[
    OWN.table(),
    OWN_OF.table(),
    OWN_IN.table(),
    TOLD_ON.table(),
    FILES.table(),
    TOLD.table(),
    SAID.table(),
];

/// The computer that was told the words of a talk, and the program that asked with them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Told {
    node: Vec<u8>,
    by: ProgramId,
}

/// What the person said in a talk since its open request was asked, as the next one holds it, and how many of
/// them the computer that has the talk was told.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Said {
    words: Vec<String>,
    told: u64,
}

/// Whether `program` runs `agent` now. None does while the agent is paused, nor once it is removed, and of one
/// that is removed identity refuses to say whom its program reads for.
fn runs(ctx: &QueryCtx, program: &ProgramId, agent: AccountNumber) -> Result<bool, Error> {
    if identity_role::known(ctx, agent)?.is_none_or(|known| known.revoked()) {
        return Ok(false);
    }
    let asker = Asker::Program {
        program: program.clone(),
        account: Some(agent),
    };
    let acts_as = ctx.ask_role(asked_of_identity::ReadFor { asker })?;
    Ok(acts_as.read() == Some(ReadsFor::Account(agent)))
}

fn by_its_runner(ctx: &ExecCtx, agent: AccountNumber) -> Result<(), Error> {
    let sender = ctx.env().sending_program()?;
    match runs(ctx, &sender, agent)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "{sender} asks this for account {agent}, whose words only the program that runs it asks with"
        ))),
    }
}

/// `own` as it goes into the ask of a request, whose sender has to be the program that runs the agent, as
/// that agent: a person's app gives the words it names to whoever answers.
pub(super) fn ask(
    ctx: &ExecCtx,
    own: Own,
    looks_up: Option<Lookup>,
    delivery: &Delivery,
) -> Result<OwnAsk, Error> {
    by_its_runner(ctx, own.agent)?;
    if identity_role::asker(ctx)? != Some(own.agent) {
        return Err(unauthorized(format!(
            "what is said to account {} is asked as that account",
            own.agent
        )));
    }
    if !(is_item(&own.item) && is_of(own.agent, &own.item)) {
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
        let talk = called(own);
        OWN_OF.insert(ctx, &(own.person, call));
        OWN_IN.insert(ctx, &(talk.clone(), call));
        OWN.put(ctx, &call, &(own.person, talk));
    }
}

pub(super) fn forgotten(ctx: &ExecCtx, call: u64) -> Result<(), Error> {
    let Some((person, talk)) = OWN.get(ctx, &call)? else {
        return Ok(());
    };
    OWN_OF.remove(ctx, &(person, call));
    OWN_IN.remove(ctx, &(talk.clone(), call));
    OWN.remove(ctx, &call);
    if open_in(ctx, &talk)?.is_empty() {
        SAID.remove(ctx, &talk);
    }
    Ok(())
}

pub(super) fn said(ctx: &ExecCtx, talk: Called, words: String) -> Result<(), Error> {
    by_its_runner(ctx, talk.0)?;
    if open_in(ctx, &talk)?.is_empty() {
        return Ok(());
    }
    let mut said = SAID.get(ctx, &talk)?.unwrap_or_default();
    said.words.push(words);
    SAID.put(ctx, &talk, &said);
    Ok(())
}

/// What the computer that has a talk was not told yet of what the person said since.
fn untold(ctx: &QueryCtx, talk: &Called) -> Result<Option<Asks>, Error> {
    let said = SAID.get(ctx, talk)?.unwrap_or_default();
    let upto = said.words.len() as u64;
    let words = said.words.into_iter().skip(said.told as usize);
    Ok((said.told < upto).then(|| Asks::Said {
        words: words.collect(),
        upto,
    }))
}

/// The computer that has the words of a talk. None once whoever asked with them runs its agent no more.
fn holder(ctx: &QueryCtx, talk: &Called) -> Result<Option<Vec<u8>>, Error> {
    let Some(Told { node, by }) = TOLD.get(ctx, talk)? else {
        return Ok(None);
    };
    Ok(runs(ctx, &by, talk.0)?.then_some(node))
}

/// The computer that has the words of the talk a request is of, which is asked ahead of others that may.
pub(super) fn near(ctx: &QueryCtx, ask: &Ask) -> Result<Option<Vec<u8>>, Error> {
    match &ask.own.0 {
        Some(OwnAsk { own, .. }) => holder(ctx, &called(own)),
        None => Ok(None),
    }
}

pub(super) fn near_call(ctx: &QueryCtx, call: u64) -> Result<Option<Vec<u8>>, Error> {
    match OWN.get(ctx, &call)? {
        Some((_, talk)) => holder(ctx, &talk),
        None => Ok(None),
    }
}

/// The computer that a request was given to was told words that wait under `key`: all of the talk's, or what
/// the person said since the request was asked, `upto` so many of it.
pub(super) fn told(
    ctx: &ExecCtx,
    attempt: &Attempt,
    key: Vec<u8>,
    upto: Option<u64>,
) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let (talk, by) = given(ctx, attempt, &node)?;
    match upto {
        None => told_whole(ctx, talk, Told { node, by }, key),
        Some(upto) => told_beside(ctx, (node, talk), key, upto),
    }
}

/// The talk of a request that `node` is at with `attempt`, and the program that asked it.
fn given(ctx: &QueryCtx, attempt: &Attempt, node: &[u8]) -> Result<(Called, ProgramId), Error> {
    let call = attempt.call;
    let assigned = ASSIGNMENTS.get(ctx, &call)?.and_then(AttemptState::active);
    let is_open = assigned.is_some_and(|assigned| assigned.attempt == *attempt);
    let open = halo_queue::call_of(ctx, call)?.filter(|open| is_open & (open.node == node));
    let talk = OWN.get(ctx, &call)?.zip(open);
    talk.map(|((_, talk), open)| (talk, open.requester)).ok_or_else(|| {
        wrong_state(format!(
            "attempt {} at call {call} is over, or is no request of this computer's whose words are told",
            attempt.turn
        ))
    })
}

/// A computer that had the words before has them no more: what this one adds is told to it alone.
fn told_whole(ctx: &ExecCtx, talk: Called, told: Told, key: Vec<u8>) -> Result<(), Error> {
    if holder(ctx, &talk)?.as_ref() == Some(&told.node) {
        return Err(wrong_state(format!(
            "this computer has the words of talk {} of account {} already",
            talk.1, talk.0
        )));
    }
    let_go(ctx, talk.clone())?;
    let since = ctx.env().height;
    TOLD.put(ctx, &talk, &told);
    TOLD_ON.put(ctx, &(told.node.clone(), talk.clone()), &since);
    FILES.put(ctx, &(told.node, talk, since), &vec![key]);
    Ok(())
}

fn told_beside(ctx: &ExecCtx, on: (Vec<u8>, Called), key: Vec<u8>, upto: u64) -> Result<(), Error> {
    let said = SAID.get(ctx, &on.1)?;
    let said = said.filter(|said| (said.told < upto) & (upto <= said.words.len() as u64));
    let (Some(said), Some(since)) = (said, TOLD_ON.get(ctx, &on)?) else {
        return Err(wrong_state(format!(
            "this computer lacks nothing that was said in talk {} of account {}, or has none of it",
            on.1.1, on.1.0
        )));
    };
    SAID.put(ctx, &on.1, &Said { told: upto, ..said });
    let on = (on.0, on.1, since);
    let mut files = FILES.get(ctx, &on)?.unwrap_or_default();
    files.push(key);
    FILES.put(ctx, &on, &files);
    Ok(())
}

/// This computer has the words it was told at `since` no more, and removed the first `files` of the files
/// they came by. Where it was told more meanwhile all stay named, for it to remove that as well. The words of
/// a later telling it still has.
pub(super) fn told_no_more(
    ctx: &ExecCtx,
    talk: Called,
    (since, files): (u64, u64),
) -> Result<(), Error> {
    let on = (ctx.env().signer()?, talk, since);
    let named = FILES.get(ctx, &on)?.unwrap_or_default();
    if named.len() as u64 == files {
        FILES.remove(ctx, &on);
    }
    let (node, talk, since) = on;
    match has(ctx, (&node, &talk), since)? {
        true => let_go(ctx, talk),
        false => Ok(()),
    }
}

fn has(ctx: &QueryCtx, (node, talk): (&[u8], &Called), since: u64) -> Result<bool, Error> {
    let told = TOLD_ON.get(ctx, &(node.to_vec(), talk.clone()))?;
    Ok(told == Some(since))
}

fn let_go(ctx: &ExecCtx, talk: Called) -> Result<(), Error> {
    if let Some(Told { node, .. }) = TOLD.get(ctx, &talk)? {
        TOLD.remove(ctx, &talk);
        TOLD_ON.remove(ctx, &(node, talk.clone()));
    }
    if let Some(said) = SAID.get(ctx, &talk)? {
        SAID.put(ctx, &talk, &Said { told: 0, ..said });
    }
    Ok(())
}

pub(super) fn rests(ctx: &ExecCtx, talk: Called) -> Result<(), Error> {
    by_its_runner(ctx, talk.0)?;
    let_go(ctx, talk)
}

fn open_in(ctx: &QueryCtx, talk: &Called) -> Result<Vec<u64>, Error> {
    let page = PageRequest::first(u64::from(MAX_PAGE));
    let open = OWN_IN.range_of(ctx, talk, &page)?.items.into_iter();
    Ok(open.map(|(_, call)| call).collect())
}

/// Whether a computer has the words of a talk and no open request of it is another's.
pub(super) fn is_held(ctx: &QueryCtx, talk: &Called) -> Result<bool, Error> {
    let Some(node) = holder(ctx, talk)? else {
        return Ok(false);
    };
    for call in open_in(ctx, talk)? {
        if halo_queue::call_of(ctx, call)?.is_some_and(|call| call.node != node) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn due_of(ctx: &QueryCtx, call: u64, node: &[u8]) -> Result<Option<Due>, Error> {
    let assigned = ASSIGNMENTS.get(ctx, &call)?.and_then(AttemptState::active);
    let open = halo_queue::call_of(ctx, call)?.filter(|open| open.node == node);
    let (Some(call), Some(assigned)) = (open, assigned) else {
        return Ok(None);
    };
    let Some(OwnAsk { own, .. }) = ask_of(&call)?.own.0 else {
        return Ok(None);
    };
    Ok(Some(Due {
        call,
        attempt: assigned.attempt,
        under: encryption_role::chain::key(ctx, &own.of)?,
    }))
}

fn all_due(ctx: &QueryCtx, (node, talk): (&[u8], &Called)) -> Result<Vec<Due>, Error> {
    let open = open_in(ctx, talk)?.into_iter();
    let due = open.map(|call| due_of(ctx, call, node));
    let due: Result<Vec<Option<Due>>, Error> = due.collect();
    Ok(due?.into_iter().flatten().collect())
}

/// How a talk stands for `node`, which was told its words at `since`.
pub(super) fn now(
    ctx: &QueryCtx,
    (node, talk): (&[u8], &Called),
    since: u64,
) -> Result<Now, Error> {
    let has_them = has(ctx, (node, talk), since)? & holder(ctx, talk)?.is_some();
    let due = has_them.then(|| all_due(ctx, (node, talk)));
    let files = FILES.get(ctx, &(node.to_vec(), talk.clone(), since))?;
    Ok(Now {
        due: due.transpose()?,
        files: files.unwrap_or_default(),
    })
}

fn round(ctx: &QueryCtx, call: u64) -> Result<OwnRound, Error> {
    let (ask, by, at) = match halo_queue::waiting(ctx, call)? {
        Some(waiting) => {
            let ask = abi::decode(&waiting.ask).map_err(error_from)?;
            (ask, waiting.requester, None)
        }
        None => {
            let open = open_call(ctx, call)?;
            let turn = feeds::turn_of(ctx, call)?;
            let ask = ask_of(&open)?;
            let at = turn.map(|turn| At {
                node: open.node,
                turn,
                since: open.assigned,
            });
            (ask, open.requester, at)
        }
    };
    let Ask { body, own, .. } = ask;
    let OwnAsk { own, looks_up } =
        (own.0).ok_or_else(|| wrong_state(format!("call {call} says its words in the clear")))?;
    let asks = looks_up.map_or(Asks::Model(body), Asks::LooksUp);
    let talk = called(&own);
    let is_run = runs(ctx, &by, own.agent)?;
    let at = at.filter(|_| is_run);
    let held_at = holder(ctx, &talk)?;
    let has_asked = at
        .as_ref()
        .is_some_and(|at| held_at.as_ref() == Some(&at.node));
    let lacks = match has_asked {
        true => untold(ctx, &talk)?,
        false => None,
    };
    Ok(OwnRound {
        call,
        own,
        is_told: has_asked & lacks.is_none(),
        asks: lacks.unwrap_or(asks),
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

/// Nobody may where the computer has the words of the talk, and of what was said in it since, nor where
/// whoever asked runs its agent no more.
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
    if !runs(ctx, &call.requester, own.agent)? {
        return Ok(None);
    }
    let talk = called(&own);
    let has_asked = holder(ctx, &talk)?.as_deref() == Some(node);
    if has_asked && untold(ctx, &talk)?.is_none() {
        return Ok(None);
    }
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
        | Report::RefusedRenewal { .. }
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
