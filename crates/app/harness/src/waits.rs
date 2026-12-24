//! Waits: one event an agent names wakes the conversation that waits for it once, and the turn that
//! armed it ends. Each but a chat message's is a wake armed as the agent (`arm`), whose row alone
//! says how it ended, heard back through attribution (`woken`) under the wait's mark; a chat message's
//! is kept by its channel and ends from a post.
use ::program::{
    Ctx, Error, ExecCtx, QueryCtx, corrupt, invalid, not_found, unauthorized, unexpected_reply,
    wrong_state,
};
use identity_contract::AccountNumber;
use notifications_contract::Change;
use scheduler_contract::Schedule as _;
use store::{PageRequest, PageResponse};

use crate::agents::{LookedBack, thread};
use crate::conversations::current;
use crate::pictures::Picture;
use crate::state::{
    ARMED, MESSAGE_WAITS, MESSAGE_WAITS_AT, NOT_OVER, NOT_OVER_FILL_DONE, NOT_OVER_FILLED, THREADS,
    WAIT_COUNT, WAIT_WAKES, WAITING, WAITS, WAKE_WAITS, WATCHED,
};
use crate::turns::converse;
use crate::{
    Body, Ended, Envelope, HarnessNotice, HeardInput, Seen, ThreadRow, Until, Via, WaitFor,
    WaitRow, WaitsNotOver, listening,
};

const MARK: &str = "wait ";

pub(crate) fn what(event: &WaitFor) -> String {
    match event {
        WaitFor::Height { height } => format!("block {height}"),
        WaitFor::Pod { name } => format!("pod {name} to end"),
        WaitFor::Message {
            channel,
            from,
            mentions_me,
        } => {
            let who = from.map_or("anyone".to_owned(), |from| format!("account {from}"));
            let to_you = if *mentions_me {
                " addressed to you"
            } else {
                ""
            };
            format!("a message{to_you} from {who} in chat channel {channel}")
        }
        WaitFor::Change { repo, n } => {
            format!("change {n} in {repo} to move, be reviewed, close or merge")
        }
        WaitFor::Ref { repo, reference } => format!("{reference} in {repo} to move"),
        WaitFor::File { path } => format!("{path} to change in files"),
        WaitFor::Settled { repo, n, until } => {
            let how = match until {
                Until::Merged => "be merged",
                Until::Closed => "be closed",
                Until::Either => "be merged or closed",
            };
            format!("change {n} in {repo} to {how}")
        }
        WaitFor::Status {
            repo,
            commit,
            context,
        } => match context {
            Some(context) => format!("{context} on commit {commit} in {repo} to end"),
            None => format!("a check on commit {commit} in {repo} to end"),
        },
    }
}

fn kept(ctx: &QueryCtx, wait: u64) -> Result<WaitRow, Error> {
    WAITS
        .get(ctx, &wait)?
        .ok_or_else(|| not_found(format!("no wait {wait}")))
}

fn open(ctx: &QueryCtx, wait: u64) -> Result<Option<WaitRow>, Error> {
    let row = WAITS.get(ctx, &wait)?;
    Ok(row.filter(|row| ARMED.has(ctx, &(row.thread, row.id))))
}

fn with_its_end(ctx: &QueryCtx, mut row: WaitRow) -> Result<WaitRow, Error> {
    let still_open = ARMED.has(ctx, &(row.thread, row.id));
    if still_open || row.ended.is_some() {
        return Ok(row);
    }
    let Some(woke) = WAIT_WAKES.get(ctx, &row.id)? else {
        return Ok(row);
    };
    if let Woke::Ended(ended) = self::woke(ctx, woke)? {
        row.ended = Some(Ended {
            height: ended.height,
            text: ended.words(),
        });
    }
    Ok(row)
}

fn mark(wait: u64) -> Vec<u8> {
    format!("{MARK}{wait}").into_bytes()
}

fn backed_by(ctx: &QueryCtx, change: &Change, woke: u64) -> Result<Option<WaitRow>, Error> {
    let marked = marked(ctx, woke)?.and_then(|marked| marked.mark);
    let named = marked
        .and_then(|mark| String::from_utf8(mark).ok())
        .and_then(|mark| mark.strip_prefix(MARK)?.parse::<u64>().ok());
    let wait = match named {
        Some(wait) => Some(wait),
        None => WAKE_WAITS.get(ctx, &woke)?,
    };
    let Some(wait) = wait else {
        return Ok(None);
    };
    let row = open(ctx, wait)?;
    Ok(row.filter(|row| row.agent == change.recipient))
}

pub(crate) fn marked(ctx: &QueryCtx, woke: u64) -> Result<Option<wake_contract::Marked>, Error> {
    match ctx.query(
        wake_contract::PROGRAM,
        &wake_contract::Query::Marked { id: woke },
    )? {
        wake_contract::Reply::Marked(marked) => Ok(marked),
        other => Err(unexpected_reply(wake_contract::PROGRAM, "Marked", &other)),
    }
}

fn normalized(event: WaitFor) -> WaitFor {
    match event {
        WaitFor::Ref { repo, reference } if !reference.starts_with("refs/") => WaitFor::Ref {
            repo,
            reference: format!("refs/heads/{reference}"),
        },
        other => other,
    }
}

fn waking(event: &WaitFor) -> Option<wake_contract::WaitFor> {
    let until = |until: &Until| match until {
        Until::Merged => wake_contract::Until::Merged,
        Until::Closed => wake_contract::Until::Closed,
        Until::Either => wake_contract::Until::Either,
    };
    Some(match event {
        WaitFor::Height { height } => wake_contract::WaitFor::Height { height: *height },
        WaitFor::Pod { name } => wake_contract::WaitFor::Pod { name: name.clone() },
        WaitFor::Message { .. } => return None,
        WaitFor::Change { repo, n } => wake_contract::WaitFor::Change {
            repo: repo.clone(),
            n: *n,
        },
        WaitFor::Ref { repo, reference } => wake_contract::WaitFor::Ref {
            repo: repo.clone(),
            reference: reference.clone(),
        },
        WaitFor::File { path } => wake_contract::WaitFor::File { path: path.clone() },
        WaitFor::Settled {
            repo,
            n,
            until: how,
        } => wake_contract::WaitFor::Settled {
            repo: repo.clone(),
            n: *n,
            until: until(how),
        },
        WaitFor::Status {
            repo,
            commit,
            context,
        } => wake_contract::WaitFor::Status {
            repo: repo.clone(),
            commit: commit.clone(),
            context: context.clone(),
        },
    })
}

fn seen_by_wake(seen: Seen, event: &WaitFor) -> Result<wake_contract::Seen, Error> {
    Ok(match seen {
        Seen::Ref { commit } => wake_contract::Seen::Ref { commit },
        Seen::Change { source, review } => wake_contract::Seen::Change { source, review },
        Seen::File { snapshot } => wake_contract::Seen::File { snapshot },
        Seen::Message { .. } => {
            return Err(invalid(format!(
                "seen names a message's seq, which says nothing of {}: name what you last read of that",
                what(event)
            )));
        }
    })
}

async fn arm(
    ctx: &Ctx,
    row: &WaitRow,
    event: wake_contract::WaitFor,
    seen: Option<wake_contract::Seen>,
) -> Result<(), Error> {
    let on = wake_contract::Op::WakeMarked {
        listener: Some(row.thread),
        mark: Some(mark(row.id)),
        event,
        seen,
    };
    let armed = ctx
        .call_raw_as(row.agent, wake_contract::PROGRAM, abi::encode(&on))
        .await?;
    let woke = abi::decode::<u64>(&armed)
        .map_err(|fault| unexpected_reply(wake_contract::PROGRAM, "WakeMarked", &fault.sentence))?;
    WAIT_WAKES.put(ctx, &row.id, &woke);
    Ok(())
}

fn listen_for(ctx: &ExecCtx, row: &WaitRow) -> Result<(), Error> {
    let WaitFor::Message { channel, .. } = &row.event else {
        return Ok(());
    };
    if !listening::exists(ctx, channel)? {
        return Err(not_found(format!("chat holds no channel {channel}")));
    }
    MESSAGE_WAITS.insert(ctx, &(row.agent, (channel.clone(), row.id)));
    MESSAGE_WAITS_AT.insert(ctx, &(channel.clone(), row.agent, row.id));
    Ok(())
}

async fn said_already(ctx: &Ctx, row: &WaitRow, seen: Seen) -> Result<(), Error> {
    let Seen::Message { seq } = seen else {
        return Err(invalid(format!(
            "seen says nothing of {}: name the seq of the newest message you read there",
            what(&row.event)
        )));
    };
    look_back(ctx, row, seq).await
}

async fn look_back(ctx: &Ctx, row: &WaitRow, seen: u64) -> Result<(), Error> {
    match crate::agents::said_since(ctx, row, seen)? {
        LookedBack::Ended { woke: Some(thread) } => {
            converse(ctx, thread).await;
        }
        LookedBack::Ended { woke: None } | LookedBack::ReadAll => {}
        LookedBack::ReadUpTo(seen) => {
            let env = ctx.env();
            let further = crate::Op::LookBack { wait: row.id, seen };
            ctx.schedule(env.height + 1, &env.program, &further).await?;
        }
    }
    Ok(())
}

pub(crate) async fn look_further_back(ctx: &Ctx, wait: u64, seen: u64) -> Result<(), Error> {
    if !crate::calls::booked_by_harness(ctx) {
        return Err(unauthorized(
            "a wait looks back only as harness's own scheduled run",
        ));
    }
    match open(ctx, wait)? {
        Some(row) => look_back(ctx, &row, seen).await,
        None => Ok(()),
    }
}

pub(crate) async fn wait(
    ctx: &Ctx,
    thread_id: u64,
    event: WaitFor,
    seen: Option<Seen>,
) -> Result<(), Error> {
    let agent = ctx.sender_account()?;
    let row = thread(ctx, thread_id)?;
    if row.agent != agent {
        return Err(invalid(format!(
            "conversation {thread_id} is not account {agent}'s: choose a conversation owned by the acting account"
        )));
    }
    if row.closed {
        return Err(wrong_state(format!(
            "conversation {thread_id} is closed: open a new conversation before waiting"
        )));
    }
    let event = normalized(event);
    let id = WAIT_COUNT.get(ctx)?.unwrap_or(0) + 1;
    WAIT_COUNT.put(ctx, &id);
    let waiting = WaitRow {
        id,
        agent,
        thread: thread_id,
        made: ctx.env().height,
        event,
        ended: None,
    };
    WAITS.put(ctx, &id, &waiting);
    WAITING.insert(ctx, &(agent, id));
    ARMED.insert(ctx, &(thread_id, id));
    NOT_OVER.keep(ctx, &(agent, id), true)?;
    match (waking(&waiting.event), seen) {
        (Some(event), seen) => {
            let seen = seen
                .map(|seen| seen_by_wake(seen, &waiting.event))
                .transpose()?;
            arm(ctx, &waiting, event, seen).await?;
        }
        (None, None) => listen_for(ctx, &waiting)?,
        (None, Some(seen)) => {
            listen_for(ctx, &waiting)?;
            said_already(ctx, &waiting, seen).await?;
        }
    }
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

pub(crate) async fn unwait(ctx: &Ctx, wait: u64) -> Result<(), Error> {
    let row = kept(ctx, wait)?;
    let theirs = ctx.sender_account()? == row.agent;
    if !theirs {
        return Err(unauthorized(format!(
            "wait {wait} is account {}'s to cancel",
            row.agent
        )));
    }
    let over = !ARMED.has(ctx, &(row.thread, row.id));
    if let (true, Some(ended)) = (over, with_its_end(ctx, row.clone())?.ended) {
        return Err(wrong_state(format!(
            "wait {wait} ended at block {}: create a new wait instead of cancelling the ended one",
            ended.height
        )));
    }
    if let Some(woke) = WAIT_WAKES.get(ctx, &wait)? {
        match self::woke(ctx, woke)? {
            Woke::Open => {
                let cancel = wake_contract::Op::Cancel { id: woke };
                ctx.call_raw_as(row.agent, wake_contract::PROGRAM, abi::encode(&cancel))
                    .await?;
            }
            Woke::Ended(ended) => return fire(ctx, wait, ended.words()).await,
            Woke::Gone => {}
        }
    }
    gone(ctx, &row)
}

fn gone(ctx: &ExecCtx, row: &WaitRow) -> Result<(), Error> {
    disarm(ctx, row)?;
    WAITS.remove(ctx, &row.id);
    WAITING.remove(ctx, &(row.agent, row.id));
    WAIT_WAKES.remove(ctx, &row.id);
    Ok(())
}

pub(crate) enum Woke {
    Open,
    Ended(wake_contract::Ending),
    Gone,
}

pub(crate) fn woke(ctx: &QueryCtx, id: u64) -> Result<Woke, Error> {
    let alarm = match ctx.query(wake_contract::PROGRAM, &wake_contract::Query::Alarm { id })? {
        wake_contract::Reply::Alarm(alarm) => alarm,
        other => return Err(unexpected_reply(wake_contract::PROGRAM, "Alarm", &other)),
    };
    let Some(alarm) = alarm else {
        return Ok(Woke::Gone);
    };
    let unread = || {
        invalid(format!(
            "wake {id} is answered in a shape harness cannot read"
        ))
    };
    match alarm.read().ok_or_else(unread)?.ended {
        Some(ended) => Ok(Woke::Ended(ended.read().ok_or_else(unread)?)),
        None => Ok(Woke::Open),
    }
}

fn disarm(ctx: &ExecCtx, row: &WaitRow) -> Result<(), Error> {
    ARMED.remove(ctx, &(row.thread, row.id));
    NOT_OVER.keep(ctx, &(row.agent, row.id), false)?;
    if let Some(woke) = WAIT_WAKES.get(ctx, &row.id)? {
        WAKE_WAITS.remove(ctx, &woke);
    }
    let WaitFor::Message { channel, .. } = &row.event else {
        return Ok(());
    };
    MESSAGE_WAITS.remove(ctx, &(row.agent, (channel.clone(), row.id)));
    MESSAGE_WAITS_AT.remove(ctx, &(channel.clone(), row.agent, row.id));
    if !WATCHED.has(ctx, &row.id) {
        return Ok(());
    }
    WATCHED.remove(ctx, &row.id);
    unwatch(ctx, row.agent, channel)
}

pub(crate) fn end(ctx: &ExecCtx, wait: u64, what: String) -> Result<Option<u64>, Error> {
    let notice = HarnessNotice::WaitOver {
        wait,
        what: what.clone(),
    };
    ended(
        ctx,
        wait,
        what,
        Body::Harness { notice },
        Vec::new(),
        None,
        None,
    )
}

pub(crate) fn end_seen(
    ctx: &ExecCtx,
    wait: u64,
    envelope: Envelope,
    via: Via,
    pictures: Vec<Picture>,
    room: &str,
    activity: Option<String>,
) -> Result<Option<u64>, Error> {
    let body = Body::Heard {
        items: vec![HeardInput { envelope, via }],
    };
    ended(ctx, wait, body.text(), body, pictures, Some(room), activity)
}

fn ended(
    ctx: &ExecCtx,
    wait: u64,
    what: String,
    body: Body,
    pictures: Vec<Picture>,
    room: Option<&str>,
    activity: Option<String>,
) -> Result<Option<u64>, Error> {
    let Some(mut row) = open(ctx, wait)? else {
        return Ok(None);
    };
    if waking(&row.event).is_none() {
        row.ended = Some(Ended {
            height: ctx.env().height,
            text: what,
        });
        WAITS.put(ctx, &wait, &row);
    }
    disarm(ctx, &row)?;
    if let Some(mut closed) = THREADS.get(ctx, &row.thread)?.filter(|told| told.closed) {
        crate::bookings::undelivered(ctx, &mut closed, body.text())?;
        return Ok(None);
    }
    let Some(mut told) = told(ctx, &row)? else {
        return Ok(None);
    };
    if let Some(room) = room {
        crate::room_rules::tell(ctx, &mut told, room)?;
    }
    if room.is_some() {
        crate::turns::say_from_activity(ctx, &mut told, body, pictures, activity)?;
    } else {
        crate::turns::continue_turn(ctx, &mut told, body, pictures)?;
    }
    THREADS.put(ctx, &told.id, &told);
    Ok(Some(told.id))
}

pub(crate) enum Backed {
    Wait(Option<u64>),
    NoWait,
}

pub(crate) fn woken(ctx: &ExecCtx, woke: u64, change: &Change) -> Result<Backed, Error> {
    let Some(row) = backed_by(ctx, change, woke)? else {
        return Ok(Backed::NoWait);
    };
    let told = match self::woke(ctx, woke)? {
        Woke::Ended(ended) => end(ctx, row.id, ended.words())?,
        Woke::Open => None,
        Woke::Gone => {
            gone(ctx, &row)?;
            None
        }
    };
    Ok(Backed::Wait(told))
}

async fn fire(ctx: &Ctx, wait: u64, what: String) -> Result<(), Error> {
    if let Some(thread) = end(ctx, wait, what)? {
        converse(ctx, thread).await;
    }
    Ok(())
}

fn told(ctx: &QueryCtx, row: &WaitRow) -> Result<Option<ThreadRow>, Error> {
    match THREADS.get(ctx, &row.thread)?.filter(|told| !told.closed) {
        Some(told) => Ok(Some(told)),
        None => current(ctx, row.agent),
    }
}

pub(crate) fn message_waits(
    ctx: &QueryCtx,
    agent: AccountNumber,
) -> Result<Vec<(String, u64)>, Error> {
    let waits = MESSAGE_WAITS.scan(ctx, MESSAGE_WAITS.prefix_of(&agent))?;
    Ok(waits.into_iter().map(|(_, waited)| waited).collect())
}

fn unwatch(ctx: &ExecCtx, agent: AccountNumber, channel: &str) -> Result<(), Error> {
    for (waited, wait) in message_waits(ctx, agent)? {
        if waited == channel && WATCHED.has(ctx, &wait) {
            return Ok(());
        }
    }
    listening::watch(ctx, agent, channel, false)
}

pub(crate) fn waiting_in(
    ctx: &QueryCtx,
    channel: &str,
) -> Result<Vec<(AccountNumber, u64)>, Error> {
    let waits = MESSAGE_WAITS_AT.scan(ctx, MESSAGE_WAITS_AT.prefix_of(&channel.to_owned()))?;
    Ok(waits
        .into_iter()
        .map(|(_, agent, wait)| (agent, wait))
        .collect())
}

pub(crate) fn height_only(ctx: &QueryCtx, wait: u64) -> Result<bool, Error> {
    Ok(wait_row(ctx, wait)?.is_some_and(|row| matches!(row.event, WaitFor::Height { .. })))
}

pub(crate) fn on_a_file(ctx: &QueryCtx, wait: u64) -> Result<bool, Error> {
    Ok(wait_row(ctx, wait)?.is_some_and(|row| matches!(row.event, WaitFor::File { .. })))
}

pub(crate) fn waits_for_a_message(
    ctx: &QueryCtx,
    agent: AccountNumber,
    thread: u64,
) -> Result<bool, Error> {
    for (_, wait) in message_waits(ctx, agent)? {
        if wait_row(ctx, wait)?.is_some_and(|row| row.thread == thread) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn carried(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    for (_, id) in ARMED.scan(ctx, ARMED.prefix_of(&from))? {
        ARMED.remove(ctx, &(from, id));
        ARMED.insert(ctx, &(to, id));
        if let Some(mut row) = WAITS.get(ctx, &id)? {
            row.thread = to;
            WAITS.put(ctx, &id, &row);
        }
    }
    Ok(())
}

pub(crate) fn waits(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<WaitRow>, Error> {
    WAITING.range_of(ctx, &agent, page)?.try_map(|(_, id)| {
        wait_row(ctx, id)?
            .ok_or_else(|| corrupt("waiting", &id.to_be_bytes(), "names a wait that is gone"))
    })
}

pub(crate) fn armed(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageResponse<WaitRow>, Error> {
    ARMED.range_of(ctx, &thread, page)?.try_map(|(_, id)| {
        wait_row(ctx, id)?
            .ok_or_else(|| corrupt("armed", &id.to_be_bytes(), "names a wait that is gone"))
    })
}

pub(crate) fn not_over(ctx: &QueryCtx, agent: AccountNumber) -> Result<WaitsNotOver, Error> {
    let newest = match NOT_OVER.last(ctx, &agent)? {
        Some(id) => wait_row(ctx, id)?,
        None => None,
    };
    let count = NOT_OVER.count(ctx, &agent)?;
    Ok(WaitsNotOver { count, newest })
}

pub(crate) async fn fill_not_over(ctx: &Ctx, limit: u64) -> Result<(), Error> {
    if fill_not_over_page(ctx, limit)? {
        let env = ctx.env();
        let next = crate::Op::FillWaitsNotOver { limit };
        ctx.schedule(env.height + 1, &env.program, &next).await?;
    }
    Ok(())
}

pub(crate) fn fill_not_over_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid(
            "filling the waits not over needs a nonzero page limit",
        ));
    }
    if NOT_OVER_FILL_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let page = PageRequest {
        after: NOT_OVER_FILLED.get(ctx)?,
        limit: Some(limit),
    };
    let batch = WAITING.range(ctx, &page)?;
    for (agent, id) in batch.items {
        let Some(row) = ctx.get(WAITS.key(&id)) else {
            continue;
        };
        let armed = owners(&row).is_some_and(|(_, thread)| ARMED.has(ctx, &(thread, id)));
        if armed {
            NOT_OVER.keep(ctx, &(agent, id), true)?;
        }
    }
    match batch.next {
        Some(next) => {
            NOT_OVER_FILLED.put(ctx, &next);
            Ok(true)
        }
        None => {
            NOT_OVER_FILL_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}

pub(crate) fn wait_row(ctx: &QueryCtx, wait: u64) -> Result<Option<WaitRow>, Error> {
    let row = WAITS.get(ctx, &wait)?;
    row.map(|row| with_its_end(ctx, row)).transpose()
}

pub(crate) fn retire_unreadable(ctx: &ExecCtx, ids: Vec<u64>) -> Result<(), Error> {
    let mut retired = Vec::new();
    for id in ids {
        let Some(row) = ctx.get(WAITS.key(&id)) else {
            continue;
        };
        if retired_unreadable(ctx, id, &row)? {
            retired.push(id);
        }
    }
    ctx.set_return_data(abi::encode(&retired));
    Ok(())
}

pub(crate) fn retire_unreadable_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let mut range = ::program::Range::prefix(WAITS.prefix()).limit(limit);
    if let Some(after) = after {
        range = range.after(after);
    }
    let rows = ctx.scan(range);
    let last = rows.last().map(|entry| entry.key.clone());
    let left = rows.len() as u64 == limit;
    for entry in &rows {
        let mut id = &entry.key[WAITS.prefix().len()..];
        if let Some(id) = <u64 as store::KeyCodec>::decode_key(&mut id) {
            retired_unreadable(ctx, id, &entry.value)?;
        }
    }
    Ok(last.filter(|_| left))
}

fn retired_unreadable(ctx: &ExecCtx, id: u64, row: &[u8]) -> Result<bool, Error> {
    if abi::decode::<WaitRow>(row).is_ok() {
        return Ok(false);
    }
    WAITS.remove(ctx, &id);
    if let Some((agent, thread)) = owners(row) {
        WAITING.remove(ctx, &(agent, id));
        ARMED.remove(ctx, &(thread, id));
        NOT_OVER.keep(ctx, &(agent, id), false)?;
    }
    WAIT_WAKES.remove(ctx, &id);
    Ok(true)
}

fn owners(row: &[u8]) -> Option<(AccountNumber, u64)> {
    let word = |at: usize| row.get(at..at + 8)?.try_into().ok().map(u64::from_le_bytes);
    Some((word(8)?, word(16)?))
}
