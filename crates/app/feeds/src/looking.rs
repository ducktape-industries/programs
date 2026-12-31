//! A look at a feed, from its booking to its end. `Due` books the one after it and begins it, `Look`
//! asks egress for the page and waits as long as that takes, and whatever has come of the feed in the
//! meantime (another look, another address, nobody who follows it) leaves an answer that comes late with
//! nothing to do. A page that is handed in is read the same way, with nothing booked and nothing asked.
use ::program::within::filled_by;
use ::program::{
    Ctx, Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted, invalid, unauthorized,
};
use abi::kernel::awaits::cancelled;
use awaits_role::{Ending, Ends as _, WorkEnd};
use pending_trait::Delivery;
use scheduler_role::{Op as Scheduler, RunRefused, When};

use crate::fetching::{self, Came, Page};
use crate::outside::{kept::is_a_thing, looked};
use crate::state::{
    FEEDS, FOUND, FeedId, FeedRow, HANDED_IN, Look, SAMPLES, SENT, keep, keep_handed_in,
};
use crate::{
    Found, HandedIn, How, Op, PAGE_AT_MOST, Trouble, Why, landing, reading, services, telling,
};

/// The name egress keeps a look's request under, so that it can be taken back.
fn delivery(feed: FeedId, look: u64) -> Delivery {
    Delivery::Named {
        name: abi::encode(&(feed, look)),
    }
}

pub(crate) fn book(ctx: &ExecCtx, row: &mut FeedRow, at: u64) {
    row.booked += 1;
    row.next = Some(at);
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    let (feed, booked) = (row.id, row.booked);
    let due = Scheduler::Book {
        when: When::Time(at),
        target: env.program.clone(),
        payload: abi::encode(&Op::Due { feed, booked }),
        told: Some(RunRefused::told_as(|refused| Op::NotDue {
            feed,
            booked,
            refused,
        })),
    };
    ctx.emit(scheduler.clone(), &due, Wanted::Wanted);
}

fn book_next(ctx: &ExecCtx, row: &mut FeedRow) {
    let at = ctx.env().time.saturating_add(row.between());
    book(ctx, row, at);
}

fn begin(ctx: &ExecCtx, row: &mut FeedRow, asked: Option<u64>) {
    book_next(ctx, row);
    row.looks += 1;
    let look = row.looks;
    row.look = Some(Look { n: look, asked });
    let feed = row.id;
    let itself = ctx.env().program.clone();
    let sent = ctx.emit(itself, &Op::Look { feed, look }, Wanted::Wanted);
    SENT.put(ctx, &sent.seq, &(feed, look));
}

/// Begins a look whose end whoever sent this op hears. Where the page is handed in there is none to begin.
pub(crate) fn asked_for(ctx: &ExecCtx, row: &mut FeedRow) -> Result<(), Error> {
    if HANDED_IN.has(ctx, &row.id) {
        return ctx.ending(Ending::Now);
    }
    given_up(ctx, row, "it was changed again before it was read")?;
    let asked = row.looks + 1;
    ctx.ending(Ending::later(&(row.id, asked), telling::address(ctx, row)))?;
    begin(ctx, row, Some(asked));
    Ok(())
}

/// Lets a look go that has had no answer, and takes back what it asked of egress.
fn let_go(ctx: &ExecCtx, row: &mut FeedRow) -> Option<Look> {
    let look = row.look.take()?;
    if let Some(egress) = filled_by::<egress_trait::Op>(ctx) {
        let withdrawal = pending_trait::withdrawal(delivery(row.id, look.n));
        ctx.emit(egress, &withdrawal, Wanted::Wanted);
    }
    Some(look)
}

fn ended(ctx: &ExecCtx, row: &FeedRow, look: Look, how: WorkEnd) -> Result<(), Error> {
    match look.asked {
        Some(asked) => ctx.end(&(row.id, asked), how.at(telling::address(ctx, row))),
        None => Ok(()),
    }
}

pub(crate) fn given_up(ctx: &ExecCtx, row: &mut FeedRow, why: &str) -> Result<(), Error> {
    match let_go(ctx, row) {
        Some(look) => {
            let said = format!("{}: {why}", row.name);
            ended(ctx, row, look, WorkEnd::withdrawn(said))
        }
        None => Ok(()),
    }
}

fn troubled(ctx: &ExecCtx, row: &mut FeedRow, why: Why) {
    let since = row.trouble.as_ref().map(|trouble| trouble.since);
    row.trouble = Some(Trouble {
        since: since.unwrap_or(ctx.env().time),
        why,
    });
}

/// Notes that a look came to nothing. A feed that never was read is looked at no more, since most often
/// its address is wrong and whoever followed it hears so now; and so is one whose page is not to be read
/// a second time, since each such page costs every validator the whole of it. A thing outside has nobody
/// who hears of it now.
fn failed(ctx: &ExecCtx, row: &mut FeedRow, look: Look, why: Why) -> Result<(), Error> {
    row.look = None;
    let is_a_thing = is_a_thing(&row.name);
    let may_pass = !matches!(why, Why::TooLong | Why::BrokeOff { .. });
    match (is_a_thing || row.read.is_some() && may_pass, &why) {
        (false, _) => row.next = None,
        (true, Why::AskedToWait { until }) if row.next < Some(*until) => book(ctx, row, *until),
        (true, _) => {}
    }
    if is_a_thing {
        looked::not_read(ctx, row, &why)?;
    }
    let said = format!("{} can't be read: {why}", row.name);
    troubled(ctx, row, why);
    ended(ctx, row, look, WorkEnd::failed(said))
}

pub(crate) fn due(ctx: &ExecCtx, feed: FeedId, booked: u64) -> Result<(), Error> {
    let Some(mut row) = FEEDS.get(ctx, &feed)? else {
        return Ok(());
    };
    let is_due = row.next.is_some_and(|next| next <= ctx.env().time);
    if row.booked != booked || !is_due {
        return Ok(());
    }
    if let Some(look) = let_go(ctx, &mut row) {
        failed(ctx, &mut row, look, Why::Unanswered)?;
    }
    let is_a_thing = is_a_thing(&row.name);
    let is_its_turn = row.next.is_some() && (!is_a_thing || looked::may_begin(ctx, &mut row)?);
    if is_its_turn {
        begin(ctx, &mut row, None);
    }
    keep(ctx, &row)
}

pub(crate) fn not_due(
    ctx: &ExecCtx,
    feed: FeedId,
    booked: u64,
    refused: RunRefused,
) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    let row = FEEDS.get(ctx, &feed)?;
    let is_waited_for = |row: &FeedRow| row.booked == booked && row.next.is_some();
    let Some(mut row) = row.filter(is_waited_for) else {
        return Ok(());
    };
    let said = refused.refusal.sentence;
    troubled(ctx, &mut row, Why::BrokeOff { said });
    book_next(ctx, &mut row);
    keep(ctx, &row)
}

/// The feed a look is of, while it still waits for that very one.
fn waits(ctx: &QueryCtx, feed: FeedId, n: u64) -> Result<Option<(FeedRow, Look)>, Error> {
    let row = FEEDS.get(ctx, &feed)?;
    Ok(row.and_then(|row| {
        let look = row.look.filter(|look| look.n == n)?;
        Some((row, look))
    }))
}

/// What is read of a feed in place of its address: what was found before, or, as long as it was not read,
/// what is known of the service it is at. A thing outside is read by what is known now.
fn read_instead(ctx: &QueryCtx, row: &FeedRow) -> Result<Option<Found>, Error> {
    let found = FOUND.get(ctx, &row.id)?;
    let is_not_settled = row.read.is_none() || is_a_thing(&row.name);
    let may_be_known = is_not_settled && row.how == How::Standard;
    let known = || may_be_known.then(|| services::known(&row.url)).flatten();
    Ok(found.or_else(known))
}

/// The page to look at instead of the one that was asked for, while none was read yet: the feed a web page
/// names, a shorter page of the same service, or what a site has that lacks the page others have. Which
/// page stands for a feed is settled as it is first read: a web page that comes in its place after that,
/// as while a site is down, is no feed.
fn led_on(
    row: &FeedRow,
    found: Option<&Found>,
    at: &str,
    came: &Result<Came, Why>,
) -> Option<Found> {
    if row.read.is_some() {
        return None;
    }
    let how = found.map_or(&row.how, |found| &found.how);
    match came {
        Ok(Came::Here(Some(page))) if *how == How::Standard => {
            match reading::feed_named(&page.text) {
                Some(named) => {
                    let at = fetching::joined(at, &named);
                    let how = How::Standard;
                    Some(services::known(&at).unwrap_or(Found { at, how }))
                }
                None if page.is_cut => services::shorter(at),
                None => None,
            }
        }
        Ok(Came::Here(Some(page))) if !reading::is_a_web_page(&page.text) => None,
        Ok(Came::Here(Some(_))) | Err(Why::Status { status: 404 }) => {
            services::where_it_lacks(&found?.at)
        }
        _ => None,
    }
}

pub(crate) async fn look(ctx: &Ctx, feed: FeedId, n: u64) -> Result<(), Error> {
    let env = ctx.env();
    if env.sending_program()? != env.program {
        return Err(unauthorized("only feeds itself begins a look"));
    }
    let Some((row, _)) = waits(ctx, feed, n)? else {
        return Ok(());
    };
    let mut found = read_instead(ctx, &row)?;
    let first = found.as_ref().map(|found| found.at.clone());
    let mut at = first.unwrap_or_else(|| row.url.clone());
    let mut sent_on = 0;
    loop {
        let asked = fetching::request(&row, &at, delivery(feed, n));
        let answer = egress_trait::request(ctx, asked).await;
        let Some((row, look)) = waits(ctx, feed, n)? else {
            return Ok(());
        };
        let came = answer
            .map_err(|refused| refused.message)
            .map_err(|said| Why::Unfetched { said })
            .and_then(|answer| fetching::came(&row, answer, ctx.env().time));
        let leads_on = led_on(&row, found.as_ref(), &at, &came);
        let page = match came {
            _ if leads_on.is_some() && sent_on < fetching::SENT_ON_AT_MOST => {
                at = leads_on.as_ref().map_or(at, |found| found.at.clone());
                found = leads_on;
                sent_on += 1;
                continue;
            }
            Ok(Came::SentOn(to)) if sent_on < fetching::SENT_ON_AT_MOST => {
                at = fetching::joined(&at, &to);
                sent_on += 1;
                continue;
            }
            Ok(Came::SentOn(_)) => Err(Why::Unfetched {
                said: "it only ever sends on to another address".to_owned(),
            }),
            Ok(Came::Here(Some(page))) if page.is_cut => Err(Why::TooLong),
            Ok(Came::Here(page)) => Ok(page),
            Err(why) => Err(why),
        };
        return over(ctx, row, look, found, page);
    }
}

fn over(
    ctx: &ExecCtx,
    mut row: FeedRow,
    look: Look,
    found: Option<Found>,
    page: Result<Option<Page>, Why>,
) -> Result<(), Error> {
    let how = found.as_ref().map_or(&row.how, |found| &found.how).clone();
    let is_a_thing = is_a_thing(&row.name);
    let landed = match page {
        Ok(page) if is_a_thing => looked::landed(ctx, &mut row, &how, page)?,
        Ok(page) => landing::landed(ctx, &mut row, &how, page)?,
        Err(why) => Err(why),
    };
    match landed {
        Ok(said) => {
            was_read(ctx, &mut row);
            if let Some(found) = found.filter(|_| !is_a_thing) {
                FOUND.put(ctx, &row.id, &found);
            }
            ended(ctx, &row, look, WorkEnd::done(said))?;
        }
        Err(why) => failed(ctx, &mut row, look, why)?,
    }
    keep(ctx, &row)
}

fn was_read(ctx: &ExecCtx, row: &mut FeedRow) {
    row.look = None;
    row.trouble = None;
    match SAMPLES.has(ctx, &row.id) {
        true => (row.next, row.tag) = (None, None),
        false => row.read = Some(ctx.env().time),
    }
}

/// Reads a page that whoever follows the feed asked its server for. One that does not read is refused, so
/// they hear of it at once and nothing is in the way of the next.
pub(crate) fn handed_in(
    ctx: &ExecCtx,
    mut row: FeedRow,
    handed_in: HandedIn,
    text: String,
) -> Result<(), Error> {
    let found = FOUND.get(ctx, &row.id)?;
    let how = found.map_or_else(|| row.how.clone(), |found| found.how);
    let page = Page {
        is_cut: text.len() > PAGE_AT_MOST,
        text,
        tag: None,
    };
    let landed = match page.is_cut {
        true => Err(Why::TooLong),
        false => landing::landed(ctx, &mut row, &how, Some(page))?,
    };
    let said = landed
        .map_err(|why| invalid(format!("the page of `{}` can't be read: {why}", row.name)))?;
    was_read(ctx, &mut row);
    let last = Some(ctx.env().time);
    keep_handed_in(ctx, row.id, &HandedIn { last, ..handed_in })?;
    ctx.set_return_data(abi::encode(&said));
    keep(ctx, &row)
}

/// How a look this program sent itself went. New code of this program ends one that waits, and it is
/// begun again; any other refusal is a fault in reading what came.
pub(crate) fn replied(ctx: &ExecCtx, sent: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((feed, n)) = SENT.get(ctx, &sent.seq)? else {
        return Ok(());
    };
    SENT.remove(ctx, &sent.seq);
    let Outcome::Rejected(refused) = outcome else {
        return Ok(());
    };
    let Some((mut row, look)) = waits(ctx, feed, n)? else {
        return Ok(());
    };
    let new_code = ::program::kernel::error_from(cancelled(&ctx.env().program));
    if *refused == new_code {
        let_go(ctx, &mut row);
        begin(ctx, &mut row, look.asked);
    } else {
        let said = refused.message.clone();
        failed(ctx, &mut row, look, Why::BrokeOff { said })?;
    }
    keep(ctx, &row)
}
