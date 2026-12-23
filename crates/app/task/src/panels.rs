//! What stands for an account at a glance, as the notifications role asks it for a home screen: what
//! agents do for it, and what it has to do itself. Each task stands on the shelves of its owner and
//! of whoever asked an agent for it, newest moved first, so a panel reads a page of each and no more.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::Open;
use notifications_contract::{
    Panel, PanelMark, PanelRoom, PanelRow, PanelsAsk, PanelsFor, for_the_seat,
};
use store::PageRequest;

use crate::state::{AWAITED, SHELVED, SHELVES, TASKS};
use crate::{AccountNumber, Query, Reply, Status, TaskId, TaskRow};

const AGENTS: u8 = 0;
const OWN: u8 = 1;
const HELD: u8 = 2;
const DONE: u8 = 3;

const FIRST: PageRequest = PageRequest {
    after: None,
    limit: None,
};

type Place = (AccountNumber, u8, u64, TaskId);

fn places(ctx: &QueryCtx, task: &TaskRow) -> Result<Vec<Place>, Error> {
    let Some(owner) = task.owner else {
        return Ok(Vec::new());
    };
    let shelf = match task.status {
        Status::Todo | Status::Active => OWN,
        Status::Waiting => HELD,
        Status::Done => DONE,
        Status::Cancelled => return Ok(Vec::new()),
    };
    let moved = u64::MAX - task.updated.height;
    let mut places = vec![(owner, shelf, moved, task.id)];
    if let Some(asker) = task.requester.filter(|asker| *asker != owner) {
        let agents = crate::discussed::is_agent(ctx, owner)?;
        places.extend(agents.then_some((asker, AGENTS, moved, task.id)));
    }
    Ok(places)
}

pub(crate) fn shelve(ctx: &ExecCtx, before: Option<&TaskRow>, task: &TaskRow) -> Result<(), Error> {
    let now = places(ctx, task)?;
    let gone = match before {
        Some(before) => places(ctx, before)?,
        None => Vec::new(),
    };
    for place in gone.iter().filter(|place| !now.contains(place)) {
        SHELVES.remove(ctx, place);
    }
    for place in &now {
        SHELVES.insert(ctx, place);
    }
    Ok(())
}

pub(crate) fn shelve_older(ctx: &ExecCtx) -> Result<(), Error> {
    let after = match SHELVED.get(ctx)? {
        Some(None) => return Ok(()),
        Some(after) => after,
        None => None,
    };
    let listed = TASKS.range(ctx, &PageRequest { after, limit: None })?;
    for (_, task) in &listed.items {
        shelve(ctx, None, task)?;
    }
    SHELVED.put(ctx, &listed.next);
    Ok(())
}

pub(crate) fn register(ctx: &ExecCtx) {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return;
    };
    let anyone = PanelsFor {
        account: 0,
        rows: 0,
    };
    let ask = PanelsAsk::of(&Query::Panels(anyone), &Reply::Panels(Vec::new()));
    let op = notifications_contract::Op::RegisterPanels { ask };
    ctx.emit(&seat, &op, ::program::Reply::Wanted);
}

pub(crate) fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Open<Panel>>, Error> {
    for_the_seat(ctx)?;
    Ok(vec![agents(ctx, of)?.into(), own(ctx, of)?.into()])
}

fn agents(ctx: &QueryCtx, of: PanelsFor) -> Result<Panel, Error> {
    let mut rows = Vec::new();
    for task in on(ctx, of.account, AGENTS)?.0 {
        let mark = match task.status {
            Status::Todo | Status::Cancelled => PanelMark::Rests,
            Status::Active => PanelMark::Works,
            Status::Waiting => PanelMark::Waits,
            Status::Done => PanelMark::Done,
        };
        rows.push(row(ctx, &task, task.owner, mark));
    }
    rows.truncate(of.rows.into());
    Ok(Panel {
        name: "agents".into(),
        title: "Agents".into(),
        room: PanelRoom::Wide,
        count: None,
        rows,
        link: ducklink::path(&ctx.env().program, &[]),
    })
}

fn own(ctx: &QueryCtx, of: PanelsFor) -> Result<Panel, Error> {
    let awaited = AWAITED.range_of(ctx, &of.account, &FIRST)?;
    let mut due = Vec::new();
    for (_, id) in awaited.items {
        due.extend(shown(ctx, id, of.account)?);
    }
    let (open, more_open) = on(ctx, of.account, OWN)?;
    let more = more_open || awaited.next.is_some();
    add_new(&mut due, open);
    let count = match more {
        true => format!("{}+", due.len()),
        false => due.len().to_string(),
    };
    let mut tasks = due;
    let dues = tasks.len();
    add_new(&mut tasks, on(ctx, of.account, HELD)?.0);
    let helds = tasks.len();
    add_new(&mut tasks, on(ctx, of.account, DONE)?.0);
    let marked = tasks.iter().enumerate().map(|(place, task)| {
        let mark = match place {
            place if place < dues => PanelMark::Due,
            place if place < helds => PanelMark::Waits,
            _ => PanelMark::Done,
        };
        row(ctx, task, None, mark)
    });
    Ok(Panel {
        name: "own".into(),
        title: "My tasks".into(),
        room: PanelRoom::Square,
        count: Some(count),
        rows: marked.take(of.rows.into()).collect(),
        link: ducklink::path(&ctx.env().program, &[]),
    })
}

fn add_new(tasks: &mut Vec<TaskRow>, more: Vec<TaskRow>) {
    for task in more {
        if tasks.iter().all(|had| had.id != task.id) {
            tasks.push(task);
        }
    }
}

fn on(ctx: &QueryCtx, account: AccountNumber, shelf: u8) -> Result<(Vec<TaskRow>, bool), Error> {
    let page = SHELVES.range_of(ctx, &(account, shelf), &FIRST)?;
    let mut tasks = Vec::new();
    for (_, _, _, id) in page.items {
        tasks.extend(shown(ctx, id, account)?);
    }
    Ok((tasks, page.next.is_some()))
}

fn shown(ctx: &QueryCtx, id: TaskId, to: AccountNumber) -> Result<Option<TaskRow>, Error> {
    let readers = crate::kept::readers(ctx, id)?;
    match readers.is_none_or(|readers| readers.contains(&to)) {
        true => TASKS.get(ctx, &id),
        false => Ok(None),
    }
}

fn row(
    ctx: &QueryCtx,
    task: &TaskRow,
    who: Option<AccountNumber>,
    mark: PanelMark,
) -> Open<PanelRow> {
    let link = ducklink::path(&ctx.env().program, &[&task.id.to_string()]);
    Open::from(PanelRow {
        who,
        text: task.title.clone(),
        mark,
        link,
    })
}
