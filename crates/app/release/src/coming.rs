//! What a followed channel brings next: gathered while its releases are fetched and judged, and asked
//! of the validators once all of them are here and their publisher said that they go together, while what
//! only a person can choose is held for review (README, "One vote for all that came").
use std::collections::{BTreeMap, BTreeSet};

use ::program::{BlobId, Error, ExecCtx, Outcome, QueryCtx, Reply as Wanted, unauthorized};
use crosspond_trait::LinkId;
use protocol::Peer;
use release_protocol::{Bundled, What};
use scheduler_role::{RunRefused, When};
use store::{PageRequest, PageResponse};

use crate::codes::{self, Codes};
use crate::composing::{Asks, Composed, composed};
use crate::newer_rules::ask_to_begin;
use crate::rules::{
    PAGE, arrival, ask_what_it_replaces, blob_ids, came_from, code_under, is_the_votes,
    judge_those_that_lack, move_to, origin_of, puts_code_alone, standing_of, stands_there,
    takes_on, takes_the_place_of, where_a_set_lands,
};
use crate::state::{
    ARRIVALS, ASKED_OVER, AUTO, COMES_WITH, COMING, FOLLOWS, HELD_FOR, PENDING, Pending, SAID_OF,
};
use crate::{Arrival, Coming, Op, State, along};

type Channel = (LinkId, String);

fn kept(ctx: &QueryCtx, key: &Channel) -> Result<Coming, Error> {
    let nothing_yet = || Coming {
        link: key.0,
        channel: key.1.clone(),
        ..Coming::default()
    };
    Ok(COMING.get(ctx, key)?.unwrap_or_else(nothing_yet))
}

pub(crate) fn waits_for_the_vote(arrived: &Arrival) -> bool {
    let what = &arrived.released.what;
    let may_be_voted = puts_code_alone(what) || is_the_votes(what);
    arrived.state == State::ReadyToSet && may_be_voted
}

/// Whether an arrival is judged with what its channel asks for next: it waits for the vote, or was held
/// back from it for a person.
pub(crate) fn is_waiting(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    let coming = kept(ctx, &came_from(arrived))?;
    Ok(coming.waiting.contains(&arrived.n))
}

pub(crate) fn waiting(ctx: &QueryCtx, key: &Channel) -> Result<BTreeSet<u64>, Error> {
    Ok(kept(ctx, key)?.waiting)
}

/// `held` is judged by itself from now on, not with what its channel asks for next.
pub(crate) fn leaves_what_waits(ctx: &ExecCtx, held: &Arrival) -> Result<(), Error> {
    let key = came_from(held);
    let mut coming = kept(ctx, &key)?;
    coming.waiting.remove(&held.n);
    COMING.put(ctx, &key, &coming);
    Ok(())
}

/// The releases that wait for the vote and whose code takes on `role`, which nobody fills yet.
pub(crate) fn waits_to_fill(codes: &Codes<'_>, role: &str) -> Result<Vec<Arrival>, Error> {
    let mut fills = Vec::new();
    for (_, coming) in COMING.all(codes.ctx)? {
        for n in coming.waiting {
            let arrived = arrival(codes.ctx, n)?;
            if takes_on(codes, &arrived.released.what)
                .iter()
                .any(|taken| taken == role)
            {
                fills.push(arrived);
            }
        }
    }
    Ok(fills)
}

/// A release came that its channel had not brought before, so its publisher may send more; one that
/// speaks no version with that word never says it, and each of its releases stands by itself.
pub(crate) fn begins(ctx: &ExecCtx, key: &Channel) -> Result<(), Error> {
    let word = release_protocol::Op::Bundled(Bundled {
        channel: key.1.clone(),
        note: String::new(),
    });
    let says_it_later = protocol::can_say(ctx, key.0, &word)?;
    let coming = Coming {
        says: (!says_it_later).then(String::new),
        refused: None,
        ..kept(ctx, key)?
    };
    COMING.put(ctx, key, &coming);
    Ok(())
}

/// Releases of one channel held while release was to Set them itself are judged for the vote from now on,
/// with the rest that waits, and stay held until that says otherwise.
pub(crate) fn join_what_waits(ctx: &ExecCtx, held: &[Arrival]) -> Result<(), Error> {
    let Some(key) = held.first().map(came_from) else {
        return Ok(());
    };
    let mut coming = kept(ctx, &key)?;
    coming.waiting.extend(held.iter().map(|arrived| arrived.n));
    COMING.put(ctx, &key, &coming);
    ask_once_whole(ctx, key)
}

/// Counts an arrival where its state puts it, and has the validators asked as the last one settles.
pub(crate) fn moved(ctx: &ExecCtx, arrived: &Arrival) -> Result<(), Error> {
    let key = came_from(arrived);
    let was = kept(ctx, &key)?;
    let mut coming = was.clone();
    let is_on_the_way = matches!(arrived.state, State::Requesting | State::Held);
    count(&mut coming.on_the_way, arrived.n, is_on_the_way);
    let is_held_back = why_held(&arrived.state).is_some() && was.waiting.contains(&arrived.n);
    let is_waiting = waits_for_the_vote(arrived) || is_held_back;
    count(&mut coming.waiting, arrived.n, is_waiting);
    if matches!(arrived.state, State::Landed | State::Superseded) {
        SAID_OF.remove(ctx, &arrived.n);
        ASKED_OVER.remove(ctx, &arrived.n);
        COMES_WITH.remove(ctx, &arrived.n);
    }
    if matches!(arrived.state, State::Superseded | State::Withdrawn) {
        for code in blob_ids(&arrived.released.what) {
            codes::forget(ctx, code)?;
        }
    }
    if coming != was {
        COMING.put(ctx, &key, &coming);
    }
    let was_the_last = was.on_the_way.contains(&arrived.n) && coming.on_the_way.is_empty();
    match was_the_last {
        true => settles(ctx, key, Some(arrived.n)),
        false => Ok(()),
    }
}

/// Whether a channel may still bring something besides `arrived`: its publisher has yet to say that it
/// sent all, or some of that is not judged yet.
pub(crate) fn brings_more(ctx: &QueryCtx, arrived: &Arrival) -> Result<bool, Error> {
    let coming = kept(ctx, &came_from(arrived))?;
    let brings_others = coming.on_the_way.iter().any(|n| *n != arrived.n);
    Ok(coming.says.is_none() || brings_others)
}

/// Whether a vote for what a channel brought could not be asked for.
pub(crate) fn was_refused(ctx: &QueryCtx, key: &Channel) -> Result<bool, Error> {
    Ok(kept(ctx, key)?.refused.is_some())
}

/// Whether nobody hears of a release that waits for the vote, since that could not be asked for.
pub(crate) fn is_unheard_of(ctx: &QueryCtx, waits: &Arrival) -> Result<bool, Error> {
    let coming = kept(ctx, &came_from(waits))?;
    let is_asked_for = coming.asked.contains(&waits.n);
    Ok(coming.refused.is_some() && coming.waiting.contains(&waits.n) && !is_asked_for)
}

/// The code whose place `arrived` was to take is gone, and `runs` is there instead: a vote asked for
/// before leaves it out, with all that needs it, so its channel's validators are asked anew.
pub(crate) fn goes_over_another(
    ctx: &ExecCtx,
    arrived: &Arrival,
    runs: Option<BlobId>,
) -> Result<(), Error> {
    let key = came_from(arrived);
    let coming = kept(ctx, &key)?;
    let waits = coming.waiting.contains(&arrived.n) && coming.asked.contains(&arrived.n);
    match waits && !is_asked_for(ctx, &coming, (&arrived.n, &runs))? {
        true => ask_once_whole(ctx, key),
        false => Ok(()),
    }
}

/// Another core was chosen while `arrived` waits. A vote for a core names the choice before it and no
/// code, so one asked for before that is void.
pub(crate) fn comes_after_another(ctx: &ExecCtx, arrived: &Arrival) {
    ASKED_OVER.remove(ctx, &arrived.n);
}

/// Whether the last votes asked for hold an arrival over this very code. No row says so of one an
/// earlier build asked for, nor of a core whose vote is void.
fn is_asked_for(
    ctx: &QueryCtx,
    coming: &Coming,
    (n, over): (&u64, &Option<BlobId>),
) -> Result<bool, Error> {
    Ok(coming.asked.contains(n) && ASKED_OVER.get(ctx, n)?.as_ref() == Some(over))
}

fn holds_more(ctx: &QueryCtx, coming: &Coming, asks: &Asks) -> Result<bool, Error> {
    for held in &asks.holds {
        if !is_asked_for(ctx, coming, held)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Where all a channel brings is here and judged, has the validators asked for what waits, and what is
/// held judged again if nothing that came brings what it lacks: nobody was told of that while more could
/// come. `last` was judged with all the others here.
fn settles(ctx: &ExecCtx, key: Channel, last: Option<u64>) -> Result<(), Error> {
    ask_once_whole(ctx, key.clone())?;
    settles_the_held(ctx, &key, last)
}

fn settles_the_held(ctx: &ExecCtx, key: &Channel, last: Option<u64>) -> Result<(), Error> {
    let coming = kept(ctx, key)?;
    let is_whole = coming.says.is_some() && coming.on_the_way.is_empty();
    match is_whole && AUTO.has(ctx, key) {
        true => judge_those_that_lack(ctx, key, last),
        false => Ok(()),
    }
}

fn count(numbers: &mut BTreeSet<u64>, n: u64, is_one: bool) {
    match is_one {
        true => numbers.insert(n),
        false => numbers.remove(&n),
    };
}

pub(crate) fn bundled(ctx: &ExecCtx, peer: &Peer, bundled: Bundled) -> Result<(), Error> {
    let key = (peer.link, bundled.channel);
    if !FOLLOWS.has(ctx, &key) {
        let (link, channel) = key;
        return Err(unauthorized(format!(
            "this network follows no {channel} over link {link}"
        )));
    }
    let was = kept(ctx, &key)?;
    for n in was.on_the_way.union(&was.waiting) {
        let said = SAID_OF.get(ctx, n)?;
        let is_said_anew = was.says.is_some() && said == was.says;
        let is_about_it = said.is_none() || is_said_anew;
        if is_about_it {
            SAID_OF.put(ctx, n, &bundled.note);
        }
    }
    let coming = Coming {
        says: Some(bundled.note),
        ..was
    };
    COMING.put(ctx, &key, &coming);
    settles(ctx, key, None)
}

fn each_word_said_of(ctx: &QueryCtx, holds: &BTreeSet<u64>, newest: &str) -> Result<String, Error> {
    let mut words = Vec::new();
    for n in holds.iter().rev() {
        let said = SAID_OF.get(ctx, n)?.unwrap_or_else(|| newest.to_owned());
        let is_new = !said.is_empty() && !words.contains(&said);
        if is_new {
            words.push(said);
        }
    }
    Ok(words.join("\n"))
}

/// Has what waits composed and asked for in the next block, in a run of its own, unless the channel
/// still brings something or is followed no more.
pub(crate) fn ask_once_whole(ctx: &ExecCtx, key: Channel) -> Result<(), Error> {
    let coming = kept(ctx, &key)?;
    let is_whole = coming.says.is_some() && coming.on_the_way.is_empty();
    let is_asked_for = is_whole && !coming.waiting.is_empty() && FOLLOWS.has(ctx, &key);
    if !is_asked_for {
        return Ok(());
    }
    let env = ctx.env();
    let (link, channel) = key;
    let asks = scheduler_role::Op::Book {
        when: When::Height(env.height + 1),
        target: env.program.clone(),
        payload: abi::encode(&Op::AskForVotes {
            link,
            channel: channel.clone(),
        }),
        told: Some(RunRefused::told_as(|refused| Op::NotAsked {
            link,
            channel,
            refused,
        })),
    };
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &asks, Wanted::None);
    Ok(())
}

pub(crate) fn ask_for_votes(ctx: &ExecCtx, link: LinkId, channel: String) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let key = (link, channel);
    let coming = kept(ctx, &key)?;
    let whole = coming.says.clone().filter(|_| coming.on_the_way.is_empty());
    let Some(says) = whole else {
        return Ok(());
    };
    let Some(waiting) = what_goes_in(ctx, &coming)? else {
        return Ok(());
    };
    let judged = codes::judged(ctx, |codes| {
        let split_off = waiting.iter().map(|each| along::split_off(codes, each));
        let split_off = split_off.collect::<Result<Vec<_>, _>>()?;
        Ok((split_off, composed(codes, &waiting)?))
    })?;
    let Some((split_off, composed)) = judged else {
        return ask_once_whole(ctx, key);
    };
    let mut brings_more = false;
    for (arrived, split_off) in waiting.iter().zip(split_off) {
        brings_more |= along::take_up(ctx, arrived, split_off)?;
    }
    if brings_more {
        return Ok(());
    }
    let Composed {
        known_newer,
        maybe_older,
        held_back,
        needs_rules,
        held_for,
    } = composed;
    ask_to_begin(ctx, needs_rules)?;
    for held in &held_for {
        HELD_FOR.insert(ctx, held);
    }
    hold_back(ctx, &waiting, &held_back)?;
    let coming = kept(ctx, &key)?;
    let mut asked = BTreeSet::new();
    let mut goes_out = Vec::new();
    for asks in [known_newer, maybe_older] {
        asked.extend(asks.holds.keys().copied());
        if holds_more(ctx, &coming, &asks)? {
            goes_out.push(asks);
        }
    }
    if goes_out.is_empty() {
        return Ok(());
    }
    for (n, over) in goes_out.iter().flat_map(|asks| &asks.holds) {
        ASKED_OVER.put(ctx, n, over);
    }
    let coming = Coming {
        asked,
        refused: None,
        ..coming
    };
    COMING.put(ctx, &key, &coming);
    for asks in goes_out {
        ask(ctx, &key, &waiting, &says, asks)?;
    }
    Ok(())
}

/// Holds for review each release that only a person can choose, which tells of it once for each reason,
/// and has one that no longer needs a person wait as the rest does.
fn hold_back(
    ctx: &ExecCtx,
    waiting: &[Arrival],
    held_back: &BTreeMap<u64, State>,
) -> Result<(), Error> {
    let waits = State::ReadyToSet;
    for arrived in waiting {
        let mut arrived = arrived.clone();
        let stands = held_back.get(&arrived.n).unwrap_or(&waits);
        if why_held(&arrived.state) != why_held(stands) {
            move_to(ctx, &mut arrived, stands.clone())?;
        }
        if arrived.state != *stands {
            arrived.state = stands.clone();
            ARRIVALS.put(ctx, &arrived.n, &arrived);
        }
    }
    Ok(())
}

pub(crate) fn why_held(state: &State) -> Option<&str> {
    match state {
        State::Review { why, .. } => Some(why),
        _ => None,
    }
}

fn ask(
    ctx: &ExecCtx,
    key: &Channel,
    waiting: &[Arrival],
    newest: &str,
    asks: Asks,
) -> Result<(), Error> {
    let holds: BTreeSet<u64> = asks.holds.keys().copied().collect();
    let says = each_word_said_of(ctx, &holds, newest)?;
    let of_the_core = waiting
        .iter()
        .filter(|arrived| holds.contains(&arrived.n))
        .find(|arrived| matches!(arrived.released.what, What::Core { .. }))
        .map(|arrived| arrived.released.note.as_str());
    let says = match says.is_empty() {
        true => of_the_core.unwrap_or_default(),
        false => &says,
    };
    let Some(motion) = asks.update.motion() else {
        return Ok(());
    };
    let offers = how_to_be_asked_no_more(ctx, key, &asks)?;
    let lines = [asks.note(says), offers.unwrap_or_default()];
    let lines: Vec<String> = lines.into_iter().filter(|line| !line.is_empty()).collect();
    let note = lines.join("\n");
    let from = None;
    let ask = validators_role::Op::Propose { motion, note, from };
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let id = ctx.emit(valset, &ask, Wanted::Wanted);
    let (link, channel) = key.clone();
    let pending = Pending::AskFor {
        link,
        channel,
        holds,
    };
    PENDING.put(ctx, &id.seq, &pending);
    Ok(())
}

fn how_to_be_asked_no_more(
    ctx: &ExecCtx,
    key: &Channel,
    asks: &Asks,
) -> Result<Option<String>, Error> {
    let is_by_hand = !AUTO.has(ctx, key);
    let is_an_option = is_by_hand && asks.holds_what_automatic_puts_in(&ctx.env().roles);
    if !is_an_option {
        return Ok(None);
    }
    let called = crosspond_trait::called(ctx, key.0)?;
    let from = called.unwrap_or_else(|| "that workspace".to_owned());
    Ok(Some(format!(
        "This request is for these versions alone. Later versions of apps from {from} can go in by themselves, so that nobody here is asked each time: turn that on in “About this workspace”, under Updates from, or have an agent here ask for it. These then go in too. What could go wrong or gives somebody a power still waits for a yes."
    )))
}

/// The releases that wait and have yet to go in: one whose change waits already stands there from now
/// on, whether or not that was heard. None while one has to wait for what the code it replaces is, which
/// is asked where nothing said it yet: it is on its way again until then.
fn what_goes_in(ctx: &ExecCtx, coming: &Coming) -> Result<Option<Vec<Arrival>>, Error> {
    let mut goes_in = Vec::new();
    let mut waits_to_hear = false;
    for n in &coming.waiting {
        let mut arrived = arrival(ctx, *n)?;
        let what = arrived.released.what.clone();
        let standing = standing_of(ctx, &what, where_a_set_lands(ctx))?;
        if stands_there(ctx, &mut arrived, standing.as_ref())? {
            continue;
        }
        let runs = code_under(ctx, &what, standing.as_ref())?;
        for over in takes_the_place_of(ctx, &arrived.released, runs)? {
            if origin_of(ctx, arrived.link, over)?.is_none() {
                ask_what_it_replaces(ctx, &arrived, over)?;
            }
            if origin_of(ctx, arrived.link, over)?.is_none() {
                move_to(ctx, &mut arrived, State::Requesting)?;
                waits_to_hear = true;
                break;
            }
        }
        goes_in.push(arrived);
    }
    Ok((!waits_to_hear).then_some(goes_in))
}

/// valset answered an ask for `holds`, or for all that was asked for where that is not known: what it
/// refused is asked for again, and any other ask stands.
pub(crate) fn asked(
    ctx: &ExecCtx,
    key: Channel,
    holds: Option<BTreeSet<u64>>,
    outcome: &Outcome,
) -> Result<(), Error> {
    let Outcome::Rejected(refused) = outcome else {
        return Ok(());
    };
    let coming = kept(ctx, &key)?;
    let holds = holds.unwrap_or_else(|| coming.asked.clone());
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    for n in &holds {
        HELD_FOR.insert(ctx, &(valset.clone(), *n));
    }
    keep_refusal(ctx, key, &coming.asked - &holds, refused.message.clone())
}

pub(crate) fn not_asked(
    ctx: &ExecCtx,
    link: LinkId,
    channel: String,
    refused: RunRefused,
) -> Result<(), Error> {
    ctx.sent_by(ctx.env().role(abi::role::SCHEDULER)?)?;
    keep_refusal(
        ctx,
        (link, channel),
        BTreeSet::new(),
        refused.refusal.sentence,
    )
}

/// Keeps why the vote for some of what a channel brought could not be asked for, `asked` being what
/// still is, and has what is held judged again: nobody hears of the others now.
fn keep_refusal(
    ctx: &ExecCtx,
    key: Channel,
    asked: BTreeSet<u64>,
    why: String,
) -> Result<(), Error> {
    let coming = Coming {
        asked,
        refused: Some(why),
        ..kept(ctx, &key)?
    };
    COMING.put(ctx, &key, &coming);
    settles_the_held(ctx, &key, None)
}

/// What was left out of the votes asked for may fit now.
pub(crate) fn ask_of_each_channel(ctx: &ExecCtx) -> Result<(), Error> {
    for (key, _) in FOLLOWS.all(ctx)? {
        ask_once_whole(ctx, key)?;
    }
    Ok(())
}

/// Nothing more of a channel is asked for once it is followed no more; what it brought stays.
pub(crate) fn unfollowed(ctx: &ExecCtx, key: &Channel) -> Result<(), Error> {
    let coming = Coming {
        says: None,
        asked: BTreeSet::new(),
        refused: None,
        ..kept(ctx, key)?
    };
    COMING.put(ctx, key, &coming);
    Ok(())
}

pub(crate) fn coming(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Coming>, Error> {
    let page = COMING.range(ctx, &page.bounded(PAGE))?;
    let mut page = page.map(|(_, coming)| coming);
    page.items.retain(|coming| {
        let key = (coming.link, coming.channel.clone());
        FOLLOWS.has(ctx, &key)
    });
    Ok(page)
}
