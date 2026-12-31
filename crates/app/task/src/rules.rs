//! What each op writes and each query answers: every change to a task is a step of its own, every
//! write wakes the task's owner unless the owner made it, and finishing a task closes its
//! conversation.
use ::program::{Error, ExecCtx, QueryCtx, Range, corrupt, invalid, not_found, wrong_state};
use abi::open::{Later, Open};
use resource_trait::{Leaves, Removal};
use store::KeyCodec as _;
use store::Listing;
use store::ends::{Said, WaitEnd};
use store::standings::{On, Stage, Standing};

use crate::attributed::report;
use crate::discussed::{follow, retell, tell, wake};
use crate::filed::{is_kept_there, made_in, made_under_nothing, register_opened, tell_again};
use crate::heard::{
    announce_asked, announce_progress, announce_status, ends, hear_link, hear_links,
    is_asked_of_another, is_its_own_talk, is_kept, own_address, unhear_link,
};
use crate::outside::{self, address, address_in};
use crate::said::{Message, message};
use crate::stages::ended;
use crate::state::{
    BRIEFS, COUNTS, FINISHED, FINISHED_BY_TIME, INVOLVED, LINK_KINDS, LINKED_AT, LINKS, NEWEST,
    NEWEST_BY_STATUS, NEXT, PARTICIPANTS, STEPS, TASKS, WAITS, WaitRow,
};
use crate::waits::{Joins, asked_of, may_ask, unmark, unmark_on, waits_on, waits_so_already};
use crate::{
    AccountNumber, BriefRow, Candidate, Dealt, PageRequest, PageResponse, Stamp, Status, Step,
    TaskId, TaskRow, WaitState, What,
};

const STATUSES: [Status; 5] = [
    Status::Todo,
    Status::Active,
    Status::Waiting,
    Status::Done,
    Status::Cancelled,
];

const OPEN: [Status; 3] = [Status::Todo, Status::Active, Status::Waiting];

pub(crate) fn stamp(ctx: &ExecCtx) -> Result<Stamp, Error> {
    let env = ctx.env();
    Ok(Stamp {
        by: ctx.sender_account()?,
        height: env.height,
        time: env.time,
    })
}

pub(crate) fn stored(ctx: &QueryCtx, task: TaskId) -> Result<TaskRow, Error> {
    TASKS.get(ctx, &task)?.ok_or_else(|| {
        not_found(format!(
            "there is no task {task}: Search finds one by a word of its title"
        ))
    })
}

pub(crate) fn newest_first(task: TaskId) -> TaskId {
    TaskId::MAX - task
}

fn last_first(time: u64) -> u64 {
    u64::MAX - time
}

fn finished_key(account: AccountNumber, at: Stamp, id: TaskId) -> (AccountNumber, u64, TaskId) {
    (account, last_first(at.time), id)
}

fn list_finished(ctx: &ExecCtx, task: &TaskRow, at: Stamp) {
    for account in task.owner.into_iter().chain(task.requester) {
        FINISHED.insert(ctx, &finished_key(account, at, task.id));
    }
    FINISHED_BY_TIME.put(ctx, &(last_first(at.time), task.id), &task.status);
}

fn unlist_finished(ctx: &ExecCtx, task: &TaskRow, at: Stamp) {
    for account in task.owner.into_iter().chain(task.requester) {
        FINISHED.remove(ctx, &finished_key(account, at, task.id));
    }
    FINISHED_BY_TIME.remove(ctx, &(last_first(at.time), task.id));
}

fn file(ctx: &ExecCtx, status: Status, id: TaskId) -> Result<(), Error> {
    let key = (status.tag(), newest_first(id));
    if NEWEST_BY_STATUS.has(ctx, &key) {
        return Ok(());
    }
    NEWEST_BY_STATUS.insert(ctx, &key);
    let held = COUNTS.get(ctx, &status.tag())?.unwrap_or(0);
    COUNTS.put(ctx, &status.tag(), &(held + 1));
    Ok(())
}

fn unfile(ctx: &ExecCtx, status: Status, id: TaskId) -> Result<(), Error> {
    let key = (status.tag(), newest_first(id));
    if !NEWEST_BY_STATUS.has(ctx, &key) {
        return Ok(());
    }
    NEWEST_BY_STATUS.remove(ctx, &key);
    let held = COUNTS.get(ctx, &status.tag())?.unwrap_or(0);
    let left = held.checked_sub(1).ok_or_else(|| {
        corrupt(
            COUNTS.prefix(),
            &COUNTS.key(&status.tag()),
            "counts fewer tasks than its status files",
        )
    })?;
    match left {
        0 => COUNTS.remove(ctx, &status.tag()),
        left => COUNTS.put(ctx, &status.tag(), &left),
    }
    Ok(())
}

pub(crate) fn step(ctx: &ExecCtx, task: &mut TaskRow, at: Stamp, what: What) {
    let row = Step {
        task: task.id,
        seq: task.steps,
        at,
        what,
    };
    STEPS.put(ctx, &(task.id, task.steps), &row);
    crate::nows::keep(ctx, &row);
    task.steps += 1;
    task.updated = at;
}

pub(crate) fn kept(ctx: &ExecCtx, task: &TaskRow, at: Stamp, woke_by: &What) -> Result<(), Error> {
    keep(ctx, task, at)?;
    if let What::Now(_) | What::Title(_) | What::Owner(_) = woke_by {
        announce_progress(ctx, task)?;
    }
    wake(ctx, task, at, woke_by)
}

fn keep(ctx: &ExecCtx, task: &TaskRow, at: Stamp) -> Result<(), Error> {
    PARTICIPANTS.insert(ctx, &(task.id, at.by));
    put(ctx, task)
}

pub(crate) fn put(ctx: &ExecCtx, task: &TaskRow) -> Result<(), Error> {
    let before = TASKS.get(ctx, &task.id)?;
    crate::panels::shelve(ctx, before.as_ref(), task)?;
    crate::search::keep(ctx, before.as_ref(), task);
    TASKS.put(ctx, &task.id, task);
    Ok(())
}

fn titled(title: String) -> Result<String, Error> {
    let title = title.trim().to_owned();
    if title.is_empty() {
        return Err(invalid("a task needs a title"));
    }
    Ok(title)
}

pub(crate) fn duck_link(ctx: &QueryCtx, link: &str) -> Result<String, Error> {
    let link = link.trim();
    match ducklink::Link::parse(link) {
        Ok(_) => Ok(link.to_owned()),
        Err(refused) => Err(invalid(format!("{} {}", refused.sentence, links_here(ctx)))),
    }
}

fn links_here(ctx: &QueryCtx) -> String {
    let network = messaging_trait::this_chain(ctx);
    let network = network.map_or("<name>-<salt>".to_owned(), |here| here.authority());
    let task = format!("duck://{network}/@{}/1", ctx.env().program);
    format!("A link to something on this network starts duck://{network}/, like {task} for task 1.")
}

fn keep_link(
    ctx: &ExecCtx,
    id: TaskId,
    link: &str,
    message: Option<&Message>,
    at: Stamp,
) -> Result<(), Error> {
    let key = (id, link.to_owned());
    LINKS.insert(ctx, &key);
    LINKED_AT.put(ctx, &key, &at);
    crate::said::keep(ctx, id, link, message)
}

fn linked_as_opened(
    ctx: &QueryCtx,
    links: Vec<String>,
    asked_by: Option<(String, Message)>,
) -> Vec<(String, Option<Message>)> {
    let mut linked: Vec<_> = (links.into_iter())
        .map(|link| {
            let message = message(ctx, &link);
            (link, message)
        })
        .collect();
    if let Some((link, message)) = asked_by {
        let message = Some(message);
        let linked_already = linked.iter().any(|(_, named)| *named == message);
        if !linked_already {
            linked.insert(0, (link, message));
        }
    }
    linked
}

fn involve(ctx: &ExecCtx, id: TaskId, account: AccountNumber) {
    INVOLVED.insert(ctx, &(account, id));
    PARTICIPANTS.insert(ctx, &(id, account));
    follow(ctx, id, account);
}

pub(crate) struct Opening {
    pub title: String,
    pub owner: Option<AccountNumber>,
    pub requester: Option<AccountNumber>,
    pub now: String,
    pub links: Vec<String>,
    pub brief: String,
    pub parent: Option<String>,
}

pub(crate) fn open(ctx: &ExecCtx, opening: Opening) -> Result<TaskId, Error> {
    let title = titled(opening.title)?;
    let made = match opening.parent {
        Some(parent) => made_in(ctx, parent)?,
        None => made_under_nothing(ctx)?,
    };
    let at = stamp(ctx)?;
    let is_for_itself = [opening.owner, opening.requester] == [Some(at.by); 2];
    let is_everyones = !(is_for_itself && is_kept_there(ctx, &made, at.by)?);
    let links = (opening.links.iter())
        .map(|given| address_in(ctx, given, is_everyones))
        .collect::<Result<Vec<_>, Error>>()?;
    let id = NEXT.get(ctx)?.unwrap_or(1);
    NEXT.put(ctx, &(id + 1));
    if is_everyones {
        for (link, given) in links.iter().zip(&opening.links) {
            outside::linked(ctx, id, link, given, at.by)?;
        }
    }
    let mut task = TaskRow {
        id,
        title: title.clone(),
        status: Status::Todo,
        owner: opening.owner,
        requester: opening.requester,
        now: String::new(),
        created: at,
        updated: at,
        finished: None,
        steps: 0,
    };
    let opened = What::Opened(title);
    step(ctx, &mut task, at, opened.clone());
    let now = opening.now.trim().to_owned();
    if !now.is_empty() {
        task.now = now.clone();
        step(ctx, &mut task, at, What::Now(now));
    }
    let brief = opening.brief.trim().to_owned();
    if !brief.is_empty() {
        BRIEFS.put(
            ctx,
            &id,
            &BriefRow {
                text: brief.clone(),
                at,
            },
        );
        step(ctx, &mut task, at, What::Brief(brief));
    }
    for (link, message) in linked_as_opened(ctx, links, made.asked_by) {
        if LINKS.has(ctx, &(id, link.clone())) {
            continue;
        }
        keep_link(ctx, id, &link, message.as_ref(), at)?;
        hear_link(ctx, id, &link)?;
        step(ctx, &mut task, at, What::Linked(link));
    }
    file(ctx, task.status, id)?;
    NEWEST.insert(ctx, &newest_first(id));
    for account in opening.owner.into_iter().chain(opening.requester) {
        involve(ctx, id, account);
    }
    report(ctx, &task)?;
    kept(ctx, &task, at, &opened)?;
    announce_asked(ctx, &task)?;
    register_opened(ctx, id, made.under, made.by)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

pub(crate) fn set_now(ctx: &ExecCtx, id: TaskId, now: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let now = now.trim().to_owned();
    if task.now == now {
        return Ok(());
    }
    task.now = now.clone();
    let at = stamp(ctx)?;
    let what = What::Now(now);
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    Ok(())
}

/// Any account may cancel any task, but only whoever opened one takes it away with what it sits in:
/// others work at theirs.
pub(crate) fn removal(
    ctx: &QueryCtx,
    tail: &[String],
    by: AccountNumber,
) -> Result<Option<Removal>, Error> {
    let [task] = tail else {
        return Ok(None);
    };
    let Ok(task) = task.parse::<TaskId>() else {
        return Ok(None);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    if !crate::kept::tells_its_readers(ctx, task)? || row.status.is_finished() {
        return Ok(None);
    }
    let cancelled = crate::Op::SetStatus {
        task,
        status: Status::Cancelled,
    };
    Ok((row.created.by == by).then(|| Removal {
        op: abi::encode(&cancelled),
        leaves: Leaves::Itself,
    }))
}

pub(crate) fn set_status(ctx: &ExecCtx, id: TaskId, status: Status) -> Result<(), Error> {
    set_status_at(ctx, id, status, stamp(ctx)?)
}

pub(crate) fn set_status_at(
    ctx: &ExecCtx,
    id: TaskId,
    status: Status,
    at: Stamp,
) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    if task.status == status {
        return Ok(());
    }
    let was = task.status;
    let was_finished = was.is_finished();
    let finishes = status.is_finished();
    let ends_now = finishes & !was_finished;
    if ends_now {
        crate::kept_open::may_finish(ctx, id)?;
    }
    unfile(ctx, was, id)?;
    file(ctx, status, id)?;
    task.status = status;
    let finished_before = task.finished;
    task.finished = match (was_finished, finishes) {
        (true, true) => finished_before,
        (false, true) => Some(at),
        (_, false) => None,
    };
    match (finished_before, task.finished) {
        (_, Some(at)) => list_finished(ctx, &task, at),
        (Some(at), None) => unlist_finished(ctx, &task, at),
        (None, None) => {}
    }
    let unwaited = match status {
        Status::Waiting => Vec::new(),
        _ => unmark(ctx, id)?,
    };
    for wait in unwaited {
        step(ctx, &mut task, at, What::Unawaited(wait.link));
    }
    let what = What::Status(status);
    step(ctx, &mut task, at, what.clone());
    keep(ctx, &task, at)?;
    match (was_finished, finishes) {
        (false, false) => tell(ctx, &task, at, &what, None)?,
        (false, true) => {
            tell(ctx, &task, at, &what, None)?;
            turn_posting(ctx, &task, false)?;
            tell_again(ctx, id)?;
        }
        (true, false) => {
            turn_posting(ctx, &task, true)?;
            tell(ctx, &task, at, &what, task.owner)?;
            tell_again(ctx, id)?;
        }
        (true, true) => {}
    }
    announce_status(ctx, &task, was, at)
}

fn turn_posting(ctx: &ExecCtx, task: &TaskRow, opens: bool) -> Result<(), Error> {
    hear_links(ctx, task.id, opens)?;
    report(ctx, task)?;
    retell(ctx, task.id);
    for account in task.owner.into_iter().chain(task.requester) {
        if opens {
            INVOLVED.insert(ctx, &(account, task.id));
        } else {
            INVOLVED.remove(ctx, &(account, task.id));
        }
    }
    Ok(())
}

pub(crate) fn assign(ctx: &ExecCtx, id: TaskId, owner: Option<AccountNumber>) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    if task.owner == owner {
        return Ok(());
    }
    let was_owner = task.owner;
    let was_asked = is_asked_of_another(&task);
    task.owner = owner;
    let at = stamp(ctx)?;
    let what = What::Owner(owner);
    step(ctx, &mut task, at, what.clone());
    let still_asked = was_owner.is_some() && was_owner == task.requester;
    if let Some(account) = was_owner.filter(|_| !still_asked) {
        INVOLVED.remove(ctx, &(account, id));
        if let Some(at) = task.finished {
            FINISHED.remove(ctx, &finished_key(account, at, id));
        }
    }
    if let Some(at) = task.finished {
        list_finished(ctx, &task, at);
    }
    if let Some(account) = owner {
        if !task.status.is_finished() {
            INVOLVED.insert(ctx, &(account, id));
        }
        PARTICIPANTS.insert(ctx, &(id, account));
        follow(ctx, id, account);
    }
    report(ctx, &task)?;
    kept(ctx, &task, at, &what)?;
    if !was_asked {
        announce_asked(ctx, &task)?;
    }
    Ok(())
}

pub(crate) fn retitle(ctx: &ExecCtx, id: TaskId, title: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let title = titled(title)?;
    if task.title == title {
        return Ok(());
    }
    task.title = title.clone();
    let at = stamp(ctx)?;
    let what = What::Title(title);
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    retell(ctx, id);
    Ok(())
}

pub(crate) fn link(ctx: &ExecCtx, id: TaskId, link: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let given = link;
    let link = address(ctx, id, &given)?;
    let at = stamp(ctx)?;
    if !is_kept(ctx, id)? {
        outside::linked(ctx, id, &link, &given, at.by)?;
    }
    if LINKS.has(ctx, &(id, link.clone())) {
        return Ok(());
    }
    keep_link(ctx, id, &link, message(ctx, &link).as_ref(), at)?;
    if !task.status.is_finished() {
        hear_link(ctx, id, &link)?;
    }
    let what = What::Linked(link);
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    Ok(())
}

pub(crate) fn unlink(ctx: &ExecCtx, id: TaskId, link: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let link = match outside_trait::is_an_address(&link) {
        true => address(ctx, id, &link)?,
        false => link.trim().to_owned(),
    };
    let key = (id, link.clone());
    if !LINKS.has(ctx, &key) {
        return Ok(());
    }
    LINKS.remove(ctx, &key);
    LINKED_AT.remove(ctx, &key);
    LINK_KINDS.remove(ctx, &key);
    crate::said::forget(ctx, id, &link)?;
    if !task.status.is_finished() {
        unhear_link(ctx, id, &link)?;
    }
    let at = stamp(ctx)?;
    if !is_kept(ctx, id)? {
        outside::unlinked(ctx, id, &link, at.by)?;
    }
    for wait in unmark_on(ctx, id, std::slice::from_ref(&link))? {
        step(ctx, &mut task, at, What::Unawaited(wait.link));
    }
    let what = What::Unlinked(link);
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    Ok(())
}

pub(crate) fn will_end(
    ctx: &QueryCtx,
    link: &str,
    awaited: Option<AccountNumber>,
) -> Result<(), Error> {
    let ends = ends(ctx, link)?;
    if ends.is_empty() {
        return Err(invalid(format!(
            "a task waits only on something of this network, and {link} names nothing here. {}",
            links_here(ctx)
        )));
    }
    let says = |wanted: Said| ends.iter().any(|(_, said)| *said == wanted);
    let by_an_act = says(Said::Ends(WaitEnd::AnAct));
    let ends_so = says(Said::Ends(WaitEnd::Comes)) || (by_an_act && awaited.is_some());
    if ends_so {
        return Ok(());
    }
    let came = ends.iter().find_map(|(_, said)| match said {
        Said::Ends(WaitEnd::Came { text }) => Some(text),
        _ => None,
    });
    if let Some(came) = came {
        return Err(wrong_state(format!(
            "{link} is over: {came}. Nothing is left to wait on there"
        )));
    }
    if by_an_act {
        return Err(invalid(format!(
            "only an account's act ends a wait on {link}: name in awaited the account whose act there this task waits for"
        )));
    }
    let never = ends.iter().find(|(_, said)| *said == Said::Never);
    let (program, _) = never.unwrap_or(&ends[0]);
    Err(invalid(match never {
        Some(_) => format!(
            "nothing {program} announces ends a wait on {link}: its LinkEnds query says at which of its addresses one ends, and its guide what makes one end there"
        ),
        None => format!(
            "{program} answers no LinkEnds query, so it does not say that anything ends a wait on {link}"
        ),
    }))
}

/// Awaits what comes at a link, and answers whoever sent it that a person is asked something by it.
pub(crate) fn await_on(
    ctx: &ExecCtx,
    id: TaskId,
    to: String,
    awaited: Option<AccountNumber>,
    joins: Joins,
) -> Result<(), Error> {
    if let Some(account) = awaited {
        may_ask(ctx, id, &address(ctx, id, &to)?, account)?;
    }
    wait(ctx, id, to, awaited, joins)?;
    let says = match awaited {
        Some(account) => asked_of(ctx, id, account)?,
        None => None,
    };
    ctx.set_return_data(abi::encode(&says));
    Ok(())
}

pub(crate) fn wait(
    ctx: &ExecCtx,
    id: TaskId,
    to: String,
    awaited: Option<AccountNumber>,
    joins: Joins,
) -> Result<(), Error> {
    let linked = address(ctx, id, &to)?;
    let task = stored(ctx, id)?;
    if task.status.is_finished() {
        return Err(wrong_state(format!(
            "task {id} is {:?}: a finished task waits on nothing. Set it Active first (SetStatus) if its work goes on, or open a new one that links it",
            task.status
        )));
    }
    if is_kept(ctx, id)? {
        outside::is_looked_at(ctx, &linked)?;
    }
    let is_its_own_talk = is_its_own_talk(ctx, id, &linked)?;
    match is_its_own_talk {
        true if awaited.is_none() => {
            return Err(invalid(format!(
                "task {id} waits on its own conversation only for someone's answer: say whose in awaited, or set it Done (SetStatus) if its work is over"
            )));
        }
        true => {}
        false => will_end(ctx, &linked, awaited)?,
    }
    if waits_so_already(ctx, id, (&linked, awaited), joins)? {
        return Ok(());
    }
    if !is_its_own_talk {
        link(ctx, id, to)?;
    }
    let at = stamp(ctx)?;
    set_status_at(ctx, id, Status::Waiting, at)?;
    let mut task = stored(ctx, id)?;
    let holds = joins == Joins::Holding;
    let wait = WaitRow {
        link: linked.clone(),
        awaited,
        state: WaitState::Waiting,
        at,
        holds: Later(holds),
    };
    waits_on(ctx, id, wait, joins)?;
    let what = match awaited.filter(|_| holds) {
        Some(until) => What::Happened {
            link: Some(linked),
            happened: Dealt::Held(until).happened(own_address(ctx, id).unwrap_or_default()),
        },
        None => What::Awaits {
            link: linked,
            awaited,
        },
    };
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    Ok(())
}

pub(crate) fn set_link_kind(
    ctx: &ExecCtx,
    id: TaskId,
    to: String,
    kind: String,
) -> Result<(), Error> {
    let linked = address(ctx, id, &to)?;
    let kind = kind.trim().to_owned();
    let key = (id, linked.clone());
    let kind_before = LINK_KINDS.get(ctx, &key)?.unwrap_or_default();
    if kind_before == kind {
        return Ok(());
    }
    link(ctx, id, to)?;
    let mut task = stored(ctx, id)?;
    let clears = kind.is_empty();
    if clears {
        LINK_KINDS.remove(ctx, &key);
    } else {
        LINK_KINDS.put(ctx, &key, &kind);
    }
    let at = stamp(ctx)?;
    let what = What::Kind { link: linked, kind };
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    Ok(())
}

pub(crate) fn note(ctx: &ExecCtx, id: TaskId, text: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err(invalid("a note needs text"));
    }
    let at = stamp(ctx)?;
    let what = What::Note(text);
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)?;
    Ok(())
}

pub(crate) fn listed(ctx: &QueryCtx, id: TaskId) -> Result<TaskRow, Error> {
    TASKS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(TASKS.prefix(), &TASKS.key(&id), "is indexed but has no row"))
}

pub(crate) fn task(ctx: &QueryCtx, id: TaskId) -> Result<Option<TaskRow>, Error> {
    TASKS.get(ctx, &id)
}

pub(crate) fn newest_in_status(
    ctx: &QueryCtx,
    status: Status,
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    NEWEST_BY_STATUS
        .range_of(ctx, &status.tag(), page)?
        .try_map(|(_, inverted)| listed(ctx, newest_first(inverted)))
}

pub(crate) fn unfinished(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    open_newest(
        ctx,
        &page.listing(ctx, PageRequest::scope_of(&"unfinished"))?,
    )?
    .try_map(|task| listed(ctx, task))
}

pub(crate) fn open_newest(
    ctx: &QueryCtx,
    listing: &Listing,
) -> Result<PageResponse<TaskId>, Error> {
    let one_more = listing.limit().saturating_add(1);
    let mut open = Vec::new();
    for status in OPEN {
        let of_status = NEWEST_BY_STATUS.prefix_of(&status.tag());
        let left = match listing.after() {
            Some(after) => {
                of_status.after([NEWEST_BY_STATUS.key(&status.tag()), after.to_vec()].concat())
            }
            None => of_status,
        };
        let tasks = NEWEST_BY_STATUS.scan(ctx, left.limit(one_more))?;
        open.extend(
            tasks
                .into_iter()
                .map(|(_, inverted)| (inverted.key_bytes(), newest_first(inverted))),
        );
    }
    open.sort();
    Ok(listing.reply(open))
}

pub(crate) fn numbered(
    ctx: &QueryCtx,
    tasks: &[TaskId],
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&tasks))?
        .slice(tasks)?;
    let rows: Vec<Option<TaskRow>> = (asked.items.iter())
        .map(|id| TASKS.get(ctx, id))
        .collect::<Result<_, _>>()?;
    Ok(PageResponse {
        height: asked.height,
        items: rows.into_iter().flatten().collect(),
        next: asked.next,
    })
}

pub(crate) fn counts(ctx: &QueryCtx) -> Result<Vec<(Status, u64)>, Error> {
    STATUSES
        .into_iter()
        .map(|status| Ok((status, COUNTS.get(ctx, &status.tag())?.unwrap_or(0))))
        .collect()
}

pub(crate) fn file_a_page(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = TASKS.range(ctx, page)?;
    for (id, task) in walked.items {
        file(ctx, task.status, id)?;
        if let Some(at) = task.finished {
            list_finished(ctx, &task, at);
        }
    }
    Ok(walked.next)
}

pub(crate) fn link_stamps(
    ctx: &QueryCtx,
    id: TaskId,
    page: &PageRequest,
) -> Result<PageResponse<(String, Option<Stamp>)>, Error> {
    LINKS.range_of(ctx, &id, page)?.try_map(|key| {
        let at = LINKED_AT.get(ctx, &key)?;
        Ok((key.1, at))
    })
}

pub(crate) fn kinded_links(
    ctx: &QueryCtx,
    id: TaskId,
    page: &PageRequest,
) -> Result<PageResponse<(String, Option<String>)>, Error> {
    LINKS.range_of(ctx, &id, page)?.try_map(|key| {
        let kind = LINK_KINDS.get(ctx, &key)?;
        Ok((key.1, kind))
    })
}

pub(crate) fn kinded_links_of(
    ctx: &QueryCtx,
    id: TaskId,
    links: &[String],
    page: &PageRequest,
) -> Result<PageResponse<(String, Option<String>)>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&(id, links)))?
        .slice(links)?;
    let mut items = Vec::new();
    for link in asked.items {
        let key = (id, link);
        if !LINKS.has(ctx, &key) {
            continue;
        }
        let kind = LINK_KINDS.get(ctx, &key)?;
        items.push((key.1, kind));
    }
    Ok(PageResponse {
        height: asked.height,
        items,
        next: asked.next,
    })
}

pub(crate) fn participants(
    ctx: &QueryCtx,
    id: TaskId,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    Ok(PARTICIPANTS
        .range_of(ctx, &id, page)?
        .map(|(_, account)| account))
}

pub(crate) fn participants_of(
    ctx: &QueryCtx,
    tasks: &[TaskId],
    each: u32,
    page: &PageRequest,
) -> Result<PageResponse<(TaskId, Vec<AccountNumber>)>, Error> {
    let first = PageRequest {
        after: None,
        limit: Some(each.into()),
    };
    let asked = page
        .listing(ctx, PageRequest::scope_of(&(tasks, each)))?
        .slice(tasks)?;
    let mut people = Vec::new();
    for id in asked.items {
        people.push((id, participants(ctx, id, &first)?.items));
    }
    Ok(PageResponse {
        height: asked.height,
        items: people,
        next: asked.next,
    })
}

pub(crate) fn steps(
    ctx: &QueryCtx,
    id: TaskId,
    page: &PageRequest,
) -> Result<PageResponse<Step>, Error> {
    Ok(STEPS.range_of(ctx, &id, page)?.map(|(_, step)| step))
}

pub(crate) fn newest_steps(
    ctx: &QueryCtx,
    id: TaskId,
    page: &PageRequest,
) -> Result<PageResponse<Step>, Error> {
    let task = stored(ctx, id)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("newest steps", id)))?;
    let below = match listing.after() {
        None => task.steps,
        Some(bytes) => <[u8; 4]>::try_from(bytes)
            .map(u32::from_be_bytes)
            .map_err(|_| invalid("a newest-steps cursor is a 4-byte step number"))?,
    };
    let from = below.min(task.steps);
    let low = from - u32::try_from(listing.limit()).unwrap_or(u32::MAX).min(from);
    let items = (low..from)
        .rev()
        .map(|seq| {
            STEPS.get(ctx, &(id, seq))?.ok_or_else(|| {
                corrupt(
                    STEPS.prefix(),
                    &STEPS.key(&(id, seq)),
                    "is counted but has no row",
                )
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(listing.page(items, (low > 0).then(|| low.to_be_bytes().to_vec())))
}

pub(crate) fn river(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<TaskRow>, Error> {
    NEWEST
        .range(ctx, page)?
        .try_map(|inverted| listed(ctx, newest_first(inverted)))
}

pub(crate) fn involved(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    INVOLVED
        .range_of(ctx, &account, page)?
        .try_map(|(_, id)| listed(ctx, id))
}

pub(crate) fn finished(
    ctx: &QueryCtx,
    account: AccountNumber,
    since: u64,
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    let mut rows = FINISHED.range_of(ctx, &account, page)?;
    let finished_before = |(_, newest, _): &(AccountNumber, u64, TaskId)| u64::MAX - newest < since;
    if let Some(end) = rows.items.iter().position(finished_before) {
        rows.items.truncate(end);
        rows.next = None;
    }
    rows.try_map(|(_, _, id)| listed(ctx, id))
}

/// What was done for `account` since a time, each with when, the last first.
pub(crate) fn done_since(
    ctx: &QueryCtx,
    account: AccountNumber,
    since: u64,
) -> Result<Vec<(TaskId, u64)>, Error> {
    let first = FINISHED.prefix_of(&account).start;
    let end = abi::prefix_end(&FINISHED.key(&(account, last_first(since))));
    let mut done = Vec::new();
    for (_, newest, id) in FINISHED.scan(ctx, Range::new(first, end))? {
        if FINISHED_BY_TIME.get(ctx, &(newest, id))? == Some(Status::Done) {
            done.push((id, last_first(newest)));
        }
    }
    Ok(done)
}

pub(crate) fn finished_between(
    ctx: &QueryCtx,
    from: u64,
    until: u64,
    page: &PageRequest,
) -> Result<PageResponse<(TaskId, Status, u64)>, Error> {
    let listing = page.listing(
        ctx,
        PageRequest::scope_of(&("finished between", from, until)),
    )?;
    if until <= from {
        return Ok(listing.page(Vec::new(), None));
    }
    let past = |time: u64| abi::prefix_end(&FINISHED_BY_TIME.key(&last_first(time)));
    let mut range = Range::new(past(until).unwrap_or_default(), past(from));
    if let Some(after) = listing.after() {
        range = range.after(after);
    }
    let rows = FINISHED_BY_TIME.scan(ctx, range.limit(listing.limit().saturating_add(1)))?;
    let rows = rows.into_iter().map(|(key, status)| {
        let (last_first_time, id) = key;
        let time = last_first(last_first_time);
        (FINISHED_BY_TIME.key(&key), (id, status, time))
    });
    Ok(listing.reply(rows))
}

pub(crate) fn list_a_page_finished(
    ctx: &ExecCtx,
    page: &PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = TASKS.range(ctx, page)?;
    for (_, task) in walked.items {
        if let Some(at) = task.finished {
            list_finished(ctx, &task, at);
        }
    }
    Ok(walked.next)
}

pub(crate) fn candidates(
    ctx: &QueryCtx,
    skip: &[Status],
    page: &PageRequest,
) -> Result<PageResponse<Open<Candidate>>, Error> {
    let mut tasks = TASKS.range(ctx, page)?.map(|(_, task)| task);
    tasks.items.retain(|task| !skip.contains(&task.status));
    let candidate = |task: TaskRow| Candidate {
        key: task.id.to_string(),
        name: format!("{} · {}", task.title, task.status.word()),
        text: task.now,
    };
    Ok(crate::kept::shown_of(ctx, tasks)?.map(|task| candidate(task).into()))
}

pub(crate) fn standing(ctx: &QueryCtx, task: TaskRow) -> Result<Standing, Error> {
    if let Some((word, tone)) = ended(task.status) {
        let since = task.finished.map_or(task.updated.time, |at| at.time);
        let word = word.to_owned();
        let stage = Stage::Over { word, tone };
        return Ok(Standing { stage, since });
    }
    let (stage, since) = match task.status {
        Status::Todo => {
            let word = "Todo".to_owned();
            (Stage::Unstarted { word }, task.created.time)
        }
        Status::Waiting => waiting(ctx, &task)?,
        Status::Active | Status::Done | Status::Cancelled => {
            (under_way(ctx, task.owner)?, task.updated.time)
        }
    };
    Ok(Standing { stage, since })
}

fn waiting(ctx: &QueryCtx, task: &TaskRow) -> Result<(Stage, u64), Error> {
    let Some(wait) = WAITS.get(ctx, &task.id)? else {
        return Ok((under_way(ctx, task.owner)?, task.updated.time));
    };
    let stage = match (wait.state, wait.asks()) {
        (WaitState::Unwoken, _) => Stage::UnderWay,
        (_, Some(account)) => Stage::Waiting {
            on: On::Account(account),
        },
        (_, None) => Stage::Waiting {
            on: On::Link(wait.link),
        },
    };
    Ok((stage, wait.at.time))
}

fn under_way(ctx: &QueryCtx, owner: Option<AccountNumber>) -> Result<Stage, Error> {
    let Some(owner) = owner else {
        return Ok(Stage::UnderWay);
    };
    let a_person_does_it = !crate::discussed::is_agent(ctx, owner)?;
    Ok(match a_person_does_it {
        true => Stage::Waiting {
            on: On::Account(owner),
        },
        false => Stage::UnderWay,
    })
}
