//! What each op checks and writes: a wake armed by its account, heard from the scheduler, a pod's
//! stream, the subscriptions role or the programs role, ended once, and told to its account
//! through attribution as a `Result` on `wake/<id>`; an event ends its key's wakes one frame each.
use scheduler_contract::Schedule as _;
use std::collections::BTreeSet;

use ::program::{
    BlobId, Cause, Ctx, Error, ExecCtx, MessageId, Outcome, Principal, QueryCtx, Range,
    Reply as Wanted, code, corrupt, invalid, not_found, unauthorized, unexpected_reply,
    wrong_state,
};
use abi::open::Later;
use notifications_contract::{Actor, Noted, Object, Reason, Report, Strength};
use programs_contract::Entry;
use subscriptions_contract::Announcement;

use crate::state::{
    BY_ACCOUNT, BY_PROGRAM, CHANGE_WAKES, CLEAR_BY, CLEAR_COUNT, CLEAR_WAKES, DECIDED, ENTRIES,
    FANNING, FILE_COUNT, FILE_WAKES, FIRED, FORGE_COUNT, FileWatch, HEARD_PLACES, HEARD_PROGRAMS,
    HEARING, How, Kept, LAST, LEFT_TOLD, LISTENERS, LeftKey, LeftTold, MARKS, PATH_WAKES, PODS,
    PROGRAM_WAKES, PodWatch, REF_WAKES, SCHEDULED, STATUS_WAKES, SUBSCRIBING, TELLING, WAKE_REFS,
    WAKES,
};
use crate::{
    AccountNumber, Ended, Fired, Firing, KIND, Key, Marked, Op, Outcome as Got, PROGRAM,
    PageRequest, PageResponse, Seen, Until, WaitFor, WakeRow, announced_as,
};

type Place = (String, Option<u64>);

const INSTEAD: &str = "wait with the pods service's own wait stream, such as the pod_wait tool where a network offers one";

struct Over {
    what: String,
    got: Got,
}

impl Over {
    fn met(what: String) -> Self {
        Self {
            what,
            got: Got::Met,
        }
    }

    fn unmet(what: String) -> Self {
        Self {
            what,
            got: Got::Unmet,
        }
    }
}

pub(crate) fn what(event: &WaitFor) -> String {
    match event {
        WaitFor::Height { height } => format!("block {height}"),
        WaitFor::Pod { name } => format!("pod {name} to end"),
        WaitFor::Message { channel, .. } => format!("a message in chat channel {channel}"),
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
        WaitFor::Program { program } => format!("program {program}'s code to change"),
        WaitFor::Clear { channel_id, thread } => {
            format!("{} to clear", place_words(channel_id, *thread))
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

fn kept(ctx: &QueryCtx, id: u64) -> Result<Kept, Error> {
    WAKES
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no wake {id}")))
}

fn open(ctx: &QueryCtx, id: u64) -> Result<Option<Kept>, Error> {
    Ok(WAKES.get(ctx, &id)?.filter(|row| row.ended.is_none()))
}

fn by_itself(ctx: &QueryCtx) -> bool {
    ctx.env()
        .sending_program()
        .is_ok_and(|program| program == PROGRAM)
}

fn its_own_run(ctx: &QueryCtx) -> Option<u64> {
    match (ctx.env().cause.clone(), by_itself(ctx)) {
        (Cause::Scheduled { entry }, true) => Some(entry),
        _ => None,
    }
}

fn normalized(event: WaitFor) -> Result<WaitFor, Error> {
    Ok(match event {
        WaitFor::Ref { repo, reference } if !reference.starts_with("refs/") => WaitFor::Ref {
            repo,
            reference: format!("refs/heads/{reference}"),
        },
        WaitFor::File { path } => WaitFor::File {
            path: files_contract::paths::join(&files_contract::paths::segments(&path)?),
        },
        WaitFor::Status {
            repo,
            commit,
            context,
        } => WaitFor::Status {
            repo,
            commit: commit.to_ascii_lowercase(),
            context,
        },
        other => other,
    })
}

pub(crate) async fn wake_on(
    ctx: &Ctx,
    event: WaitFor,
    armed_for: Marked,
    seen: Option<Seen>,
) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    if let WaitFor::Message { channel, .. } = &event {
        return Err(invalid(format!(
            "{PROGRAM} hears no chat message: attribution already tells account {account} each message for it, in {channel} as anywhere, so read ChangesTo"
        )));
    }
    if let WaitFor::Pod { name } = &event {
        return Err(Error::new(
            code::UNSUPPORTED,
            format!("{PROGRAM} no longer follows pods, so it waits on no pod {name}: {INSTEAD}"),
        ));
    }
    let event = normalized(event)?;
    pods_left(ctx)?;
    let id = LAST
        .get(ctx)?
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "wake ids are exhausted"))?;
    LAST.put(ctx, &id);
    match &event {
        WaitFor::Height { height } => book(ctx, id, *height).await?,
        WaitFor::Pod { .. } | WaitFor::Message { .. } => {}
        WaitFor::Change { repo, n } => {
            if let Some(source) = open_change(ctx, repo, *n)? {
                watch_ref(ctx, id, repo, source);
            }
            CHANGE_WAKES.insert(ctx, &((repo.clone(), *n), id));
            forge_wakes(ctx, true)?;
        }
        WaitFor::Settled { repo, n, .. } => {
            open_change(ctx, repo, *n)?;
            CHANGE_WAKES.insert(ctx, &((repo.clone(), *n), id));
            forge_wakes(ctx, true)?;
        }
        WaitFor::Ref { repo, reference } => {
            known_repo(ctx, repo)?;
            watch_ref(ctx, id, repo, reference.clone());
            forge_wakes(ctx, true)?;
        }
        WaitFor::File { path } => {
            let node = node_at(ctx, path, None)?;
            let watch = FileWatch {
                path: path.clone(),
                node,
            };
            FILE_WAKES.put(ctx, &id, &watch);
            PATH_WAKES.insert(ctx, &(path.clone(), id));
            files_wakes(ctx, true)?;
        }
        WaitFor::Program { program } => {
            let Some(at) = next_change(ctx, program)? else {
                return Err(wrong_state(format!(
                    "nothing is scheduled to change program {program}: wake on its change once one is scheduled, or on a height"
                )));
            };
            PROGRAM_WAKES.put(ctx, &id, &running(ctx, program)?);
            follow(ctx, id, program, at).await?;
        }
        WaitFor::Clear { channel_id, thread } => {
            let place = (channel_id.clone(), *thread);
            hear_place(ctx, &place)?;
            CLEAR_WAKES.insert(ctx, &(place.clone(), id));
            CLEAR_BY.insert(ctx, &(place, account, id));
        }
        WaitFor::Status {
            repo,
            commit,
            context,
        } => {
            known_repo(ctx, repo)?;
            still_to_end(ctx, repo, commit, context.as_deref())?;
            let key = (repo.clone(), commit.clone(), context.clone());
            STATUS_WAKES.insert(ctx, &(key, id));
            forge_wakes(ctx, true)?;
        }
    }
    let row = Kept {
        id,
        account,
        made: ctx.env().height,
        event,
        ended: None,
        how: Later(None),
    };
    WAKES.put(ctx, &id, &row);
    BY_ACCOUNT.insert(ctx, &(account, id));
    if let Some(listener) = armed_for.listener {
        LISTENERS.put(ctx, &id, &listener);
    }
    if let Some(mark) = armed_for.mark {
        MARKS.put(ctx, &id, &mark);
    }
    ctx.set_return_data(abi::encode(&id));
    match &row.event {
        WaitFor::Clear { channel_id, thread } => settle_place(ctx, channel_id.clone(), *thread),
        WaitFor::Program { program } => settle_program(ctx, program),
        WaitFor::Change { repo, n } | WaitFor::Settled { repo, n, .. } => {
            left_already(ctx, &row, repo, *n)
        }
        _ => Ok(()),
    }?;
    match seen {
        Some(seen) => moved_already(ctx, &row, seen),
        None => Ok(()),
    }
}

fn moved_already(ctx: &ExecCtx, row: &Kept, seen: Seen) -> Result<(), Error> {
    let moved = match (&row.event, seen) {
        (WaitFor::Ref { repo, reference }, Seen::Ref { commit }) => {
            ref_since(ctx, repo, reference, commit)?
        }
        (WaitFor::Change { repo, n }, Seen::Change { source, review }) => {
            change_since(ctx, row.account, (repo, *n), (source, review))?
        }
        (WaitFor::File { path }, Seen::File { snapshot }) => file_since(ctx, path, snapshot)?,
        (event, seen) => {
            let read = match seen {
                Seen::Ref { .. } => "a ref's commit",
                Seen::Change { .. } => "a change's source and newest review",
                Seen::File { .. } => "a files snapshot",
            };
            return Err(invalid(format!(
                "seen names {read}, which says nothing of {}: name what you last read of that, or arm it with WakeOn where it has nothing to compare",
                what(event)
            )));
        }
    };
    match moved {
        Some(moved) => end(
            ctx,
            row.id,
            Over::met(format!("{moved} before it was armed")),
        ),
        None => Ok(()),
    }
}

fn ref_since(
    ctx: &QueryCtx,
    repo: &str,
    reference: &str,
    seen: Option<String>,
) -> Result<Option<String>, Error> {
    let asked = forge_contract::Query::RefNames {
        repo: repo.to_owned(),
        prefix: reference.to_owned(),
        page: PageRequest::first(1),
    };
    let found = match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::RefNames { page, .. } => page.items,
        other => {
            return Err(unexpected_reply(
                forge_contract::PROGRAM,
                "RefNames",
                &other,
            ));
        }
    };
    let now = found
        .into_iter()
        .find(|found| found.name == reference)
        .map(|found| found.target);
    let how = commit_since(seen, now)?;
    Ok(how.map(|how| format!("{reference} in {repo} {how}")))
}

fn change_since(
    ctx: &QueryCtx,
    account: AccountNumber,
    (repo, n): (&str, u64),
    (source, read): (Option<String>, u64),
) -> Result<Option<String>, Error> {
    let asked = forge_contract::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::first(1),
    };
    let (newest, head) = match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::Change {
            change,
            source_head,
            ..
        } => (change.review_count, source_head),
        other => return Err(unexpected_reply(forge_contract::PROGRAM, "Change", &other)),
    };
    if read > newest {
        return Err(invalid(format!(
            "change {n} in {repo} has no review {read}, its newest is {newest}: name the number of the newest review you read, or 0 for none"
        )));
    }
    if let Some(how) = commit_since(source, head)? {
        return Ok(Some(format!("change {n} in {repo}: its source {how}")));
    }
    for id in (read + 1..=newest).rev() {
        let review = review_of(ctx, repo, n, id)?;
        if review.author != Principal::Account(account) {
            let how = reviewed_words(&review.author, id, &review.draft.verdict);
            return Ok(Some(format!("change {n} in {repo} {how}")));
        }
    }
    Ok(None)
}

fn review_of(ctx: &QueryCtx, repo: &str, n: u64, id: u64) -> Result<forge_contract::Review, Error> {
    let asked = forge_contract::Query::Review {
        repo: repo.to_owned(),
        n,
        id,
    };
    match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::Review { review, .. } => Ok(review),
        other => Err(unexpected_reply(forge_contract::PROGRAM, "Review", &other)),
    }
}

fn file_since(ctx: &QueryCtx, path: &str, snapshot: BlobId) -> Result<Option<String>, Error> {
    let asked = files_contract::Query::ChangedSince {
        path: path.to_owned(),
        snapshot,
    };
    let changed = match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::ChangedSince(changed) => changed,
        other => {
            return Err(unexpected_reply(
                files_contract::PROGRAM,
                "ChangedSince",
                &other,
            ));
        }
    };
    let Some(commit) = changed else {
        return Ok(None);
    };
    let how = match node_at(ctx, path, None)? {
        Some(_) => "changed",
        None => "was removed",
    };
    Ok(Some(filed_words(path, how, &commit)))
}

fn commit_since(seen: Option<String>, now: Option<String>) -> Result<Option<String>, Error> {
    let seen = seen.map(|seen| seen.to_ascii_lowercase());
    if let (Some(seen), Some(now)) = (&seen, &now)
        && seen.len() != now.len()
    {
        return Err(invalid(format!(
            "{seen} is no full commit id: name the whole {} hex digits of the commit you last read",
            now.len()
        )));
    }
    match seen == now {
        true => Ok(None),
        false => Ok(Some(how_moved(&seen, &now))),
    }
}

fn left_already(ctx: &ExecCtx, row: &Kept, repo: &str, n: u64) -> Result<(), Error> {
    let asked = forge_contract::Query::MergeLeft {
        repo: repo.to_owned(),
        n,
    };
    let leaving = match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::MergeLeft { left, .. } => left,
        other => {
            return Err(unexpected_reply(
                forge_contract::PROGRAM,
                "MergeLeft",
                &other,
            ));
        }
    };
    let Some(leaving) = leaving else {
        return Ok(());
    };
    let how = left_words(&leaving.into, &leaving.reason);
    let told = LEFT_TOLD.get(ctx, &left_key(ctx, row, repo, n)?)?;
    let told_already = told.is_some_and(|told| told.height >= leaving.height && told.how == how);
    if told_already {
        return Ok(());
    }
    let what = format!("change {n} in {repo} {how}");
    left_told(ctx, row, repo, n, how)?;
    end(ctx, row.id, left(&row.event, what))
}

fn left(event: &WaitFor, what: String) -> Over {
    match event {
        WaitFor::Settled { .. } => Over::unmet(what),
        _ => Over::met(what),
    }
}

fn left_key(ctx: &QueryCtx, row: &Kept, repo: &str, n: u64) -> Result<LeftKey, Error> {
    let listener = LISTENERS.get(ctx, &row.id)?;
    Ok((row.account, listener, repo.to_owned(), n))
}

fn left_told(ctx: &ExecCtx, row: &Kept, repo: &str, n: u64, how: String) -> Result<(), Error> {
    let told = LeftTold {
        height: ctx.env().height,
        how,
    };
    LEFT_TOLD.put(ctx, &left_key(ctx, row, repo, n)?, &told);
    Ok(())
}

fn left_words(into: &[u8], reason: &str) -> String {
    let into = String::from_utf8_lossy(into);
    let branch = into.strip_prefix("refs/heads/").unwrap_or(&into);
    format!("left its merge line into {branch} without landing: {reason}")
}

async fn book(ctx: &Ctx, id: u64, height: u64) -> Result<(), Error> {
    let entry = ctx.schedule(height, PROGRAM, &Op::Due).await?;
    ENTRIES.put(ctx, &entry, &id);
    SCHEDULED.put(ctx, &id, &entry);
    Ok(())
}

pub(crate) async fn cancel(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let row = kept(ctx, id)?;
    if ctx.sender_account()? != row.account {
        return Err(unauthorized(format!(
            "wake {id} is account {}'s to cancel",
            row.account
        )));
    }
    if row.ended.is_some() {
        dropped(ctx, &row);
        unmark(ctx, id);
        return Ok(());
    }
    if let Some(entry) = SCHEDULED.get(ctx, &id)?
        && pending(ctx, entry)?
    {
        ctx.cancel(entry).await?;
    }
    if let Some(PodWatch {
        entry: Some(entry), ..
    }) = PODS.get(ctx, &id)?
        && pending(ctx, entry)?
    {
        ctx.cancel(entry).await?;
    }
    disarm(ctx, &row)?;
    dropped(ctx, &row);
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        unmark(ctx, id);
        return Ok(());
    };
    let told = told(&row, format!("Wake {id} was cancelled."), None)?;
    let sent = ctx.emit(&seat, &told, Wanted::Wanted);
    TELLING.put(ctx, &sent.seq, &id);
    Ok(())
}

fn dropped(ctx: &ExecCtx, row: &Kept) {
    WAKES.remove(ctx, &row.id);
    BY_ACCOUNT.remove(ctx, &(row.account, row.id));
}

fn unmark(ctx: &ExecCtx, id: u64) {
    LISTENERS.remove(ctx, &id);
    MARKS.remove(ctx, &id);
}

fn pending(ctx: &QueryCtx, entry: u64) -> Result<bool, Error> {
    let role = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let asked = scheduler_contract::Query::Entry { id: entry };
    match ctx.query(role.clone(), &asked)? {
        scheduler_contract::Reply::Entry(found) => {
            Ok(found.is_some_and(|found| found.receipt.is_none()))
        }
        other => Err(unexpected_reply(&role, "Entry", &other)),
    }
}

fn disarm(ctx: &ExecCtx, row: &Kept) -> Result<(), Error> {
    if let Some(entry) = SCHEDULED.get(ctx, &row.id)? {
        ENTRIES.remove(ctx, &entry);
        SCHEDULED.remove(ctx, &row.id);
    }
    PODS.remove(ctx, &row.id);
    PROGRAM_WAKES.remove(ctx, &row.id);
    if let Some(key) = WAKE_REFS.get(ctx, &row.id)? {
        REF_WAKES.remove(ctx, &(key, row.id));
        WAKE_REFS.remove(ctx, &row.id);
    }
    match &row.event {
        WaitFor::Change { repo, n } | WaitFor::Settled { repo, n, .. } => {
            CHANGE_WAKES.remove(ctx, &((repo.clone(), *n), row.id));
            forge_wakes(ctx, false)
        }
        WaitFor::Ref { .. } => forge_wakes(ctx, false),
        WaitFor::File { path } => {
            FILE_WAKES.remove(ctx, &row.id);
            PATH_WAKES.remove(ctx, &(path.clone(), row.id));
            files_wakes(ctx, false)
        }
        WaitFor::Clear { channel_id, thread } => {
            let place = (channel_id.clone(), *thread);
            CLEAR_WAKES.remove(ctx, &(place.clone(), row.id));
            CLEAR_BY.remove(ctx, &(place.clone(), row.account, row.id));
            leave_place(ctx, &place)
        }
        WaitFor::Status {
            repo,
            commit,
            context,
        } => {
            let key = (repo.clone(), commit.clone(), context.clone());
            STATUS_WAKES.remove(ctx, &(key, row.id));
            forge_wakes(ctx, false)
        }
        WaitFor::Program { program } => {
            BY_PROGRAM.remove(ctx, &(program.clone(), row.id));
            leave_program(ctx, program)
        }
        WaitFor::Height { .. } | WaitFor::Pod { .. } | WaitFor::Message { .. } => Ok(()),
    }
}

fn end(ctx: &ExecCtx, id: u64, Over { what, got }: Over) -> Result<(), Error> {
    let Some(mut row) = open(ctx, id)? else {
        return Ok(());
    };
    let stop = if what.contains('\n') { "" } else { "." };
    let detail = format!("Wake {id} is over: {what}{stop}");
    let seat = notifications_contract::seated(ctx.env());
    let untold = match &seat {
        Some(_) => None,
        None => Some("no program fills the notifications role".to_owned()),
    };
    row.ended = Some(Ended {
        height: ctx.env().height,
        text: what,
    });
    row.how = Later(Some(How {
        outcome: got,
        untold,
    }));
    WAKES.put(ctx, &id, &row);
    disarm(ctx, &row)?;
    let Some(seat) = seat else {
        return Ok(());
    };
    let told = told(&row, detail, Some(Strength::of_act_by(&itself(), true)))?;
    let sent = ctx.emit(&seat, &told, Wanted::Wanted);
    TELLING.put(ctx, &sent.seq, &id);
    Ok(())
}

fn itself() -> Actor {
    Actor::Program(PROGRAM.into())
}

fn told(
    row: &Kept,
    detail: String,
    strength: Option<Strength>,
) -> Result<notifications_contract::Op, Error> {
    Ok(notifications_contract::Op::Report(Report {
        object: Object::new(KIND, row.id.to_string())?,
        revision: 1,
        actor: itself(),
        relations: vec![Noted {
            recipient: row.account,
            reason: Reason::Result,
            detail: detail.into_bytes(),
            strength,
        }],
        transfers: Vec::new(),
    }))
}

pub(crate) fn replied(ctx: &ExecCtx, message: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    if let Some(program) = HEARING.get(ctx, &message.seq)? {
        HEARING.remove(ctx, &message.seq);
        return hearing(ctx, program, outcome);
    }
    let Some(id) = TELLING.get(ctx, &message.seq)? else {
        return Ok(());
    };
    TELLING.remove(ctx, &message.seq);
    let Some(mut row) = WAKES.get(ctx, &id)? else {
        unmark(ctx, id);
        return Ok(());
    };
    let Outcome::Rejected(refused) = outcome else {
        BY_ACCOUNT.remove(ctx, &(row.account, id));
        if !named(ctx, id) {
            WAKES.remove(ctx, &id);
        }
        return Ok(());
    };
    if let Some(how) = &mut row.how.0 {
        how.untold = Some(refused.message.clone());
    }
    WAKES.put(ctx, &id, &row);
    Ok(())
}

pub(crate) async fn due(ctx: &Ctx) -> Result<(), Error> {
    let Some(entry) = its_own_run(ctx) else {
        return Err(unauthorized(format!(
            "a wake's block is due only as {PROGRAM}'s own scheduled entry, at that block"
        )));
    };
    pods_left(ctx)?;
    let Some(id) = ENTRIES.get(ctx, &entry)? else {
        return Ok(());
    };
    let Some(row) = open(ctx, id)? else {
        return Ok(());
    };
    let height = ctx.env().height;
    match &row.event {
        WaitFor::Program { program } => program_due(ctx, id, program).await,
        _ => end(ctx, id, Over::met(format!("block {height} has come"))),
    }
}

enum Next {
    Over(Over),
    At(u64),
}

// What a program wake comes to once the change due at `due` was decided at `height`.
fn program_next(
    ctx: &QueryCtx,
    id: u64,
    program: &str,
    due: u64,
    height: u64,
) -> Result<Next, Error> {
    let Some(before) = PROGRAM_WAKES.get(ctx, &id)? else {
        let key = PROGRAM_WAKES.key(&id);
        return Err(corrupt(
            "program wake",
            &key,
            "an open program wake keeps no code",
        ));
    };
    let now = running(ctx, program)?;
    if let Some(words) = changed(program, before.as_ref(), now.as_ref(), height) {
        return Ok(Next::Over(Over::met(words)));
    }
    let left = || {
        Over::unmet(format!(
            "program {program}'s change for block {due} did not land, and none is scheduled now"
        ))
    };
    let next = next_change(ctx, program)?;
    Ok(next.map_or_else(|| Next::Over(left()), Next::At))
}

async fn program_due(ctx: &Ctx, id: u64, program: &str) -> Result<(), Error> {
    let height = ctx.env().height;
    if let Some(entry) = SCHEDULED.get(ctx, &id)? {
        ENTRIES.remove(ctx, &entry);
        SCHEDULED.remove(ctx, &id);
    }
    match program_next(ctx, id, program, height, height)? {
        Next::Over(over) => end(ctx, id, over),
        Next::At(at) => {
            follow(ctx, id, program, at).await?;
            settle_program(ctx, program)
        }
    }
}

// Nothing lands a change before its height, and one that is due can wait: from there on programs
// alone knows when it ends.
async fn follow(ctx: &Ctx, id: u64, program: &str, at: u64) -> Result<(), Error> {
    match at > ctx.env().height {
        true => book(ctx, id, at).await,
        false => hear_program(ctx, id, program, at),
    }
}

fn hear_program(ctx: &ExecCtx, id: u64, program: &str, due: u64) -> Result<(), Error> {
    let program = program.to_owned();
    BY_PROGRAM.put(ctx, &(program.clone(), id), &due);
    if HEARD_PROGRAMS.has(ctx, &program) {
        return Ok(());
    }
    let Some(seat) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let address = programs_contract::address_of(&programs_role(ctx)?, &program)
        .ok_or_else(|| invalid(format!("`{program}` names no program")))?;
    HEARD_PROGRAMS.put(ctx, &program, &address);
    let subscribe = subscriptions_contract::Op::Subscribe {
        address,
        deliver: announced_as(),
    };
    let sent = ctx.emit(seat, &subscribe, Wanted::Wanted);
    HEARING.put(ctx, &sent.seq, &program);
    Ok(())
}

fn waits_on(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let first = BY_PROGRAM.prefix_of(&program.to_owned()).limit(1);
    Ok(!BY_PROGRAM.scan(ctx, first)?.is_empty())
}

fn settle_program(ctx: &ExecCtx, program: &str) -> Result<(), Error> {
    let program = program.to_owned();
    if HEARD_PROGRAMS.has(ctx, &program) || !waits_on(ctx, &program)? {
        return Ok(());
    }
    let unheard = "no program fills the subscriptions role".to_owned();
    fire_program(ctx, program, Some(unheard))
}

// A change can end before wake is subscribed, so once it is, every wake there reads programs again.
fn hearing(ctx: &ExecCtx, program: String, outcome: &Outcome) -> Result<(), Error> {
    let Outcome::Rejected(refused) = outcome else {
        return fire_program(ctx, program, None);
    };
    HEARD_PROGRAMS.remove(ctx, &program);
    fire_program(ctx, program, Some(refused.message.clone()))
}

fn leave_program(ctx: &ExecCtx, program: &str) -> Result<(), Error> {
    let program = program.to_owned();
    if waits_on(ctx, &program)? {
        return Ok(());
    }
    if let Some(address) = HEARD_PROGRAMS.get(ctx, &program)? {
        HEARD_PROGRAMS.remove(ctx, &program);
        subscription(ctx, Some(address), false);
    }
    Ok(())
}

// A wake can outlive the end of a change, so each end reaches every wake there under a key of its own.
fn fire_program(ctx: &ExecCtx, program: String, unheard: Option<String>) -> Result<(), Error> {
    let nth = DECIDED.get(ctx)?.unwrap_or(0) + 1;
    DECIDED.put(ctx, &nth);
    let key = Key::Program {
        program: program.clone(),
        nth,
    };
    let fired = Fired::Program {
        program,
        height: ctx.env().height,
        unheard,
    };
    fire(ctx, key, fired)
}

fn change_ended(ctx: &ExecCtx, addresses: &[String]) -> Result<(), Error> {
    addresses
        .iter()
        .filter_map(|address| programs_contract::name_at(address))
        .try_for_each(|program| fire_program(ctx, program, None))
}

fn changed(
    program: &str,
    before: Option<&Entry>,
    now: Option<&Entry>,
    height: u64,
) -> Option<String> {
    let code = |entry: &Entry| abi::hex(entry.code.digest());
    match (before, now) {
        (None, None) => None,
        (Some(before), Some(now)) if before == now => None,
        (None, Some(now)) => Some(format!(
            "program {program} was set at block {height}, code {}",
            code(now)
        )),
        (Some(_), None) => Some(format!("program {program} was removed at block {height}")),
        (Some(before), Some(now)) if before.program != now.program => Some(format!(
            "program {program} was renamed to {} at block {height}, code {}",
            now.program,
            code(now)
        )),
        (Some(before), Some(now)) if before.code == now.code => Some(format!(
            "program {program} was set again at block {height} with new params, code {}",
            code(now)
        )),
        (Some(before), Some(now)) => Some(format!(
            "program {program}'s code changed at block {height} from {} to {}",
            code(before),
            code(now)
        )),
    }
}

fn programs_role(ctx: &QueryCtx) -> Result<String, Error> {
    Ok(ctx.env().role(abi::role::PROGRAMS)?.clone())
}

fn running(ctx: &QueryCtx, program: &str) -> Result<Option<Entry>, Error> {
    let role = programs_role(ctx)?;
    let asked = programs_contract::Query::Program(program.to_owned());
    match ctx.query(role.clone(), &asked)? {
        programs_contract::Reply::Program { entry, .. } => Ok(entry),
        other => Err(unexpected_reply(&role, "Program", &other)),
    }
}

fn changes_code(change: &programs_contract::Change, program: &str) -> bool {
    match change {
        programs_contract::Change::Set(entry)
        | programs_contract::Change::Publish { entry, .. } => entry.program == program,
        programs_contract::Change::Remove(removed) => removed == program,
        programs_contract::Change::Rename { from, to } => from == program || to == program,
        programs_contract::Change::SetView(_)
        | programs_contract::Change::RemoveView(_)
        | programs_contract::Change::SetHook(_)
        | programs_contract::Change::RemoveHook(_) => false,
    }
}

fn next_change(ctx: &QueryCtx, program: &str) -> Result<Option<u64>, Error> {
    let role = programs_role(ctx)?;
    let mut page = PageRequest::every();
    loop {
        let asked = programs_contract::Query::Scheduled { page };
        let pending = match ctx.query(role.clone(), &asked)? {
            programs_contract::Reply::Scheduled(pending) => pending,
            other => return Err(unexpected_reply(&role, "Scheduled", &other)),
        };
        let found = pending
            .items
            .iter()
            .find(|pending| changes_code(&pending.change, program));
        if let Some(found) = found {
            return Ok(Some(found.height));
        }
        let Some(next) = pending.next else {
            return Ok(None);
        };
        page = PageRequest {
            after: Some(next),
            ..PageRequest::every()
        };
    }
}

fn open_change(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<String>, Error> {
    let asked = forge_contract::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::first(1),
    };
    let change = match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::Change { change, .. } => change,
        other => return Err(unexpected_reply(forge_contract::PROGRAM, "Change", &other)),
    };
    let ended = match change.state {
        forge_contract::ChangeState::Open => {
            return Ok(match change.from {
                forge_contract::Revision::Ref(name) => {
                    Some(String::from_utf8_lossy(&name).into_owned())
                }
                forge_contract::Revision::Oid(_) => None,
            });
        }
        forge_contract::ChangeState::Closed => "closed",
        forge_contract::ChangeState::Merged => "merged",
    };
    Err(wrong_state(format!(
        "change {n} in {repo} is already {ended}: read the change's final state or wake on an open change"
    )))
}

fn known_repo(ctx: &QueryCtx, repo: &str) -> Result<(), Error> {
    let asked = forge_contract::Query::Repo {
        repo: repo.to_owned(),
    };
    match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::Repo { .. } => Ok(()),
        other => Err(unexpected_reply(forge_contract::PROGRAM, "Repo", &other)),
    }
}

fn watch_ref(ctx: &ExecCtx, id: u64, repo: &str, reference: String) {
    let key = (repo.to_owned(), reference);
    REF_WAKES.insert(ctx, &(key.clone(), id));
    WAKE_REFS.put(ctx, &id, &key);
}

fn forge_wakes(ctx: &ExecCtx, opened: bool) -> Result<(), Error> {
    let before = FORGE_COUNT.get(ctx)?.unwrap_or(0);
    let after = match opened {
        true => before + 1,
        false => before.saturating_sub(1),
    };
    FORGE_COUNT.put(ctx, &after);
    match (before, after) {
        (0, 1) => subscription(ctx, root(forge_contract::PROGRAM), true),
        (1, 0) => subscription(ctx, root(forge_contract::PROGRAM), false),
        _ => {}
    }
    Ok(())
}

fn who(by: Option<&Principal>) -> String {
    match by {
        Some(Principal::Account(number)) => format!("account {number}"),
        Some(Principal::Root) => "the network".to_owned(),
        None => "someone".to_owned(),
    }
}

fn how_moved(old: &Option<String>, new: &Option<String>) -> String {
    match (old, new) {
        (Some(old), Some(new)) => format!("moved from {old} to {new}"),
        (None, Some(new)) => format!("was made at {new}"),
        (_, None) => "was deleted".to_owned(),
    }
}

fn reviewed_words(by: &Principal, id: u64, verdict: &forge_contract::Verdict) -> String {
    let said = match verdict {
        forge_contract::Verdict::Approve => "approved",
        forge_contract::Verdict::RequestChanges => "requested changes",
        forge_contract::Verdict::Comment => "commented",
    };
    format!("was reviewed by {} (review {id}: {said})", who(Some(by)))
}

fn settled(until: Until, ending: Until, words: String) -> Over {
    match (until, ending) {
        (Until::Merged, Until::Closed) => Over::unmet(format!("{words}, so it will not be merged")),
        (Until::Closed, Until::Merged) => Over::unmet(format!("{words}, so it will not be closed")),
        _ => Over::met(words),
    }
}

fn forged(ctx: &ExecCtx, event: forge_contract::Watched) -> Result<(), Error> {
    match event {
        forge_contract::Watched::Moved {
            repo,
            reference,
            old,
            new,
            by,
        } => {
            let reference = String::from_utf8_lossy(&reference).into_owned();
            let moved = format!("{} by {}", how_moved(&old, &new), who(by.as_ref()));
            let key = Key::Ref {
                repo: repo.clone(),
                reference: reference.clone(),
            };
            let fired = Fired::Moved {
                repo,
                reference,
                moved,
            };
            fire(ctx, key, fired)
        }
        forge_contract::Watched::Opened { .. }
        | forge_contract::Watched::Dispatched { .. }
        | forge_contract::Watched::Edited { .. }
        | forge_contract::Watched::Staged { .. }
        | forge_contract::Watched::Head { .. } => Ok(()),
        forge_contract::Watched::Status {
            repo,
            commit,
            status,
        } => ended_check(ctx, repo, commit, status),
        forge_contract::Watched::Left {
            repo,
            n,
            into,
            reason,
        } => {
            let how = left_words(&into, &reason);
            let key = Key::Change {
                repo: repo.clone(),
                n,
            };
            fire(ctx, key, Fired::LeftQueue { repo, n, how })
        }
        forge_contract::Watched::Reviewed {
            repo,
            n,
            id,
            verdict,
            by,
        } => {
            let how = reviewed_words(&by, id, &verdict);
            let key = Key::Review {
                repo: repo.clone(),
                n,
            };
            fire(ctx, key, Fired::Reviewed { repo, n, how })
        }
        forge_contract::Watched::Closed { repo, n, by } => {
            let how = format!("was closed by {}", who(Some(&by)));
            ended_change(ctx, repo, n, how, Until::Closed)
        }
        forge_contract::Watched::Merged { repo, n, oid, by } => {
            let how = format!("was merged by {} as {oid}", who(Some(&by)));
            ended_change(ctx, repo, n, how, Until::Merged)
        }
    }
}

fn ended_change(
    ctx: &ExecCtx,
    repo: String,
    n: u64,
    how: String,
    ending: Until,
) -> Result<(), Error> {
    let key = Key::Change {
        repo: repo.clone(),
        n,
    };
    let fired = Fired::Ended {
        repo,
        n,
        how,
        ending,
    };
    fire(ctx, key, fired)
}

fn ended_check(
    ctx: &ExecCtx,
    repo: String,
    commit: String,
    status: forge_contract::CommitStatus,
) -> Result<(), Error> {
    if status.state == forge_contract::CheckState::Pending {
        return Ok(());
    }
    let how = check_words(&repo, &commit, &status);
    for context in [Some(status.context.clone()), None] {
        let key = Key::Status {
            repo: repo.clone(),
            commit: commit.clone(),
            context,
        };
        let fired = Fired::Status {
            repo: repo.clone(),
            commit: commit.clone(),
            how: how.clone(),
        };
        fire(ctx, key, fired)?;
    }
    Ok(())
}

fn check_words(repo: &str, commit: &str, status: &forge_contract::CommitStatus) -> String {
    let state = match &status.state {
        forge_contract::CheckState::Superseded { by: Some(by) } => {
            format!("was superseded by the run on {by}")
        }
        forge_contract::CheckState::Superseded { by: None } => "was superseded".to_owned(),
        state => state.word().to_owned(),
    };
    let reporter = who(Some(&status.reporter));
    let log = status
        .url
        .as_ref()
        .map_or(String::new(), |url| format!(" ({url})"));
    let context = &status.context;
    format!("{context} on commit {commit} in {repo} {state}, reported by {reporter}{log}")
}

fn still_to_end(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    context: Option<&str>,
) -> Result<(), Error> {
    let mut named = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let asked = forge_contract::Query::Statuses {
            repo: repo.to_owned(),
            commit: commit.to_owned(),
            page,
        };
        let found = match ctx.query(forge_contract::PROGRAM, &asked)? {
            forge_contract::Reply::Statuses { page, .. } => page,
            other => {
                return Err(unexpected_reply(
                    forge_contract::PROGRAM,
                    "Statuses",
                    &other,
                ));
            }
        };
        named.extend(
            found
                .items
                .into_iter()
                .filter(|status| context.is_none_or(|context| status.context == context)),
        );
        let Some(next) = found.next else {
            break;
        };
        page = PageRequest {
            after: Some(next),
            ..PageRequest::every()
        };
    }
    let still_checking = named
        .iter()
        .any(|status| status.state == forge_contract::CheckState::Pending);
    let Some(last) = named.iter().max_by_key(|status| status.height) else {
        return Ok(());
    };
    if still_checking {
        return Ok(());
    }
    let which = match context {
        Some(context) => format!("{context} on commit {commit} in {repo} has"),
        None => format!("every check on commit {commit} in {repo} has"),
    };
    Err(wrong_state(format!(
        "{which} ended already, the last {} at block {}: read forge's Statuses, or wake on a check that is still to end",
        last.state.word(),
        last.height
    )))
}

fn node_at(
    ctx: &QueryCtx,
    path: &str,
    at: Option<BlobId>,
) -> Result<Option<files_contract::Node>, Error> {
    let asked = files_contract::Query::Stat {
        path: path.to_owned(),
        at,
    };
    match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Stat { entry, .. } => Ok(entry.map(|entry| entry.node)),
        other => Err(unexpected_reply(files_contract::PROGRAM, "Stat", &other)),
    }
}

fn files_wakes(ctx: &ExecCtx, opened: bool) -> Result<(), Error> {
    let before = FILE_COUNT.get(ctx)?.unwrap_or(0);
    let after = match opened {
        true => before + 1,
        false => before.saturating_sub(1),
    };
    FILE_COUNT.put(ctx, &after);
    match (before, after) {
        (0, 1) => subscription(ctx, root(files_contract::PROGRAM), true),
        (1, 0) => subscription(ctx, root(files_contract::PROGRAM), false),
        _ => {}
    }
    Ok(())
}

fn filed(ctx: &ExecCtx, row: files_contract::SnapshotRow) -> Result<(), Error> {
    let mut touched = BTreeSet::new();
    for path in changed_paths(ctx, &row)? {
        touched.extend(ancestors(&path));
        touched.extend(watched_below(ctx, &path)?);
    }
    for path in touched {
        if node_changed(ctx, &path, &row)? {
            fire(ctx, Key::Path { path }, Fired::Filed(row.clone()))?;
        }
    }
    Ok(())
}

fn watched_below(ctx: &QueryCtx, path: &str) -> Result<BTreeSet<String>, Error> {
    let folder = format!("{}/", path.trim_end_matches('/'));
    let key = PATH_WAKES.key(&folder);
    let under = key.strip_suffix(&[0, 0][..]).unwrap_or(&key);
    let watched = PATH_WAKES.scan(ctx, Range::prefix(under))?;
    Ok(watched.into_iter().map(|(path, _)| path).collect())
}

fn node_changed(
    ctx: &QueryCtx,
    path: &str,
    row: &files_contract::SnapshotRow,
) -> Result<bool, Error> {
    let key = Key::Path {
        path: path.to_owned(),
    };
    let lo = FIRED.get(ctx, &abi::encode(&key))?.unwrap_or(0);
    let hi = LAST.get(ctx)?.unwrap_or(0);
    let Some(id) = first_in(ctx, &key, lo, hi)? else {
        return Ok(false);
    };
    let Some(watch) = FILE_WAKES.get(ctx, &id)? else {
        return Ok(true);
    };
    Ok(node_then(ctx, path, row)? != watch.node)
}

fn node_then(
    ctx: &QueryCtx,
    path: &str,
    row: &files_contract::SnapshotRow,
) -> Result<Option<files_contract::Node>, Error> {
    match node_at(ctx, path, Some(row.id)) {
        Err(error) if error.code == code::NOT_FOUND => node_at(ctx, path, None),
        other => other,
    }
}

fn changed_paths(ctx: &QueryCtx, row: &files_contract::SnapshotRow) -> Result<Vec<String>, Error> {
    let Some(parent) = row.parent else {
        let asked = files_contract::Query::Find {
            prefix: String::new(),
            at: Some(row.id),
            page: PageRequest::every(),
        };
        return match ctx.query(files_contract::PROGRAM, &asked)? {
            files_contract::Reply::Listing { entries, .. } => {
                Ok(entries.items.into_iter().map(|entry| entry.path).collect())
            }
            other => Err(unexpected_reply(files_contract::PROGRAM, "Find", &other)),
        };
    };
    let asked = files_contract::Query::Diff {
        from: parent,
        to: row.id,
        prefix: String::new(),
    };
    match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Diff(entries) => {
            Ok(entries.into_iter().map(|entry| entry.path).collect())
        }
        other => Err(unexpected_reply(files_contract::PROGRAM, "Diff", &other)),
    }
}

fn ancestors(path: &str) -> Vec<String> {
    let mut found = vec!["/".to_owned()];
    let mut at = String::new();
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        at = format!("{at}/{segment}");
        found.push(at.clone());
    }
    found
}

fn filed_words(path: &str, how: &str, row: &files_contract::SnapshotRow) -> String {
    let snapshot = abi::hex(row.id.digest());
    let by = who(Some(&row.author));
    let said = match row.message.trim() {
        "" => String::new(),
        message => format!(" (\"{message}\")"),
    };
    format!("{path} {how} in files snapshot {snapshot} by {by}{said}")
}

fn fire(ctx: &ExecCtx, key: Key, fired: Fired) -> Result<(), Error> {
    let at = abi::encode(&key);
    let lo = FIRED.get(ctx, &at)?.unwrap_or(0);
    let hi = LAST.get(ctx)?.unwrap_or(0);
    if first_in(ctx, &key, lo, hi)?.is_none() {
        return Ok(());
    }
    let booked = fan(ctx, Firing { key, fired, lo, hi })?;
    let left = FANNING.get(ctx, &at)?.unwrap_or(0) + booked;
    if left > 0 {
        FIRED.put(ctx, &at, &hi);
        FANNING.put(ctx, &at, &left);
    }
    Ok(())
}

fn first_in(ctx: &QueryCtx, key: &Key, lo: u64, hi: u64) -> Result<Option<u64>, Error> {
    let found = match key {
        Key::Ref { repo, reference } => {
            let head = (repo.clone(), reference.clone());
            let range = REF_WAKES
                .prefix_of(&head)
                .after(REF_WAKES.key(&(head, lo)))
                .limit(1);
            REF_WAKES.scan(ctx, range)?.first().map(|(_, id)| *id)
        }
        Key::Change { repo, n } | Key::Review { repo, n } => {
            let head = (repo.clone(), *n);
            let range = CHANGE_WAKES
                .prefix_of(&head)
                .after(CHANGE_WAKES.key(&(head, lo)))
                .limit(1);
            CHANGE_WAKES.scan(ctx, range)?.first().map(|(_, id)| *id)
        }
        Key::Path { path } => {
            let range = PATH_WAKES
                .prefix_of(path)
                .after(PATH_WAKES.key(&(path.clone(), lo)))
                .limit(1);
            PATH_WAKES.scan(ctx, range)?.first().map(|(_, id)| *id)
        }
        Key::Place { channel_id, thread } => {
            let head = (channel_id.clone(), *thread);
            let range = CLEAR_WAKES
                .prefix_of(&head)
                .after(CLEAR_WAKES.key(&(head, lo)))
                .limit(1);
            CLEAR_WAKES.scan(ctx, range)?.first().map(|(_, id)| *id)
        }
        Key::Status {
            repo,
            commit,
            context,
        } => {
            let head = (repo.clone(), commit.clone(), context.clone());
            let range = STATUS_WAKES
                .prefix_of(&head)
                .after(STATUS_WAKES.key(&(head, lo)))
                .limit(1);
            STATUS_WAKES.scan(ctx, range)?.first().map(|(_, id)| *id)
        }
        Key::Program { program, .. } => {
            let range = BY_PROGRAM
                .prefix_of(program)
                .after(BY_PROGRAM.key(&(program.clone(), lo)))
                .limit(1);
            BY_PROGRAM.scan(ctx, range)?.first().map(|((_, id), _)| *id)
        }
    };
    Ok(found.filter(|id| *id <= hi))
}

// What a wake ends with, or nothing while it goes on.
fn over(ctx: &ExecCtx, row: &Kept, fired: &Fired) -> Result<Option<Over>, Error> {
    let words = match fired {
        Fired::Moved {
            repo,
            reference,
            moved,
        } => match row.event {
            WaitFor::Change { n, .. } => {
                format!("change {n} in {repo}: its source {reference} {moved}")
            }
            _ => format!("{reference} in {repo} {moved}"),
        },
        Fired::Ended {
            repo,
            n,
            how,
            ending,
        } => {
            let words = format!("change {n} in {repo} {how}");
            match row.event {
                WaitFor::Settled { until, .. } => return Ok(Some(settled(until, *ending, words))),
                _ => words,
            }
        }
        Fired::Filed(snapshot) => {
            let Some(watch) = FILE_WAKES.get(ctx, &row.id)? else {
                let key = FILE_WAKES.key(&row.id);
                return Err(corrupt(
                    "file wake",
                    &key,
                    "an open file wake keeps no path",
                ));
            };
            let there = node_then(ctx, &watch.path, snapshot)?.is_some();
            let how = match (watch.node.is_some(), there) {
                (false, _) => "was made",
                (true, false) => "was removed",
                (true, true) => "changed",
            };
            filed_words(&watch.path, how, snapshot)
        }
        Fired::Cleared { channel_id, thread } => {
            format!("{} is clear", place_words(channel_id, *thread))
        }
        Fired::LeftQueue { repo, n, how } => {
            let words = format!("change {n} in {repo} {how}");
            return Ok(Some(left(&row.event, words)));
        }
        Fired::Reviewed { repo, n, how } => format!("change {n} in {repo} {how}"),
        Fired::Status { how, .. } => how.clone(),
        Fired::Program {
            program,
            height,
            unheard,
        } => return program_over(ctx, row, program, *height, unheard.as_deref()),
    };
    Ok(Some(Over::met(words)))
}

fn program_over(
    ctx: &ExecCtx,
    row: &Kept,
    program: &str,
    height: u64,
    unheard: Option<&str>,
) -> Result<Option<Over>, Error> {
    let at = (program.to_owned(), row.id);
    let Some(due) = BY_PROGRAM.get(ctx, &at)? else {
        return Ok(None);
    };
    let next = match program_next(ctx, row.id, program, due, height)? {
        Next::Over(over) => return Ok(Some(over)),
        Next::At(next) => next,
    };
    BY_PROGRAM.put(ctx, &at, &next);
    let cannot = |why| format!("wake cannot hear when program {program}'s change ends: {why}");
    Ok(unheard.map(cannot).map(Over::unmet))
}

fn hears(row: &Kept, fired: &Fired) -> bool {
    match fired {
        Fired::Reviewed { .. } => matches!(row.event, WaitFor::Change { .. }),
        Fired::Moved { .. }
        | Fired::Ended { .. }
        | Fired::Filed(_)
        | Fired::Cleared { .. }
        | Fired::LeftQueue { .. }
        | Fired::Status { .. }
        | Fired::Program { .. } => true,
    }
}

fn fan(ctx: &ExecCtx, firing: Firing) -> Result<u64, Error> {
    let Some(id) = first_in(ctx, &firing.key, firing.lo, firing.hi)? else {
        return Ok(0);
    };
    let heard = open(ctx, id)?.filter(|row| hears(row, &firing.fired));
    if let Some(row) = heard
        && let Some(over) = over(ctx, &row, &firing.fired)?
    {
        if let Fired::LeftQueue { repo, n, how } = &firing.fired {
            left_told(ctx, &row, repo, *n, how.clone())?;
        }
        end(ctx, id, over)?;
    }
    let mid = id + (firing.hi - id) / 2;
    let mut booked = 0;
    for (lo, hi) in [(id, mid), (mid, firing.hi)] {
        if hi > lo {
            let half = Firing {
                lo,
                hi,
                ..firing.clone()
            };
            next_block(ctx, &Op::Fan { firing: half })?;
            booked += 1;
        }
    }
    Ok(booked)
}

fn next_block(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let schedule = scheduler_contract::Op::Schedule {
        height: ctx.env().height.saturating_add(1),
        target: PROGRAM.into(),
        payload: abi::encode(op),
    };
    ctx.emit(scheduler, &schedule, Wanted::None);
    Ok(())
}

pub(crate) fn fanned(ctx: &ExecCtx, firing: Firing) -> Result<(), Error> {
    if its_own_run(ctx).is_none() {
        return Err(unauthorized(format!(
            "a wake's event is carried on only as {PROGRAM}'s own scheduled entry"
        )));
    }
    let at = abi::encode(&firing.key);
    let others = FANNING.get(ctx, &at)?.unwrap_or(1).saturating_sub(1);
    let left = others + fan(ctx, firing)?;
    if left > 0 {
        FANNING.put(ctx, &at, &left);
    } else {
        FANNING.remove(ctx, &at);
        FIRED.remove(ctx, &at);
    }
    Ok(())
}

fn place_words(channel_id: &str, thread: Option<u64>) -> String {
    match thread {
        Some(root) => format!("thread {root} of #{channel_id}"),
        None => format!("#{channel_id}"),
    }
}

fn root(program: &str) -> Option<String> {
    ducklink::path(program, &[])
}

fn subscription(ctx: &ExecCtx, address: Option<String>, subscribed: bool) {
    let seat = subscriptions_contract::seated(ctx.env());
    let (Some(seat), Some(address)) = (seat, address) else {
        return;
    };
    let op = match subscribed {
        true => subscriptions_contract::Op::Subscribe {
            address,
            deliver: announced_as(),
        },
        false => subscriptions_contract::Op::Unsubscribe { address },
    };
    ctx.emit(seat, &op, Wanted::None);
}

fn place_address(ctx: &QueryCtx, (channel_id, thread): &Place) -> Result<Option<String>, Error> {
    let named = subscriptions_contract::current_name(ctx, chat_contract::PROGRAM)?;
    let room = conversations_contract::Resource::new(&named, chat_contract::ROOM, channel_id);
    let tail =
        conversations_contract::link::path(&conversations_contract::Address::of(room), *thread);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    Ok(ducklink::path(conversations_contract::PROGRAM, &tail))
}

fn hear_place(ctx: &ExecCtx, place: &Place) -> Result<(), Error> {
    if HEARD_PLACES.get(ctx, place)?.is_some() {
        return Ok(());
    }
    let Some(address) = place_address(ctx, place)? else {
        return Ok(());
    };
    subscription(ctx, Some(address.clone()), true);
    HEARD_PLACES.put(ctx, place, &address);
    Ok(())
}

fn leave_place(ctx: &ExecCtx, place: &Place) -> Result<(), Error> {
    let waiting = CLEAR_WAKES.scan(ctx, CLEAR_WAKES.prefix_of(place).limit(1))?;
    if !waiting.is_empty() {
        return Ok(());
    }
    if let Some(address) = HEARD_PLACES.get(ctx, place)? {
        HEARD_PLACES.remove(ctx, place);
        subscription(ctx, Some(address), false);
    }
    Ok(())
}

fn clear(ctx: &QueryCtx, channel_id: &str, thread: Option<u64>) -> Result<bool, Error> {
    let place = (channel_id.to_owned(), thread);
    let mut after = None;
    loop {
        let asked = conversations_contract::Query::Holders {
            resource: chat_contract::room(channel_id),
            thread,
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        };
        let page = match ctx.query(conversations_contract::PROGRAM, &asked)? {
            conversations_contract::Reply::Holders(page) => page,
            other => {
                return Err(unexpected_reply(
                    conversations_contract::PROGRAM,
                    "Holders",
                    &other,
                ));
            }
        };
        for holder in page.items {
            let Some(account) = holder.principal.account() else {
                return Ok(false);
            };
            let range = CLEAR_BY.prefix_of(&(place.clone(), account)).limit(1);
            if CLEAR_BY.scan(ctx, range)?.is_empty() {
                return Ok(false);
            }
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(true),
        }
    }
}

fn settle_place(ctx: &ExecCtx, channel_id: String, thread: Option<u64>) -> Result<(), Error> {
    if !clear(ctx, &channel_id, thread)? {
        return Ok(());
    }
    let key = Key::Place {
        channel_id: channel_id.clone(),
        thread,
    };
    fire(ctx, key, Fired::Cleared { channel_id, thread })
}

fn placed(ctx: &ExecCtx, event: conversations_contract::PlaceEvent) -> Result<(), Error> {
    let conversations_contract::PlaceEvent::Cleared { root_key, thread } = event;
    let Some(room) = conversations_contract::Resource::of_key(&root_key) else {
        return Ok(());
    };
    if room.kind != chat_contract::ROOM
        || !ctx.same_program(&room.program, chat_contract::PROGRAM)?
    {
        return Ok(());
    }
    settle_place(ctx, room.id, thread)
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    let from_the_role = match subscriptions_contract::seated(ctx.env()) {
        Some(seat) => ctx.sent_by_program(&seat)?,
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the subscriptions role hands wake an activity",
        ));
    }
    let Some(program) = activity.program() else {
        return Ok(());
    };
    let unread = |_| invalid(format!("wake cannot read {program}'s event"));
    if ctx.same_program(&program, forge_contract::PROGRAM)? {
        return forged(ctx, abi::decode(&activity.event).map_err(unread)?);
    }
    if ctx.same_program(&program, files_contract::PROGRAM)? {
        return filed(ctx, abi::decode(&activity.event).map_err(unread)?);
    }
    if ctx.same_program(&program, &programs_role(ctx)?)? {
        return match activity.kind == programs_contract::ENDED_KIND {
            true => change_ended(ctx, &activity.addresses),
            false => Ok(()),
        };
    }
    let from_conversations = ctx.same_program(&program, conversations_contract::PROGRAM)?;
    match (
        from_conversations,
        activity.kind == conversations_contract::CLEARED_KIND,
    ) {
        (true, true) => placed(ctx, abi::decode(&activity.event).map_err(unread)?),
        _ => Ok(()),
    }
}

pub(crate) fn subscribe(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid(
            "a Subscribe walk reads at least one clear wake a call",
        ));
    }
    let page = PageRequest {
        after: SUBSCRIBING.get(ctx)?.flatten(),
        limit: Some(u64::from(limit)),
    };
    let next = subscribe_a_page(ctx, &page)?;
    let over = next.is_none();
    SUBSCRIBING.put(ctx, &next);
    ctx.set_return_data(abi::encode(&over));
    Ok(over)
}

pub(crate) fn subscribe_a_page(
    ctx: &ExecCtx,
    page: &PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    if page.after.is_none() {
        CLEAR_COUNT.remove(ctx);
    }
    let listed = CLEAR_WAKES.range(ctx, page)?;
    for (place, _) in &listed.items {
        hear_place(ctx, place)?;
    }
    if listed.next.is_none() {
        let forge_open = FORGE_COUNT.get(ctx)?.unwrap_or(0) > 0;
        let files_open = FILE_COUNT.get(ctx)?.unwrap_or(0) > 0;
        subscription(ctx, root(forge_contract::PROGRAM), forge_open);
        subscription(ctx, root(files_contract::PROGRAM), files_open);
        subscription(ctx, root(conversations_contract::PROGRAM), false);
    }
    Ok(listed.next)
}

fn pods_left(ctx: &ExecCtx) -> Result<(), Error> {
    let Some((id, _)) = PODS.batch(ctx, None, 1)?.rows.into_iter().next() else {
        return Ok(());
    };
    pod_wake_moved(ctx, id)
}

fn pod_wake_moved(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    PODS.remove(ctx, &id);
    let Some(row) = open(ctx, id)? else {
        return Ok(());
    };
    let WaitFor::Pod { name } = &row.event else {
        return Ok(());
    };
    let words =
        format!("{PROGRAM} no longer follows pods, so it stopped waiting on pod {name}: {INSTEAD}");
    end(ctx, id, Over::unmet(words))
}

pub(crate) fn pod_wait(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    pod_wake_moved(ctx, id)
}

pub(crate) fn pod_event(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let egress = ctx.env().role(abi::role::EGRESS)?.clone();
    let from_egress = ctx
        .env()
        .sending_program()
        .is_ok_and(|program| program == egress);
    if !from_egress {
        return Err(unauthorized(format!(
            "only the program bound to the egress role hands {PROGRAM} a pod's wait events"
        )));
    }
    pod_wake_moved(ctx, id)
}

pub(crate) fn wakes(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Kept>, Error> {
    BY_ACCOUNT
        .range_of(ctx, &account, page)?
        .try_map(|(_, id)| {
            WAKES.get(ctx, &id)?.ok_or_else(|| {
                corrupt("by account", &id.to_be_bytes(), "names a wake that is gone")
            })
        })
}

pub(crate) fn overdue(
    ctx: &QueryCtx,
    blocks: u64,
    page: &PageRequest,
) -> Result<PageResponse<WakeRow>, Error> {
    let PageResponse {
        height,
        items: booked,
        next,
    } = SCHEDULED.range(ctx, page)?;
    let mut items = Vec::new();
    for (id, _) in booked {
        let row = WAKES
            .get(ctx, &id)?
            .ok_or_else(|| corrupt("scheduled", &id.to_be_bytes(), "names a wake that is gone"))?;
        let late = matches!(row.event, WaitFor::Height { height: due } if due.saturating_add(blocks) < height);
        if late {
            items.push(row.in_words());
        }
    }
    Ok(PageResponse {
        height,
        items,
        next,
    })
}

pub(crate) fn wake(ctx: &QueryCtx, id: u64) -> Result<Option<Kept>, Error> {
    WAKES.get(ctx, &id)
}

pub(crate) fn marked(ctx: &QueryCtx, id: u64) -> Result<Option<Marked>, Error> {
    let answers = named(ctx, id) || WAKES.has(ctx, &id);
    let armed_for = Marked {
        listener: LISTENERS.get(ctx, &id)?,
        mark: MARKS.get(ctx, &id)?,
    };
    Ok(answers.then_some(armed_for))
}

fn named(ctx: &QueryCtx, id: u64) -> bool {
    LISTENERS.has(ctx, &id) || MARKS.has(ctx, &id)
}
