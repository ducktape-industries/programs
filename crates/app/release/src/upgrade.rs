//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx, QueryCtx, decoded};
use crosspond_trait::LinkId;
use moves::Move;
use store::{MoveReached, REACHED};

use crate::along::ask_each_channel_again;
use crate::rules::{
    gather_kept, hear_of_networks_it_keeps, index_published, judge_what_waits, tell_no_more,
};
use crate::state::{
    BREAKS, BUNDLED_TO, BUNDLES, CARRIES, CAUGHT_UP_TO, COMING, IDLE_FOLLOWERS, ISSUED, MEETS,
    NEWEST, NEXT_IN, Place, SAYS, SENT_TO, SUBSCRIBERS, TOLD_TO, TURNED_DOWN, Told, WAITED,
    Waiting,
};
use crate::telling::{catch_up_apart, keep_told, last_place, tell_from_the_first};
use crate::{Op, PROGRAM, PageRequest};

const ROWS: u64 = 100;
const FOLLOWERS: u64 = ROWS / 2;
pub(crate) const CODES_BY_CHANNEL: &str = "codes by channel";
pub(crate) const WHAT_EACH_CARRIES: &str = "what each channel carries, in order";
pub(crate) const HEARD_AGAIN: &str = "what each followed channel carries, heard again";
/// Walked again as each new code of release's own lands, which finds anew what codes say of each other:
/// the one before may have read them otherwise.
pub(crate) const WHAT_WAITS: &str = "what waits, judged by the code that runs";
pub(crate) const THOSE_WHO_BEGAN: &str = "those who began to follow meanwhile";

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(ROWS),
    }
}

pub(crate) const MOVES: &[Move] = &[
    Move::new(CODES_BY_CHANNEL, |ctx, after| {
        index_published(ctx, &page(after))
    })
    .into(&[ISSUED.table()]),
    Move::new("what each channel brings", |ctx, after| {
        gather_kept(ctx, &page(after))
    })
    .refilling(&[COMING.table()]),
    Move::new("notices of what waited", |ctx, after| {
        let taken = moves::take(ctx, &[WAITED], after, ROWS);
        for (_, row) in taken.rows {
            let waiting: Waiting = decoded(PROGRAM, "a row of what waited", &row.value)?;
            tell_no_more(ctx, &waiting)?;
        }
        Ok(taken.next)
    })
    .out_of(&[WAITED]),
    Move::new(WHAT_EACH_CARRIES, put_in_order).refilling(&[CARRIES.table()]),
    Move::new(
        "pages under way before older code ran",
        free_of_pages_before,
    )
    .into(&[TOLD_TO.table(), IDLE_FOLLOWERS.table()]),
    Move::new("how far each follower was told", place_the_others)
        .into(&[TOLD_TO.table(), IDLE_FOLLOWERS.table()]),
    Move::new(THOSE_WHO_BEGAN, begin_those_who_wait).out_of(&[CAUGHT_UP_TO.prefix()]),
    Move::new("how far each release was told let go", |ctx, after| {
        Ok(moves::clear(ctx, TOLD_BY_RELEASE, after, ROWS))
    })
    .out_of(TOLD_BY_RELEASE),
    Move::new(HEARD_AGAIN, |ctx, after| {
        ask_each_channel_again(ctx, after, FOLLOWERS)
    })
    .into(&[TURNED_DOWN.table()]),
    Move::new(WHAT_WAITS, |ctx, after| judge_what_waits(ctx, &page(after))).clearing(&[
        SAYS.table(),
        BREAKS.table(),
        MEETS.table(),
    ]),
];

const TOLD_BY_RELEASE: &[&str] = &[SENT_TO.prefix(), BUNDLED_TO.prefix()];

pub(crate) fn has_walked(ctx: &QueryCtx, walk: &str) -> Result<bool, Error> {
    let reached = REACHED.get(ctx, &walk.to_owned())?;
    Ok(reached == Some(MoveReached::End))
}

fn put_in_order(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let newest = NEWEST.batch(ctx, after.as_deref(), ROWS)?;
    for ((channel, _), n) in newest.rows {
        let last = NEXT_IN.get(ctx, &channel)?.map(|next| next - 1);
        let said_of = BUNDLES.get(ctx, &channel)?.map(|said| said.n);
        CARRIES.insert(ctx, &(channel.clone(), (n, 0)));
        let has_a_word = last == Some(n) && said_of == Some(n);
        if has_a_word {
            CARRIES.insert(ctx, &(channel, (n, 1)));
        }
    }
    Ok(newest.next)
}

fn free_of_pages_before(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let kept = TOLD_TO.batch(ctx, after.as_deref(), FOLLOWERS)?;
    for (follower, told) in kept.rows {
        match SUBSCRIBERS.has(ctx, &follower) {
            true => place(ctx, follower, told.up_to)?,
            false => keep_told(ctx, &follower, None)?,
        }
    }
    Ok(kept.next)
}

fn place_the_others(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let followers = SUBSCRIBERS.batch(ctx, after.as_deref(), FOLLOWERS)?;
    let others = followers.rows.into_iter().map(|(follower, ())| follower);
    for follower in others.filter(|follower| !TOLD_TO.has(ctx, follower)) {
        let up_to = told_by_earlier_builds(ctx, &follower)?;
        place(ctx, follower, up_to)?;
    }
    Ok(followers.next)
}

fn place(ctx: &ExecCtx, follower: (String, LinkId), up_to: Place) -> Result<(), Error> {
    let last = last_place(ctx, &follower.0)?.unwrap_or_default();
    let idle = Told {
        up_to: up_to.min(last),
        awaits: None,
    };
    keep_told(ctx, &follower, Some(&idle))?;
    let is_behind = idle.up_to < last;
    if is_behind {
        catch_up_apart(ctx, follower);
    }
    Ok(())
}

fn told_by_earlier_builds(
    ctx: &QueryCtx,
    (channel, link): &(String, LinkId),
) -> Result<Place, Error> {
    let last = last_place(ctx, channel)?.unwrap_or_default();
    let not_yet = |told_to: &Option<LinkId>| told_to.is_none_or(|told_to| *link > told_to);
    let under_way = SENT_TO.scan(ctx, SENT_TO.prefix_of(channel))?;
    let missed = under_way.iter().find(|(_, told_to)| not_yet(told_to));
    let misses_the_word = BUNDLED_TO.get(ctx, channel)?.as_ref().is_some_and(not_yet);
    Ok(match missed {
        Some(((_, n), _)) => (n - 1, 0),
        None if misses_the_word => (last.0, 0),
        None => last,
    })
}

fn begin_those_who_wait(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let waiting = moves::take(ctx, &[CAUGHT_UP_TO.prefix()], moves::row(after), FOLLOWERS);
    for (_, row) in waiting.rows {
        let follower = CAUGHT_UP_TO.key_of(&row.key)?;
        tell_from_the_first(ctx, &follower)?;
        catch_up_apart(ctx, follower);
    }
    let began_meanwhile = CAUGHT_UP_TO.prefix_of(&()).limit(1);
    let is_any_left = !CAUGHT_UP_TO.entries(ctx, began_meanwhile)?.is_empty();
    Ok(waiting.next.or(moves::more(is_any_left)))
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    hear_of_networks_it_keeps(ctx)?;
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
