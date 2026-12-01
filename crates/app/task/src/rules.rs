//! What each op writes and each query answers: every change to a task is a step of its own, and
//! finishing a task closes its conversation.
use ::program::{Error, ExecCtx, QueryCtx, corrupt, invalid, not_found};

use crate::discussed::{close_bound, follow, retell};
use crate::state::{BY_STATUS, INVOLVED, LINKS, NEWEST, NEXT, STEPS, TASKS};
use crate::{
    AccountNumber, PageRequest, PageResponse, Params, Stamp, Status, Step, TaskId, TaskLine,
    TaskRow, What,
};

const DUCK: &str = "duck://";

fn stamp(ctx: &ExecCtx) -> Result<Stamp, Error> {
    let env = ctx.env();
    Ok(Stamp {
        by: ctx.sender_account()?,
        height: env.height,
        time: env.time,
    })
}

fn stored(ctx: &QueryCtx, task: TaskId) -> Result<TaskRow, Error> {
    TASKS
        .get(ctx, &task)?
        .ok_or_else(|| not_found(format!("there is no task {task}")))
}

fn newest_first(task: TaskId) -> TaskId {
    TaskId::MAX - task
}

fn step(ctx: &ExecCtx, task: &mut TaskRow, at: Stamp, what: What) {
    let row = Step {
        task: task.id,
        seq: task.steps,
        at,
        what,
    };
    STEPS.put(ctx, &(task.id, task.steps), &row);
    task.steps += 1;
    task.updated = at;
}

fn titled(title: String) -> Result<String, Error> {
    let title = title.trim().to_owned();
    if title.is_empty() {
        return Err(invalid("a task needs a title"));
    }
    Ok(title)
}

fn address(link: String) -> Result<String, Error> {
    let link = link.trim().to_owned();
    let names_a_resource = link.len() > DUCK.len();
    let is_a_duck_link = link.starts_with(DUCK);
    if !is_a_duck_link {
        return Err(invalid(format!("{link:?} is not a duck:// address")));
    }
    if !names_a_resource {
        return Err(invalid("a duck:// address names a resource"));
    }
    Ok(link)
}

pub(crate) fn first_number(params: &[u8]) -> Result<TaskId, Error> {
    if params.is_empty() {
        return Ok(1);
    }
    let params: Params =
        abi::decode(params).map_err(|_| invalid("task's params are not its Params"))?;
    if params.first == 0 {
        return Err(invalid("task numbers start at 1 or later"));
    }
    Ok(params.first)
}

pub(crate) fn number_from(ctx: &ExecCtx, first: TaskId) -> Result<(), Error> {
    if NEXT.get(ctx)?.is_none() {
        NEXT.put(ctx, &first);
    }
    Ok(())
}

pub(crate) fn create(
    ctx: &ExecCtx,
    title: String,
    owner: Option<AccountNumber>,
    requester: Option<AccountNumber>,
    now: String,
    links: Vec<String>,
) -> Result<TaskId, Error> {
    let title = titled(title)?;
    let links = links
        .into_iter()
        .map(address)
        .collect::<Result<Vec<_>, Error>>()?;
    let at = stamp(ctx)?;
    let id = NEXT.get(ctx)?.unwrap_or(1);
    NEXT.put(ctx, &(id + 1));
    let mut task = TaskRow {
        id,
        title: title.clone(),
        status: Status::Todo,
        owner,
        requester,
        now: String::new(),
        created: at,
        updated: at,
        finished: None,
        steps: 0,
    };
    step(ctx, &mut task, at, What::Opened(title));
    let now = now.trim().to_owned();
    if !now.is_empty() {
        task.now = now.clone();
        step(ctx, &mut task, at, What::Now(now));
    }
    for link in links {
        if LINKS.has(ctx, &(id, link.clone())) {
            continue;
        }
        LINKS.insert(ctx, &(id, link.clone()));
        step(ctx, &mut task, at, What::Linked(link));
    }
    TASKS.put(ctx, &id, &task);
    BY_STATUS.insert(ctx, &(task.status.tag(), id));
    NEWEST.insert(ctx, &newest_first(id));
    for account in owner.into_iter().chain(requester) {
        INVOLVED.insert(ctx, &(account, id));
        follow(ctx, id, account);
    }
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
    step(ctx, &mut task, stamp(ctx)?, What::Now(now));
    TASKS.put(ctx, &id, &task);
    Ok(())
}

pub(crate) fn set_status(ctx: &ExecCtx, id: TaskId, status: Status) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    if task.status == status {
        return Ok(());
    }
    let at = stamp(ctx)?;
    let was_finished = task.status.is_finished();
    let finishes = status.is_finished();
    BY_STATUS.remove(ctx, &(task.status.tag(), id));
    BY_STATUS.insert(ctx, &(status.tag(), id));
    task.status = status;
    task.finished = match (was_finished, finishes) {
        (true, true) => task.finished,
        (false, true) => Some(at),
        (_, false) => None,
    };
    step(ctx, &mut task, at, What::Status(status));
    TASKS.put(ctx, &id, &task);
    if was_finished != finishes {
        retell(ctx, id);
        for account in task.owner.into_iter().chain(task.requester) {
            if finishes {
                INVOLVED.remove(ctx, &(account, id));
            } else {
                INVOLVED.insert(ctx, &(account, id));
            }
        }
    }
    let newly_finished = finishes && !was_finished;
    if newly_finished {
        close_bound(ctx, id);
    }
    Ok(())
}

pub(crate) fn assign(ctx: &ExecCtx, id: TaskId, owner: Option<AccountNumber>) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    if task.owner == owner {
        return Ok(());
    }
    let was_owner = task.owner;
    task.owner = owner;
    step(ctx, &mut task, stamp(ctx)?, What::Owner(owner));
    TASKS.put(ctx, &id, &task);
    let still_asked = was_owner.is_some() && was_owner == task.requester;
    if let Some(account) = was_owner.filter(|_| !still_asked) {
        INVOLVED.remove(ctx, &(account, id));
    }
    if let Some(account) = owner {
        if !task.status.is_finished() {
            INVOLVED.insert(ctx, &(account, id));
        }
        follow(ctx, id, account);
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
    step(ctx, &mut task, stamp(ctx)?, What::Title(title));
    TASKS.put(ctx, &id, &task);
    retell(ctx, id);
    Ok(())
}

pub(crate) fn link(ctx: &ExecCtx, id: TaskId, link: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let link = address(link)?;
    let key = (id, link.clone());
    if LINKS.has(ctx, &key) {
        return Ok(());
    }
    LINKS.insert(ctx, &key);
    step(ctx, &mut task, stamp(ctx)?, What::Linked(link));
    TASKS.put(ctx, &id, &task);
    Ok(())
}

pub(crate) fn unlink(ctx: &ExecCtx, id: TaskId, link: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let link = link.trim().to_owned();
    let key = (id, link.clone());
    if !LINKS.has(ctx, &key) {
        return Ok(());
    }
    LINKS.remove(ctx, &key);
    step(ctx, &mut task, stamp(ctx)?, What::Unlinked(link));
    TASKS.put(ctx, &id, &task);
    Ok(())
}

pub(crate) fn note(ctx: &ExecCtx, id: TaskId, text: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err(invalid("a note needs text"));
    }
    step(ctx, &mut task, stamp(ctx)?, What::Note(text));
    TASKS.put(ctx, &id, &task);
    Ok(())
}

fn listed(ctx: &QueryCtx, id: TaskId) -> Result<TaskRow, Error> {
    TASKS
        .get(ctx, &id)?
        .ok_or_else(|| corrupt(TASKS.prefix(), &TASKS.key(&id), "is indexed but has no row"))
}

pub(crate) fn task(ctx: &QueryCtx, id: TaskId) -> Result<Option<TaskRow>, Error> {
    TASKS.get(ctx, &id)
}

pub(crate) fn tasks(
    ctx: &QueryCtx,
    status: Status,
    page: &PageRequest,
) -> Result<PageResponse<TaskRow>, Error> {
    BY_STATUS
        .range_of(ctx, &status.tag(), page)?
        .try_map(|(_, id)| listed(ctx, id))
}

pub(crate) fn links(
    ctx: &QueryCtx,
    id: TaskId,
    page: &PageRequest,
) -> Result<PageResponse<String>, Error> {
    Ok(LINKS.range_of(ctx, &id, page)?.map(|(_, link)| link))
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
                corrupt(STEPS.prefix(), &STEPS.key(&(id, seq)), "is counted but has no row")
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

pub(crate) fn lines(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<TaskLine>, Error> {
    Ok(TASKS.range(ctx, page)?.map(|(_, task)| TaskLine {
        id: task.id,
        title: task.title,
        status: task.status,
        note: task.now,
    }))
}

pub(crate) fn link_label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let [number] = path else {
        return Ok(None);
    };
    let Ok(id) = number.parse::<TaskId>() else {
        return Ok(None);
    };
    Ok(TASKS.get(ctx, &id)?.map(|task| task.title))
}
