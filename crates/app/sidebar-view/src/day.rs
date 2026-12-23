//! The day's close: what finished today, what waits on the reader's own answer and which agents
//! carry on, read from the programs that keep them. The line under Desk says it short; the card a
//! press opens says it in full. Nothing opens it but that press.
mod card;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use identity_contract::{Account, Being};
use task_contract::{PageRequest, Status, TaskId, TaskRow, Wait, WaitState};
use view::Running;
use view::methods::{ChainStatus, HostVisible};
use view::prelude::*;

use crate::Sidebar;

const DAY_MS: u64 = 86_400_000;
pub(crate) const TITLE: &str = "Before you go";
const LINE: &str = "desk-day";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Today {
    now: u64,
    finished: Vec<(TaskId, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Waiting {
    Approval(Request),
    Reply(Awaited),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Request {
    n: u64,
    why: String,
    asker: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Awaited {
    task: TaskId,
    title: String,
    owner: Option<String>,
    link: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Carrying {
    who: Account,
    task: TaskId,
    title: String,
    moved: u64,
    more: usize,
}

#[derive(Default)]
pub(crate) struct Day {
    task: Running,
    approvals: Running,
    today: Reread<Today>,
    waiting: Reread<Vec<Waiting>>,
    carrying: Reread<Vec<Carrying>>,
    open: bool,
    all_finished: bool,
    chosen: BTreeMap<u64, bool>,
    line: Bounds<Pixels>,
    nods: design::Nods,
}

impl Day {
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    fn stands(&self) -> bool {
        self.waiting.ready().is_some() | self.waiting.failed().is_some()
    }

    fn caption(&self) -> Option<String> {
        let finished = as_it_is(&self.today).map_or(0, |today| today.finished.len());
        let finished = (finished > 0).then(|| format!("{finished} finished"));
        let waiting = as_it_is(&self.waiting).map(Vec::len);
        match (finished, waiting) {
            (Some(finished), Some(0)) => {
                Some(format!("{finished} · no replies or approvals needed"))
            }
            (Some(finished), Some(waiting)) => {
                Some(format!("{finished} · {waiting} waiting for you"))
            }
            (Some(finished), None) => Some(finished),
            (None, Some(0)) => Some("No replies or approvals needed".to_owned()),
            (None, Some(waiting)) => Some(format!("{waiting} waiting for you")),
            (None, None) => None,
        }
    }

    fn shows_request(&self, n: u64) -> bool {
        let first =
            (self.waiting.ready().into_iter().flatten()).find_map(|waiting| match waiting {
                Waiting::Approval(request) => Some(request.n),
                Waiting::Reply(_) => None,
            });
        let chosen = self.chosen.get(&n).copied();
        chosen.unwrap_or(first == Some(n))
    }
}

impl Sidebar {
    pub(crate) fn follow_day(&mut self, cx: &mut Context<Self>) {
        cx.follow_running(
            self,
            task_contract::PROGRAM,
            |view| &mut view.day.task,
            Self::read_day,
        );
        cx.follow_running(
            self,
            approvals_contract::PROGRAM,
            |view| &mut view.day.approvals,
            Self::read_day,
        );
        cx.follow::<HostVisible>((), |view, visible, cx| match visible {
            Ok(true) => view.read_day(cx),
            Ok(false) => {}
            Err(refused) => cx.log_refused("whether the window shows", &refused),
        })
        .detach();
    }

    pub(crate) fn day_seated(&mut self, cx: &mut Context<Self>) {
        self.day.today = Reread::default();
        self.day.waiting = Reread::default();
        self.fold_day();
        self.read_day(cx);
    }

    fn read_day(&mut self, cx: &mut Context<Self>) {
        if self.day_reader().is_none() {
            self.fold_day();
            cx.notify();
        }
        self.read_today(cx);
        self.read_waiting(cx);
        self.read_carrying(cx);
    }

    fn day_reader(&self) -> Option<u64> {
        let runs = self.day.task.runs() | self.day.approvals.runs();
        self.account.filter(|_| runs)
    }

    fn read_today(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.day_reader() else {
            self.day.today = Reread::default();
            return;
        };
        let tasks = self.day.task.runs();
        cx.reread_then(
            self,
            |view| &mut view.day.today,
            |_, reading| today(reading.host(), account, tasks),
            Self::read_today,
            |view, cx| log(&view.day.today, "what finished today", cx),
        );
    }

    fn read_waiting(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.day_reader() else {
            self.day.waiting = Reread::default();
            return;
        };
        let (tasks, approvals) = (self.day.task.runs(), self.day.approvals.runs());
        cx.reread_then(
            self,
            |view| &mut view.day.waiting,
            |_, reading| waiting(reading.host(), account, tasks, approvals),
            Self::read_waiting,
            |view, cx| log(&view.day.waiting, "what waits for the reader", cx),
        );
    }

    fn read_carrying(&mut self, cx: &mut Context<Self>) {
        let reads = self.day.open & self.day.task.runs();
        let Some(account) = self.account.filter(|_| reads) else {
            self.day.carrying = Reread::default();
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.day.carrying,
            |_, reading| carrying(reading.host(), account),
            Self::read_carrying,
            |view, cx| log(&view.day.carrying, "what agents carry on with", cx),
        );
    }

    fn open_day(&mut self, cx: &mut Context<Self>) {
        self.close_preview(cx);
        self.menu = None;
        self.day.open = true;
        self.read_day(cx);
        cx.notify();
    }

    pub(crate) fn fold_day(&mut self) {
        self.day.open = false;
        self.day.all_finished = false;
        self.day.chosen.clear();
        self.day.carrying = Reread::default();
    }

    pub(crate) fn close_day(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fold_day();
        window.focus(LINE);
        cx.notify();
    }

    fn call_it_a_day(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.day.nods.give();
        self.close_day(window, cx);
    }

    fn leave_day_for(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        self.fold_day();
        self.open(link, cx);
        cx.notify();
    }

    fn toggle_request(&mut self, n: u64, cx: &mut Context<Self>) {
        let shows = self.day.shows_request(n);
        self.day.chosen.insert(n, !shows);
        cx.notify();
    }

    fn show_all_finished(&mut self, cx: &mut Context<Self>) {
        self.day.all_finished = true;
        cx.notify();
    }
}

fn refusal<T>(read: &Reread<T>) -> Option<&Error> {
    read.failed().or(read.refused())
}

fn as_it_is<T>(read: &Reread<T>) -> Option<&T> {
    match refusal(read) {
        Some(_) => None,
        None => read.ready(),
    }
}

fn log<T>(read: &Reread<T>, what: &str, cx: &mut Context<Sidebar>) {
    if let Some(refused) = refusal(read) {
        cx.log_refused(what, refused);
    }
}

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest { after, limit: None }
}

fn midnight(now: u64) -> u64 {
    now - design::local(now) % DAY_MS
}

async fn today(host: Host, account: u64, tasks: bool) -> Result<Today, Error> {
    let now = host.ask::<ChainStatus>(()).await?.time;
    let since = midnight(now);
    let rows: Vec<TaskRow> = match tasks {
        true => {
            host.query_all(|after| task_contract::ask::Finished {
                account,
                since,
                page: page(after),
            })
            .await?
        }
        false => Vec::new(),
    };
    let finished = (rows.into_iter())
        .filter(|task| task.status == Status::Done)
        .map(|task| (task.id, task.title))
        .collect();
    Ok(Today { now, finished })
}

async fn waiting(
    host: Host,
    account: u64,
    tasks: bool,
    approvals: bool,
) -> Result<Vec<Waiting>, Error> {
    let requests = match approvals {
        true => {
            host.query_all(|after| approvals_contract::ask::Waiting {
                signer: account,
                page: page(after),
            })
            .await?
        }
        false => Vec::new(),
    };
    let awaited = match tasks {
        true => {
            host.query_all(|after| task_contract::ask::AwaitedBy {
                account,
                page: page(after),
            })
            .await?
        }
        false => Vec::new(),
    };
    let ids: Vec<TaskId> = awaited.iter().map(|task| task.id).collect();
    let waits: BTreeMap<TaskId, Wait> = match ids.is_empty() {
        true => BTreeMap::new(),
        false => (host.query_all(|after| task_contract::ask::Waits {
            tasks: ids.clone(),
            page: page(after),
        }))
        .await?
        .into_iter()
        .collect(),
    };
    let askers = requests.iter().map(|request| request.asker);
    let owners = awaited.iter().filter_map(|task| task.owner);
    let people = people(&host, askers.chain(owners)).await?;
    let listed: BTreeSet<u64> = requests.iter().map(|request| request.n).collect();
    let approvals = requests.into_iter().map(|request| {
        Waiting::Approval(Request {
            n: request.n,
            why: request.why,
            asker: named(&people, request.asker),
        })
    });
    let replies = awaited.into_iter().filter_map(|task| {
        let wait = waits.get(&task.id)?;
        let stands = wait.state == WaitState::Waiting;
        let is_listed = request_of(&wait.link).is_some_and(|n| listed.contains(&n));
        (stands & !is_listed).then(|| {
            Waiting::Reply(Awaited {
                task: task.id,
                title: task.title,
                owner: task.owner.map(|owner| named(&people, owner)),
                link: wait.link.clone(),
            })
        })
    });
    Ok(approvals.chain(replies).collect())
}

fn request_of(link: &str) -> Option<u64> {
    let link = ducklink::Link::parse(link).ok()?;
    match (link.program.as_str(), link.tail.as_slice()) {
        (approvals_contract::PROGRAM, [n]) => ducklink::number(n),
        _ => None,
    }
}

async fn carrying(host: Host, account: u64) -> Result<Vec<Carrying>, Error> {
    let rows = host
        .query_all(|after| task_contract::ask::Involved {
            account,
            page: page(after),
        })
        .await?;
    let mut held: BTreeMap<u64, Vec<TaskRow>> = BTreeMap::new();
    for task in rows
        .into_iter()
        .filter(|task| task.status == Status::Active)
    {
        if let Some(owner) = task.owner {
            held.entry(owner).or_default().push(task);
        }
    }
    let people = people(&host, held.keys().copied()).await?;
    let agent = |owner: u64| {
        let account = people.get(&owner)?;
        matches!(account.being(), Some(Being::Agent { .. })).then(|| account.clone())
    };
    let mut carrying: Vec<Carrying> = (held.into_iter())
        .filter_map(|(owner, tasks)| {
            let who = agent(owner)?;
            let more = tasks.len() - 1;
            let last = tasks.into_iter().max_by_key(|task| task.updated.time)?;
            Some(Carrying {
                who,
                task: last.id,
                title: last.title,
                moved: last.updated.time,
                more,
            })
        })
        .collect();
    carrying.sort_by_key(|carrying| Reverse(carrying.moved));
    Ok(carrying)
}

async fn people(
    host: &Host,
    accounts: impl IntoIterator<Item = u64>,
) -> Result<BTreeMap<u64, Account>, Error> {
    let numbers: BTreeSet<u64> = accounts.into_iter().collect();
    let asks =
        (numbers.into_iter()).map(|number| host.query(identity_contract::ask::Get { number }));
    let found = futures::future::try_join_all(asks).await?;
    Ok((found.into_iter().flatten())
        .map(|account| (account.number, account))
        .collect())
}

fn named(people: &BTreeMap<u64, Account>, account: u64) -> String {
    (people.get(&account)).map_or_else(
        || format!("Account {account}"),
        |found| found.card.name.clone(),
    )
}
