//! What triggers answers: each trigger and how it stands, each time one was met and what crossed it, and what
//! its links are called, stand at and end with.
use ::program::{Error, QueryCtx, Range};
use abi::open::{Later, Open};
use store::ends::WaitEnd;
use store::standings::{On, Stage, Standing, Tone};
use store::{Listing, Set};

use crate::figures::Asked;
use crate::state::{
    BEGAN, CROSSED, ENDED, FIRINGS, GROUPS, JUDGED, QUESTIONS, STANDING, TRIGGERS, firing,
    group_of, trigger,
};
use crate::{
    Card, Crossing, Firing, Line, Met, Over, PageRequest, PageResponse, PageRows, Query, Reply,
    Stopped, Trigger, TriggerId, Waited, firing_named,
};

pub(crate) fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Triggers { page } => Reply::Triggers(cards(ctx, &STANDING, "standing", &page)?),
        Query::Ended { page } => Reply::Triggers(cards(ctx, &ENDED, "ended", &page)?),
        Query::Trigger { trigger } => {
            let trigger = TRIGGERS.get(ctx, &trigger)?;
            let card = trigger.map(|trigger| card(ctx, &mut Asked::of(ctx), trigger));
            Reply::Trigger(card.transpose()?.map(Open::from))
        }
        Query::LongestUnjudged => {
            let first = JUDGED.scan(ctx, JUDGED.prefix_of(&()).limit(1))?.pop();
            let longest = first.map(|(judged, trigger)| Waited { trigger, judged });
            Reply::LongestUnjudged(longest.map(Open::from))
        }
        Query::Listed { page } => Reply::Listed(lines(ctx, &page)?),
        Query::Judged { triggers } => {
            let each = triggers.into_iter().map(|trigger| judged(ctx, trigger));
            Reply::Judged(each.collect::<Result<_, _>>()?)
        }
        Query::Firings {
            trigger: Some(trigger),
            page,
        } => Reply::Firings(firings_of(ctx, trigger, &page)?),
        Query::Firings {
            trigger: None,
            page,
        } => Reply::Firings(firings(ctx, &page)?),
        Query::Firing { trigger, firing } => {
            Reply::Firing(FIRINGS.get(ctx, &(trigger, firing))?.map(Open::from))
        }
        Query::Crossings {
            trigger,
            firing,
            page,
        } => Reply::Crossings(crossings(ctx, (trigger, firing), &page)?),
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| label(ctx, path))?)
        }
        Query::LinkStandings(ask) => {
            let mut asked = Asked::of(ctx);
            let standing = |path: &[String]| standing(ctx, &mut asked, path);
            Reply::LinkStandings(store::standings::answer(ctx, ask, standing)?)
        }
        Query::LinkEnds(ask) => {
            Reply::LinkEnds(store::ends::answer(ctx, ask, |path| end(ctx, path))?)
        }
    })
}

fn backwards(whole: Range, listing: &Listing) -> Range {
    let answered_from = listing.after().map(<[u8]>::to_vec);
    let one_more_says_if_a_page_follows = listing.limit().saturating_add(1);
    Range::new(whole.start, answered_from.or(whole.end))
        .reverse()
        .limit(one_more_says_if_a_page_follows)
}

fn card(ctx: &QueryCtx, asked: &mut Asked, trigger: Trigger) -> Result<Card, Error> {
    let last = FIRINGS.get(ctx, &(trigger.id, trigger.firings))?;
    let silent = asked.silent(&trigger)?;
    let question = Later(QUESTIONS.get(ctx, &trigger.id)?);
    let filed = Later(GROUPS.get(ctx, &trigger.id)?);
    Ok(Card {
        trigger,
        last,
        silent,
        question,
        filed,
    })
}

fn line(ctx: &QueryCtx, asked: &mut Asked, id: TriggerId) -> Result<Line, Error> {
    let trigger = trigger(ctx, id)?;
    let met = trigger.open.map(|n| firing(ctx, id, n)).transpose()?;
    let why = asked.silent(&trigger)?;
    Ok(Line {
        trigger: id,
        group: group_of(ctx, id)?,
        question: QUESTIONS.get(ctx, &id)?,
        set: trigger.set.time,
        met: met.map(|firing| Met {
            n: firing.n,
            since: firing.since,
            holder: firing.holder,
        }),
        stopped: why.map(|why| Stopped {
            why,
            judged: trigger.judged,
        }),
        words: trigger.terms.words,
        when: trigger.terms.when,
        wake: trigger.terms.wake,
    })
}

fn lines(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<Open<Line>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"listed"))?;
    let ids = STANDING.scan(ctx, backwards(STANDING.prefix_of(&()), &listing))?;
    let rows = ids.into_iter().map(|id| (STANDING.key(&id), id));
    let mut asked = Asked::of(ctx);
    let page = listing.reply_descending(rows);
    let lines = page.try_map(|id| line(ctx, &mut asked, id).map(Open::from))?;
    Ok(PageRows::from(lines))
}

fn judged(ctx: &QueryCtx, id: TriggerId) -> Result<(TriggerId, Option<u64>), Error> {
    let stands = TRIGGERS.get(ctx, &id)?.filter(|one| one.ended.is_none());
    Ok((id, stands.map(|one| one.judged)))
}

fn cards(
    ctx: &QueryCtx,
    among: &Set<TriggerId>,
    scope: &str,
    page: &PageRequest,
) -> Result<PageResponse<Open<Card>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&scope))?;
    let ids = among.scan(ctx, backwards(among.prefix_of(&()), &listing))?;
    let rows = ids.into_iter().map(|id| (among.key(&id), id));
    let page = listing.reply_descending(rows);
    let mut asked = Asked::of(ctx);
    page.try_map(|id| card(ctx, &mut asked, trigger(ctx, id)?).map(Open::from))
}

fn firings_of(
    ctx: &QueryCtx,
    trigger: TriggerId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Firing>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("firings", trigger)))?;
    let rows = FIRINGS.scan(ctx, backwards(FIRINGS.prefix_of(&trigger), &listing))?;
    let rows = rows.into_iter().map(|(at, one)| (FIRINGS.key(&at), one));
    Ok(listing.reply_descending(rows).map(Open::from))
}

fn firings(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Open<Firing>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"firings"))?;
    let began = BEGAN.scan(ctx, backwards(BEGAN.prefix_of(&()), &listing))?;
    let rows = began.into_iter().map(|at| (BEGAN.key(&at), at));
    let page = listing.reply_descending(rows);
    page.try_map(|(_, trigger, n)| firing(ctx, trigger, n).map(Open::from))
}

fn crossings(
    ctx: &QueryCtx,
    of: (TriggerId, u64),
    page: &PageRequest,
) -> Result<PageResponse<Open<Crossing>>, Error> {
    let crossed = CROSSED.range_of(ctx, &of, page)?;
    Ok(crossed.map(|(_, crossing)| Open::from(crossing)))
}

/// What the path of a link names.
enum Named {
    Trigger(Trigger),
    Firing(Trigger, Firing),
}

fn named(ctx: &QueryCtx, path: &[String]) -> Result<Option<Named>, Error> {
    let [step] = path else {
        return Ok(None);
    };
    if let Some(id) = ducklink::number(step) {
        return Ok(TRIGGERS.get(ctx, &id)?.map(Named::Trigger));
    }
    let Some((id, n)) = firing_named(step) else {
        return Ok(None);
    };
    let trigger = TRIGGERS.get(ctx, &id)?;
    let firing = FIRINGS.get(ctx, &(id, n))?;
    let both = trigger.zip(firing);
    Ok(both.map(|(trigger, firing)| Named::Firing(trigger, firing)))
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let named = named(ctx, path)?;
    Ok(named.map(|named| match named {
        Named::Trigger(trigger) | Named::Firing(trigger, _) => trigger.terms.words,
    }))
}

fn is(word: &str, tone: Tone) -> Stage {
    let word = word.to_owned();
    Stage::Over { word, tone }
}

fn standing(ctx: &QueryCtx, asked: &mut Asked, path: &[String]) -> Result<Option<Standing>, Error> {
    let (stage, since) = match named(ctx, path)? {
        None => return Ok(None),
        Some(Named::Trigger(trigger)) => stands(card(ctx, asked, trigger)?),
        Some(Named::Firing(_, firing)) => went(&firing),
    };
    Ok(Some(Standing { stage, since }))
}

fn stands(card: Card) -> (Stage, u64) {
    let Card {
        trigger,
        last,
        silent,
        question: _,
        filed: _,
    } = card;
    if let Some(ended) = trigger.ended {
        return (is("ended", Tone::Quiet), ended.at.time);
    }
    let met = last.filter(|firing| firing.over.is_none());
    if let Some(firing) = met {
        return (is("crossed", Tone::Danger), firing.since);
    }
    match silent {
        Some(_) => (is("stuck", Tone::Danger), trigger.judged),
        None => (is("watching", Tone::Good), trigger.set.time),
    }
}

fn went(firing: &Firing) -> (Stage, u64) {
    let (word, tone, time) = match firing.over {
        None => return (Stage::UnderWay, firing.since),
        Some(Over::Back { time }) => ("back", Tone::Good, time),
        Some(Over::Ended { time }) => ("ended", Tone::Quiet, time),
    };
    match firing.is_settled() {
        true => (is(word, tone), time),
        false => {
            let on = On::Account(firing.holder);
            (Stage::Waiting { on }, time)
        }
    }
}

fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let came = match named(ctx, path)? {
        None => return Ok(None),
        Some(Named::Trigger(trigger)) => trigger.ended.map(|_| "the trigger ended"),
        Some(Named::Firing(_, firing)) => firing.over.map(|over| match over {
            Over::Back { .. } => "it is back",
            Over::Ended { .. } => "the trigger ended",
        }),
    };
    Ok(Some(came.map_or(WaitEnd::Comes, |text| WaitEnd::Came {
        text: text.to_owned(),
    })))
}
