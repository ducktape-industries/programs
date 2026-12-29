//! What a followed channel brings next: gathered while its releases are fetched and judged, and asked
//! of the validators as one vote once all of them are here and their publisher said that they go
//! together (README, "One vote for all that came").
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, Outcome, QueryCtx, Reply as Wanted, unauthorized};
use crosspond_trait::LinkId;
use protocol::Peer;
use release_protocol::{Bundled, What};
use scheduler_contract::{RunRefused, When};
use store::{PageRequest, PageResponse};

use crate::composing::{Composed, composed};
use crate::rules::{
    PAGE, arrival, ask_what_it_replaces, came_from, code_under, is_the_votes, move_to, origin_of,
    puts_code_alone, standing_of, where_a_set_lands,
};
use crate::state::{COMING, FOLLOWS, HELD_FOR, PENDING, Pending, SAID_OF};
use crate::{Arrival, Coming, Op, State};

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
        ..kept(ctx, key)?
    };
    COMING.put(ctx, key, &coming);
    Ok(())
}

/// Counts an arrival where its state puts it, and has the validators asked as the last one settles.
pub(crate) fn moved(ctx: &ExecCtx, arrived: &Arrival) -> Result<(), Error> {
    let key = came_from(arrived);
    let was = kept(ctx, &key)?;
    let mut coming = was.clone();
    let is_on_the_way = matches!(arrived.state, State::Requesting | State::Held);
    count(&mut coming.on_the_way, arrived.n, is_on_the_way);
    count(&mut coming.waiting, arrived.n, waits_for_the_vote(arrived));
    if matches!(arrived.state, State::Landed | State::Superseded) {
        SAID_OF.remove(ctx, &arrived.n);
    }
    if coming != was {
        COMING.put(ctx, &key, &coming);
    }
    let was_the_last = was.on_the_way.contains(&arrived.n) && coming.on_the_way.is_empty();
    match was_the_last {
        true => ask_once_whole(ctx, key),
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
    ask_once_whole(ctx, key)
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
    let asks = scheduler_contract::Op::ScheduleTold {
        when: When::Height(env.height + 1),
        target: env.program.clone(),
        payload: abi::encode(&Op::AskForVotes {
            link,
            channel: channel.clone(),
        }),
        told: RunRefused::told_as(|refused| Op::NotAsked {
            link,
            channel,
            refused,
        }),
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
    let waiting = coming.waiting.iter().map(|n| arrival(ctx, *n));
    let waiting = waiting.collect::<Result<Vec<_>, _>>()?;
    let waits_to_hear = ask_what_each_replaces(ctx, &waiting)?;
    if waits_to_hear {
        return Ok(());
    }
    let Composed { update, holds } = composed(ctx, &waiting)?;
    let holds_nothing_new = holds.is_subset(&coming.asked);
    let motion = update.motion().filter(|_| !holds_nothing_new);
    let Some(motion) = motion else {
        return Ok(());
    };
    let says = each_word_said_of(ctx, &holds, &says)?;
    let of_the_core = waiting
        .iter()
        .filter(|arrived| holds.contains(&arrived.n))
        .find(|arrived| matches!(arrived.released.what, What::Core { .. }))
        .map(|arrived| arrived.released.note.as_str());
    let coming = Coming {
        asked: holds,
        refused: None,
        ..coming
    };
    COMING.put(ctx, &key, &coming);
    let says = match says.is_empty() {
        true => of_the_core.unwrap_or_default(),
        false => &says,
    };
    let ask = valset_contract::Op::Ask {
        motion,
        note: update.note(says),
    };
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let id = ctx.emit(valset, &ask, Wanted::Wanted);
    let (link, channel) = key;
    PENDING.put(ctx, &id.seq, &Pending::Ask { link, channel });
    Ok(())
}

/// Asks what the code each release replaces is, where nothing said it yet, and answers whether one
/// has to wait for that: it is on its way again until then.
fn ask_what_each_replaces(ctx: &ExecCtx, waiting: &[Arrival]) -> Result<bool, Error> {
    let mut waits_to_hear = false;
    for arrived in waiting {
        let what = &arrived.released.what;
        if is_the_votes(what) {
            continue;
        }
        let standing = standing_of(ctx, what, where_a_set_lands(ctx))?;
        let Some(over) = code_under(ctx, what, standing.as_ref())? else {
            continue;
        };
        if origin_of(ctx, arrived.link, over)?.is_none() {
            ask_what_it_replaces(ctx, arrived, over)?;
        }
        if origin_of(ctx, arrived.link, over)?.is_none() {
            move_to(ctx, &mut arrived.clone(), State::Requesting)?;
            waits_to_hear = true;
        }
    }
    Ok(waits_to_hear)
}

pub(crate) fn asked(ctx: &ExecCtx, key: Channel, outcome: &Outcome) -> Result<(), Error> {
    match outcome {
        Outcome::Applied { .. } => Ok(()),
        Outcome::Rejected(refused) => {
            let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
            for n in kept(ctx, &key)?.asked {
                HELD_FOR.insert(ctx, &(valset.clone(), n));
            }
            keep_refusal(ctx, key, refused.message.clone())
        }
    }
}

pub(crate) fn not_asked(
    ctx: &ExecCtx,
    link: LinkId,
    channel: String,
    refused: RunRefused,
) -> Result<(), Error> {
    ctx.sent_by(ctx.env().role(abi::role::SCHEDULER)?)?;
    keep_refusal(ctx, (link, channel), refused.refusal.sentence)
}

fn keep_refusal(ctx: &ExecCtx, key: Channel, why: String) -> Result<(), Error> {
    let coming = Coming {
        asked: BTreeSet::new(),
        refused: Some(why),
        ..kept(ctx, &key)?
    };
    COMING.put(ctx, &key, &coming);
    Ok(())
}

/// Newer rules began, and code that needed them was left out until now.
pub(crate) fn rules_began(ctx: &ExecCtx) -> Result<(), Error> {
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
