//! What stands for an account at a glance, as the notifications role asks it for a home screen: what
//! agents do for it, what it has to do itself, and what was finished (`finished.rs`). Each task stands
//! on the shelves of its owner and of whoever asked an agent for it, newest moved first, so a panel reads
//! a page of each and no more. And the questions that wait on its answer alone, whole, for a reader that
//! follows those all day.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::{Later, Open};
use notifier_trait::{
    Panel, PanelAbout, PanelClear, PanelMark, PanelPress, PanelRoom, PanelRow, PanelTongue,
    PanelsFor, Unanswered,
};
use sentence::say;
use store::PageRequest;
use store::progress::ProgressAsk;

use crate::sentences::PACK;
use crate::state::{AWAITED, SHELVES, TASKS, WaitRow};
use crate::{AccountNumber, Query, Reply, Status, TaskId, TaskRow};

const AGENTS: u8 = 0;
const OWN: u8 = 1;
const HELD: u8 = 2;
const DONE: u8 = 3;
const AGENTS_DONE: u8 = 4;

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
        let shelf = match shelf {
            DONE => AGENTS_DONE,
            _ => AGENTS,
        };
        let agents = crate::discussed::is_agent(ctx, owner)?;
        places.extend(agents.then_some((asker, shelf, moved, task.id)));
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

pub(crate) fn shelve_a_page(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let listed = TASKS.range(ctx, page)?;
    for (_, task) in &listed.items {
        shelve(ctx, None, task)?;
    }
    Ok(listed.next)
}

pub(crate) fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Panel>, Error> {
    let mut panels = vec![agents(ctx, of)?, own(ctx, of)?];
    panels.extend(crate::finished::panel(ctx, of)?);
    Ok(panels)
}

pub(crate) fn progress() -> ProgressAsk {
    ProgressAsk::of(Query::LinkProgress, Reply::LinkProgress)
}

fn mark(status: Status) -> PanelMark {
    match status {
        Status::Todo | Status::Cancelled => PanelMark::Rests,
        Status::Active => PanelMark::Works,
        Status::Waiting => PanelMark::Waits,
        Status::Done => PanelMark::Done,
    }
}

/// Each agent's first task before a second of any, those at work ahead of those at rest and what is done last.
fn agents(ctx: &QueryCtx, of: PanelsFor) -> Result<Panel, Error> {
    let (mut open, more_open) = on(ctx, of.account, AGENTS)?;
    open.sort_by_key(|task| task.status != Status::Active);
    let works = |task: &&TaskRow| task.status == Status::Active;
    let working = open.iter().filter(works).count();
    let stands = |task: &TaskRow| (task.owner, task.status);
    let mut first: Vec<(&TaskRow, u32)> = Vec::new();
    let mut further = Vec::new();
    for task in &open {
        match first.iter().any(|(had, _)| had.owner == task.owner) {
            true => further.push((task, 0)),
            false => {
                let same = open.iter().filter(|other| stands(other) == stands(task));
                first.push((task, same.count() as u32 - 1));
            }
        }
    }
    let done = on(ctx, of.account, AGENTS_DONE)?.0;
    let done = done.iter().map(|task| (task, 0));
    let tasks = first.into_iter().chain(further).chain(done);
    let rows = tasks.take(of.rows.into()).map(|(task, more)| {
        Open::from(PanelRow {
            who: task.owner,
            more: Later(more),
            ..row(ctx, task, mark(task.status))
        })
    });
    let (title, titles) = PanelTongue::each(&PACK, || say!(agents));
    Ok(Panel {
        name: "agents".into(),
        title,
        room: PanelRoom::Wide,
        count: Some(counted(working, more_open)),
        rows: rows.collect(),
        link: ducklink::path(&ctx.env().program, &[]),
        titles: Later(titles),
        about: Later(Some(PanelAbout::Work)),
        progress: Later(Some(progress())),
        drawn: Later(Vec::new()),
    })
}

pub(crate) fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
    let awaited = AWAITED.scan(ctx, AWAITED.prefix_of(&of.account))?;
    let asked = asked(ctx, of.account, awaited)?;
    let reader = reader(ctx, of.account, &asked);
    let mut rows = Vec::new();
    for (task, wait) in asked.iter().take(of.rows.into()) {
        let row = asking(
            ctx,
            task,
            wait,
            of.account,
            reader.as_deref(),
            List::Questions,
        )?;
        let link = match crate::heard::is_its_own_talk(ctx, task.id, &wait.link)? {
            true => asked_at(wait),
            false => row.link.clone(),
        };
        rows.push(PanelRow { link, ..row });
    }
    Ok(rows)
}

/// What the tasks that await an account wait on it for, the newest first.
fn asked(
    ctx: &QueryCtx,
    account: AccountNumber,
    awaited: Vec<(AccountNumber, TaskId)>,
) -> Result<Vec<(TaskRow, WaitRow)>, Error> {
    let mut asked = Vec::new();
    for (_, id) in awaited {
        let Some(task) = shown(ctx, id, account)? else {
            continue;
        };
        let waits = crate::waits::asking(ctx, id, account)?.into_iter();
        asked.extend(waits.map(|wait| (task.clone(), wait)));
    }
    asked.sort_by_key(|(_, wait)| Reverse(wait.at.height));
    Ok(asked)
}

fn reader(ctx: &QueryCtx, account: AccountNumber, asked: &[(TaskRow, WaitRow)]) -> Option<String> {
    asked.first()?;
    Some(identity_role::known(ctx, account).ok()??.called())
}

enum List {
    Own,
    Questions,
}

fn asking(
    ctx: &QueryCtx,
    task: &TaskRow,
    wait: &WaitRow,
    account: AccountNumber,
    reader: Option<&str>,
    list: List,
) -> Result<PanelRow, Error> {
    let clear = crate::Op::Clear {
        task: task.id,
        link: wait.link.clone(),
        account,
        asked: wait.at.height,
    };
    let clears = PanelClear {
        leaves_it: Unanswered::Cleared,
        op: abi::encode(&clear),
    };
    let mut row = row(ctx, task, PanelMark::Due);
    row.who = Some(wait.at.by);
    row.at = Later(Some(wait.at.time));
    row.clears = Later(Some(clears));
    let Some(words) = crate::said::words(ctx, task.id, &wait.link, account) else {
        return Ok(row);
    };
    if words.author == Some(account) {
        row.mark = PanelMark::Waits;
        return Ok(row);
    }
    let lines: Vec<_> = crate::question_lines(words.lines, reader).collect();
    let Some((question, rest)) = lines.split_first() else {
        return Ok(row);
    };
    row.who = words.author.or(row.who);
    match list {
        List::Own => row.line = Later(lines.join(" ")),
        List::Questions => {
            let mut context = row.text;
            for paragraph in rest {
                context.push_str("\n\n");
                context.push_str(paragraph);
            }
            row.text = question.clone();
            row.line = Later(context);
        }
    }
    row.press = Later(press(ctx, task.id, wait)?);
    Ok(row)
}

fn asked_at(wait: &WaitRow) -> Option<String> {
    let link = ducklink::Link::parse(&wait.link).ok()?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    ducklink::path(&link.program, &tail)
}

fn own(ctx: &QueryCtx, of: PanelsFor) -> Result<Panel, Error> {
    let awaited = AWAITED.range_of(ctx, &of.account, &FIRST)?;
    let asked = asked(ctx, of.account, awaited.items)?;
    let asking_it: BTreeSet<TaskId> = asked.iter().map(|(task, _)| task.id).collect();
    let mut others = Vec::new();
    let mut due = asked.len();
    let mut more = awaited.next.is_some();
    let shelves = [
        (OWN, PanelMark::Due),
        (HELD, PanelMark::Waits),
        (DONE, PanelMark::Done),
    ];
    for (shelf, mark) in shelves {
        let (mut tasks, goes_on) = on(ctx, of.account, shelf)?;
        tasks.retain(|task| !asking_it.contains(&task.id));
        if shelf == OWN {
            due += tasks.len();
            more |= goes_on;
        }
        others.extend(tasks.into_iter().map(|task| (task, mark)));
    }
    let count = counted(due, more);
    let reader = reader(ctx, of.account, &asked);
    let asked = asked
        .iter()
        .map(|(task, wait)| asking(ctx, task, wait, of.account, reader.as_deref(), List::Own));
    let others = others.iter().map(|(task, mark)| Ok(row(ctx, task, *mark)));
    let rows = asked.chain(others).take(of.rows.into());
    let rows = rows.map(|row| row.map(Open::from));
    let rows = rows.collect::<Result<Vec<_>, Error>>()?;
    let (title, titles) = PanelTongue::each(&PACK, || say!(my_tasks));
    Ok(Panel {
        name: "own".into(),
        title,
        room: PanelRoom::Square,
        count: Some(count),
        rows,
        link: ducklink::path(&ctx.env().program, &[]),
        titles: Later(titles),
        about: Later(Some(PanelAbout::Asks)),
        progress: Later(Some(progress())),
        drawn: Later(Vec::new()),
    })
}

fn counted(seen: usize, more: bool) -> String {
    match more {
        true => format!("{seen}+"),
        false => seen.to_string(),
    }
}

/// The answer recommended, where one press can give it: an answer in parts is ticked first and one nobody can take
/// back is slid, on the card that asks.
fn press(ctx: &QueryCtx, task: TaskId, wait: &WaitRow) -> Result<Option<PanelPress>, Error> {
    let recommended = crate::recommended::answerable_here(ctx, task, &wait.link)?;
    let at_once = recommended.filter(|answer| answer.can_be_undone && answer.parts.is_empty());
    Ok(at_once.map(|recommended| PanelPress {
        says: recommended.answer.clone(),
        op: abi::encode(&crate::Op::Answer {
            task,
            link: wait.link.clone(),
            recommended,
            takes: Vec::new(),
        }),
    }))
}

fn on(ctx: &QueryCtx, account: AccountNumber, shelf: u8) -> Result<(Vec<TaskRow>, bool), Error> {
    let page = SHELVES.range_of(ctx, &(account, shelf), &FIRST)?;
    let mut tasks = Vec::new();
    for (_, _, _, id) in page.items {
        tasks.extend(shown(ctx, id, account)?);
    }
    Ok((tasks, page.next.is_some()))
}

pub(crate) fn shown(
    ctx: &QueryCtx,
    id: TaskId,
    to: AccountNumber,
) -> Result<Option<TaskRow>, Error> {
    let readers = crate::kept::readers(ctx, id)?;
    match readers.is_none_or(|readers| readers.contains(&to)) {
        true => TASKS.get(ctx, &id),
        false => Ok(None),
    }
}

pub(crate) fn row(ctx: &QueryCtx, task: &TaskRow, mark: PanelMark) -> PanelRow {
    PanelRow {
        who: None,
        text: task.title.clone(),
        mark,
        link: ducklink::path(&ctx.env().program, &[&task.id.to_string()]),
        line: Later(task.now.clone()),
        at: Later(Some(task.updated.time)),
        more: Later(0),
        press: Later(None),
        clears: Later(None),
    }
}
