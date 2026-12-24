//! Tidy: Desk's unstarred rows asked, in a new quickchat, of the agent the person picked; that
//! agent's first message there ends the ask, and what it said (its desk-tidy block applied as Desk's
//! own remove and one group edit with Undo, or why not) is kept for every device.
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Block, MsgRow, Principal, Resource};
use files_sealed::settings::{self, Field, Kind, Shared, Value, Write};
use quickchat_ask::{Asked, Question};
use serde::{Deserialize, Serialize};
use view::methods::HostRandom;
use view::prelude::*;
use view::{Running, Task};

use crate::Sidebar;
use crate::groups::group_name;
use crate::menu::Target;
use crate::model::{OPEN, OpenItem, Rows, Writes};
use crate::sharing::ROW;
use notifications_contract::Filed;

pub(crate) const TIDIER: &str = "desk/tidier";
pub(crate) const TIDYING: &str = "desk/tidying";
pub(crate) const TIDIED: &str = "desk/tidied";
const ANSWER: &str = "desk-tidy";

pub(crate) fn fields() -> [Field; 3] {
    [
        settings::field(TIDIER, Kind::Number),
        settings::field(TIDYING, Kind::Text).joins_with(ROW),
        settings::field(TIDIED, Kind::Text).joins_with(ROW),
    ]
}

/// A tidy asked and not yet applied or stopped: its ask's message id, agent, quickchat and rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tidying {
    pub(crate) ask: String,
    pub(crate) agent: u64,
    pub(crate) quickchat: Option<u64>,
    pub(crate) sent: Vec<String>,
}

impl Tidying {
    pub(crate) fn kept(shared: &Shared) -> Option<Self> {
        Self::read(&shared.value::<String>(TIDYING)?)
    }

    pub(crate) fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub(crate) fn value(&self) -> Value {
        encoded(self)
    }
}

fn encoded(record: &impl Serialize) -> Value {
    serde_json::to_string(record)
        .ok()
        .map(|text| settings::encode(&text))
}

/// How the last ask was answered, kept for every device until the next ask or Undo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tidied {
    pub(crate) agent: u64,
    #[serde(default)]
    pub(crate) quickchat: Option<u64>,
    pub(crate) end: End,
}

impl Tidied {
    pub(crate) fn kept(shared: &Shared) -> Option<Self> {
        Self::read(&shared.value::<String>(TIDIED)?)
    }

    pub(crate) fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub(crate) fn value(&self) -> Value {
        encoded(self)
    }
}

/// One way an agent's answer ends an ask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum End {
    /// The agent's tidy, applied, with what Undo writes back.
    Applied(Undo),
    /// The agent's desk-tidy block did not read, with why.
    Unread(String),
    /// The agent answered without a desk-tidy block, as its first sentence.
    Said(String),
}

/// An agent's tidy: the rows to take off Desk and, if it names groups, every sent row's group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Answer {
    #[serde(default)]
    pub(crate) groups: Option<Vec<Group>>,
    #[serde(default)]
    pub(crate) remove: Vec<usize>,
}

/// One group of an answer: its name and the request's row numbers in it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Group {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) rows: Vec<usize>,
}

impl Group {
    fn name(&self) -> Option<&str> {
        group_name(&self.name)
    }
}

/// What the agent's first message in the quickchat says to Tidy; each of them ends the ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// The answer its desk-tidy block holds.
    Tidy(Answer),
    /// A desk-tidy block that does not read as an answer, with why.
    Unread(String),
    /// Words with no desk-tidy block, as their first sentence.
    Said(String),
}

pub(crate) fn heard(row: &MsgRow, agent: u64) -> Option<Heard> {
    let by_the_agent = row.author == Principal::Account(agent);
    let standing = by_the_agent & !row.deleted;
    if !standing {
        return None;
    }
    let block = row.blocks.iter().find_map(|block| match block {
        Block::Code {
            lang: Some(lang),
            text,
        } if lang == ANSWER => Some(text),
        _ => None,
    });
    let heard = match block.map(|text| serde_json::from_str::<Answer>(text)) {
        Some(Ok(answer)) => Heard::Tidy(answer),
        Some(Err(unread)) => Heard::Unread(unread.to_string()),
        None => Heard::Said(first_sentence(&row.text)),
    };
    Some(heard)
}

fn first_sentence(text: &str) -> String {
    let text = text.trim();
    let ends = text
        .char_indices()
        .find(|(_, mark)| matches!(mark, '.' | '?' | '!' | '\n'))
        .map_or(text.len(), |(at, mark)| at + mark.len_utf8());
    text[..ends].trim().to_owned()
}

pub(crate) fn request(rows: &[(String, Option<String>)]) -> String {
    let mut text = String::from(
        "Tidy my Desk. These are its unstarred rows, numbered, each by its item's link and the \
         group it is in now, if any. Read each item from its link, then answer in one message: a \
         sentence or two on why and one code block whose language is `desk-tidy`, holding JSON: \
         `remove`, the numbers of the rows to take off Desk (a finished task, a merged or closed \
         change, an archived room and the like), and `groups`, the rows that stay sorted into \
         groups by what they are about, each a one-line `name` and its `rows`. `groups` is the \
         whole new grouping: a listed row in no group and not removed leaves its group. Desk \
         keeps each row where it sits, and starred rows are not listed and stay as they are. \
         Your first message here is the answer: without that block, Desk stays as it is.\n\n\
         ```desk-tidy\n{\"groups\": [{\"name\": \"Release\", \"rows\": [1, 4]}], \"remove\": [3]}\n```\n",
    );
    for (at, (link, group)) in rows.iter().enumerate() {
        text.push_str(&format!("\n{}. {link}", at + 1));
        if let Some(group) = group {
            text.push_str(&format!(" (group: {group})"));
        }
    }
    text
}

fn item_of(key: &str) -> Option<(String, String)> {
    let (program, item) = key.strip_prefix(OPEN)?.split_once('.')?;
    Some((unhex(program)?, unhex(item)?))
}

fn unhex(hex: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Rows {
    pub(crate) fn unstarred(&self) -> Vec<(&String, &OpenItem)> {
        (self.shown().into_iter())
            .filter(|(_, item)| !item.favourite)
            .collect()
    }

    pub(crate) fn tidied(&self, sent: &[String], answer: &Answer) -> Writes {
        let standing = |number: &usize| {
            let key = sent.get(number.checked_sub(1)?)?;
            let unstarred = self.open.get(key).is_some_and(|row| !row.favourite);
            unstarred.then_some(key)
        };
        let removed: BTreeSet<&String> = answer.remove.iter().filter_map(&standing).collect();
        let mut writes = Writes {
            dropped: removed.iter().map(|key| (*key).clone()).collect(),
            ..Writes::default()
        };
        let Some(groups) = &answer.groups else {
            return writes;
        };
        let mut grouped: BTreeMap<&String, &str> = BTreeMap::new();
        for group in groups {
            let Some(name) = group.name() else {
                continue;
            };
            for key in group.rows.iter().filter_map(&standing) {
                grouped.entry(key).or_insert(name);
            }
        }
        let regrouped = (1..=sent.len()).filter_map(|number| standing(&number));
        for key in regrouped.filter(|key| !removed.contains(key)) {
            let row = &self.open[key.as_str()];
            let group = grouped.get(key).map(|name| (*name).to_owned());
            if row.group != group {
                writes.open.push((
                    key.clone(),
                    OpenItem {
                        group,
                        ..row.clone()
                    },
                ));
            }
        }
        writes
    }
}

/// Desk's rows by key, each as its place, star and group: what a tidy left and Undo checks.
type Standings = BTreeMap<String, (u64, bool, Option<String>)>;

fn standings(rows: &Rows) -> Standings {
    (rows.open.iter())
        .map(|(key, row)| (key.clone(), (row.place, row.favourite, row.group.clone())))
        .collect()
}

/// A tidy applied: the rows it took off, those it changed as they were, and Desk as it left it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Undo {
    pub(crate) removed: usize,
    before: Vec<(String, OpenItem)>,
    left: Standings,
}

impl Undo {
    pub(crate) fn of(rows: &Rows, writes: &Writes) -> Self {
        let touched = (writes.dropped.iter()).chain(writes.open.iter().map(|(key, _)| key));
        let before = touched
            .filter_map(|key| Some((key.clone(), rows.open.get(key)?.clone())))
            .collect();
        let mut left = standings(rows);
        for key in &writes.dropped {
            left.remove(key);
        }
        for (key, row) in &writes.open {
            left.insert(key.clone(), (row.place, row.favourite, row.group.clone()));
        }
        Self {
            removed: writes.dropped.len(),
            before,
            left,
        }
    }

    pub(crate) fn stands(&self, rows: &Rows) -> bool {
        standings(rows) == self.left
    }

    pub(crate) fn writes(&self) -> Writes {
        Writes {
            open: self.before.clone(),
            ..Writes::default()
        }
    }
}

async fn read_answer(
    host: Host,
    resource: Resource,
    account: u64,
    agent: u64,
) -> Result<Option<Heard>, Error> {
    let mut next = 0;
    loop {
        let rows = host
            .query(conversations_contract::ask::MessagesAround {
                resource: resource.clone(),
                seq: next,
                viewer: vec![Principal::Account(account)],
                page: conversations_contract::PageRequest {
                    after: None,
                    limit: None,
                },
            })
            .await?;
        let ahead: Vec<MsgRow> = (rows.into_iter()).filter(|row| row.seq >= next).collect();
        let Some(last) = ahead.last().map(|row| row.seq) else {
            return Ok(None);
        };
        if let Some(answer) = ahead.iter().find_map(|row| heard(row, agent)) {
            return Ok(Some(answer));
        }
        next = last + 1;
    }
}

/// What the ask waits on: its quickchat, then its agent's answer there.
#[derive(PartialEq, Eq)]
struct Awaited {
    ask: String,
    quickchat: Option<u64>,
    account: u64,
}

/// What Tidy holds in this sidebar beside the shared record.
#[derive(Default)]
pub(crate) struct Tidy {
    pub(crate) quickchat: Running,
    pub(crate) refused: Option<(u64, String)>,
    agents: Option<Vec<harness_contract::AskableAgent>>,
    pub(crate) agents_refused: Option<String>,
    reading_agents: Option<Task<()>>,
    asking: Option<Task<()>>,
    reading: Option<(Awaited, Task<()>)>,
    pub(crate) in_doubt: bool,
}

impl Sidebar {
    pub(crate) fn follow_quickchat(&mut self, cx: &mut Context<Self>) {
        cx.follow_running(
            self,
            quickchat_contract::PROGRAM,
            |view| &mut view.tidy.quickchat,
            |_, _| {},
        );
    }

    pub(crate) fn tidier(&self) -> Option<u64> {
        self.shared.value::<u64>(TIDIER)
    }

    pub(crate) fn tidying(&self) -> Option<Tidying> {
        Tidying::kept(&self.shared)
    }

    pub(crate) fn tidied(&self) -> Option<Tidied> {
        Tidied::kept(&self.shared)
    }

    pub(crate) fn tidy_holds(&self, filed: &Filed) -> bool {
        let asked_in = self.tidying().and_then(|tidying| tidying.quickchat);
        let held = asked_in.or_else(|| self.tidied().and_then(|tidied| tidied.quickchat));
        held.is_some_and(|quickchat| {
            let key = (self.desk.rows).key(quickchat_contract::PROGRAM, &quickchat.to_string());
            self.desk.rows.key(&filed.program, &filed.item) == key
        })
    }

    pub(crate) fn undoable(&self) -> Option<Undo> {
        match self.tidied()?.end {
            End::Applied(undo) if undo.stands(&self.desk.rows) => Some(undo),
            End::Applied(_) | End::Unread(_) | End::Said(_) => None,
        }
    }

    pub(crate) fn agent_name(&self, agent: u64) -> String {
        let name = self.accounts.faces().name(agent);
        name.map_or_else(|| format!("Agent {agent}"), str::to_owned)
    }

    pub(crate) fn tidiers(&self) -> &[harness_contract::AskableAgent] {
        self.tidy.agents.as_deref().unwrap_or_default()
    }

    pub(crate) fn waits_for_its_tidiers(&self) -> bool {
        let none_read = self.tidy.agents.is_none() & self.tidy.agents_refused.is_none();
        self.tidy.reading_agents.is_some() | (none_read & self.whose.account().is_some())
    }

    pub(crate) fn tidies(&self) -> bool {
        (self.desk.rows.clears() | self.tidying().is_some()) & self.tidy.quickchat.runs()
    }

    pub(crate) fn tidy_word(&self) -> &'static str {
        match self.tidying() {
            Some(_) => "Tidying…",
            None => "Tidy",
        }
    }

    pub(crate) fn tidy_says(&self) -> Option<(String, bool)> {
        let undoable = self.undoable().is_some();
        let stands = self.tidy.quickchat.runs() | undoable;
        if !stands {
            return None;
        }
        let says = match (self.tidying(), self.tidied(), &self.tidy.refused) {
            (Some(tidying), _, _) => {
                let agent = self.agent_name(tidying.agent);
                let words = match self.tidy.in_doubt {
                    true => format!("{agent}: not yet known whether the ask went through"),
                    false => format!("{agent} is tidying in quickchat"),
                };
                (words, false)
            }
            (None, Some(tidied), _) => {
                let agent = self.agent_name(tidied.agent);
                match tidied.end {
                    End::Applied(undo) => {
                        let removed = undo.removed;
                        match undoable {
                            true => (format!("Tidied by {agent} · {removed} removed"), true),
                            false => return None,
                        }
                    }
                    End::Unread(why) => (format!("{agent}'s tidy did not read: {why}"), false),
                    End::Said(words) => (format!("{agent} did not tidy: {words}"), false),
                }
            }
            (None, None, Some((agent, why))) => {
                let agent = self.agent_name(*agent);
                (format!("{agent} was not asked: {why}"), false)
            }
            (None, None, None) => return None,
        };
        Some(says)
    }

    pub(crate) fn press_tidy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tidying().is_some() {
            return self.keep_tidying(None, cx);
        }
        match self.tidier() {
            Some(agent) => self.start_tidying(agent, cx),
            None => self.pick_tidier(true, window, cx),
        }
    }

    pub(crate) fn pick_tidier(
        &mut self,
        then_tidy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_tidiers(cx);
        self.open_menu(Target::Tidier { then_tidy }, None, window, cx);
    }

    pub(crate) fn tidier_picked(&mut self, at: usize, then_tidy: bool, cx: &mut Context<Self>) {
        let Some(agent) = self.tidiers().get(at).map(|picked| picked.agent) else {
            return;
        };
        self.edit_tidy(
            vec![(TIDIER.to_owned(), Some(settings::encode(&agent)))],
            cx,
        );
        if then_tidy {
            self.start_tidying(agent, cx);
        }
    }

    pub(crate) fn undo_tidy(&mut self, cx: &mut Context<Self>) {
        if let Some(undo) = self.undoable() {
            self.write_with(undo.writes(), vec![(TIDIED.to_owned(), None)], cx);
        }
    }

    pub(crate) fn tidy_shared(&mut self) {
        let tidying = self.tidying().is_some();
        if tidying | self.tidied().is_some() {
            self.tidy.refused = None;
        }
        if !tidying {
            self.tidy.reading = None;
            self.tidy.in_doubt = false;
        }
    }

    pub(crate) fn read_tidiers_shown(&mut self, cx: &mut Context<Self>) {
        let shows =
            (self.over.menu()).is_some_and(|menu| matches!(menu.target, Target::Tidier { .. }));
        let is_out = self.tidy.reading_agents.is_some();
        if shows & !is_out & self.waits_for_its_tidiers() {
            self.read_tidiers(cx);
        }
    }

    pub(crate) fn read_tidiers(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        let host = cx.host();
        let read = async move {
            let mut agents = Vec::new();
            let mut after = None;
            loop {
                let page = harness_contract::PageRequest { after, limit: None };
                let read = host
                    .query(harness_contract::ask::Askable { account, page })
                    .await?;
                agents.extend(read.items);
                match read.next {
                    Some(next) => after = Some(next),
                    None => return Ok::<_, Error>(agents),
                }
            }
        };
        self.tidy.reading_agents = Some(cx.land(read, |view, read, cx| {
            view.tidy.reading_agents = None;
            view.tidy.agents_refused = None;
            match read {
                Ok(agents) => view.tidy.agents = Some(agents),
                Err(refusal) => {
                    cx.log_refused("the agents that may tidy Desk", &refusal);
                    view.tidy.agents_refused = Some(design::sentence(&refusal));
                }
            }
            cx.notify();
        }));
    }

    fn start_tidying(&mut self, agent: u64, cx: &mut Context<Self>) {
        let asking = self.tidy.asking.is_some();
        if asking {
            return;
        }
        let sent: Vec<String> = (self.desk.rows.unstarred().into_iter())
            .map(|(key, _)| key.clone())
            .collect();
        if sent.is_empty() {
            return;
        }
        let random = cx.host().ask::<HostRandom>(16);
        self.tidy.asking = Some(cx.land(random, move |view, random, cx| {
            view.tidy.asking = None;
            match random {
                Ok(bytes) => {
                    let ask = format!("tidy-{}", hex(&bytes));
                    let tidying = Tidying {
                        ask,
                        agent,
                        quickchat: None,
                        sent,
                    };
                    view.ask_tidy(tidying.clone(), cx);
                    view.keep_tidying(Some(&tidying), cx);
                }
                Err(refused) => view.refuse_tidy(agent, design::sentence(&refused), cx),
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn tidy_asked_in(
        &mut self,
        ask: &str,
        opened: Result<Option<u64>, Error>,
        cx: &mut Context<Self>,
    ) {
        match opened {
            Ok(Some(quickchat)) => self.tidy_opened(ask, quickchat, cx),
            Ok(None) => {}
            Err(refusal) => cx.log_refused("finding Tidy's ask", &refusal),
        }
    }

    fn tidy_opened(&mut self, ask: &str, quickchat: u64, cx: &mut Context<Self>) {
        let Some(mut tidying) = self.tidying() else {
            return;
        };
        let still_this_ask = tidying.ask == ask;
        if !still_this_ask {
            return;
        }
        self.tidy.in_doubt = false;
        tidying.quickchat = Some(quickchat);
        self.keep_tidying(Some(&tidying), cx);
        cx.notify();
    }

    fn ask_tidy(&mut self, tidying: Tidying, cx: &mut Context<Self>) {
        let rows: Vec<(String, Option<String>)> = (tidying.sent.iter())
            .map(|key| {
                let link =
                    item_of(key).and_then(|(program, item)| self.listed_link(&program, &item));
                let group = (self.desk.rows.open.get(key)).and_then(|row| row.group.clone());
                (link.unwrap_or_default(), group)
            })
            .collect();
        let question = Question {
            message_id: tidying.ask,
            agent: tidying.agent,
            text: request(&rows),
        };
        let ask = question.message_id.clone();
        let host = cx.host();
        self.tidy.asking = Some(cx.land(
            async move { Ok::<_, Error>(quickchat_ask::send(host, &question).await) },
            move |view, asked, cx| view.tidy_asked(&ask, asked, cx),
        ));
    }

    fn tidy_asked(&mut self, ask: &str, asked: Result<Asked, Error>, cx: &mut Context<Self>) {
        self.tidy.asking = None;
        let Some(tidying) = self.tidying() else {
            return;
        };
        let still_this_ask = tidying.ask == ask;
        if !still_this_ask {
            return;
        }
        match asked.unwrap_or_else(|refused| Asked::Refused(design::sentence(&refused))) {
            Asked::Opened(quickchat) => self.tidy_opened(ask, quickchat, cx),
            Asked::InDoubt => self.tidy.in_doubt = true,
            Asked::Refused(why) => self.refuse_tidy(tidying.agent, why, cx),
        }
        cx.notify();
    }

    pub(crate) fn read_tidy(&mut self, cx: &mut Context<Self>) {
        let Some((tidying, account)) = self.tidying().zip(self.reader.account) else {
            return;
        };
        let asked = self.tidy.asking.is_none();
        if !(asked & self.desk_ready() & self.files_here()) {
            return;
        }
        let awaited = Awaited {
            ask: tidying.ask.clone(),
            quickchat: tidying.quickchat,
            account,
        };
        let held = (self.tidy.reading.as_ref()).is_some_and(|(held, _)| *held == awaited);
        if held {
            return;
        }
        let reading = match tidying.quickchat {
            None => {
                let ask = tidying.ask.clone();
                cx.keep(
                    move |_, reading| {
                        let (host, ask) = (reading.host(), ask.clone());
                        async move { quickchat_ask::posted(&host, ask).await }
                    },
                    move |view, opened, cx| view.tidy_asked_in(&tidying.ask, opened, cx),
                )
            }
            Some(quickchat) => {
                let resource = quickchat_contract::resource(quickchat_contract::PROGRAM, quickchat);
                let agent = tidying.agent;
                cx.keep(
                    move |_, reading| read_answer(reading.host(), resource.clone(), account, agent),
                    move |view, answer, cx| view.tidy_read(&tidying, answer, cx),
                )
            }
        };
        self.tidy.reading = Some((awaited, reading));
    }

    fn tidy_read(
        &mut self,
        tidying: &Tidying,
        answer: Result<Option<Heard>, Error>,
        cx: &mut Context<Self>,
    ) {
        let current = (self.tidying()).is_some_and(|kept| kept.ask == tidying.ask);
        if !current {
            return;
        }
        let agent = tidying.agent;
        match answer {
            Ok(Some(Heard::Tidy(answer))) => self.apply_tidy(tidying, &answer, cx),
            Ok(Some(Heard::Unread(why))) => self.end_tidy(agent, End::Unread(why), cx),
            Ok(Some(Heard::Said(words))) => self.end_tidy(agent, End::Said(words), cx),
            Ok(None) => {}
            Err(refusal) => cx.log_refused("reading Tidy's quickchat", &refusal),
        }
        cx.notify();
    }

    fn apply_tidy(&mut self, tidying: &Tidying, answer: &Answer, cx: &mut Context<Self>) {
        let writes = self.desk.rows.tidied(&tidying.sent, answer);
        let undo = Undo::of(&self.desk.rows, &writes);
        let closed: Vec<OpenItem> = (writes.dropped.iter())
            .filter_map(|key| self.desk.rows.open.get(key).cloned())
            .collect();
        let tidied = Tidied {
            agent: tidying.agent,
            quickchat: tidying.quickchat,
            end: End::Applied(undo),
        };
        let ended = vec![
            (TIDYING.to_owned(), None),
            (TIDIED.to_owned(), tidied.value()),
        ];
        self.write_with(writes, ended, cx);
        for item in closed {
            self.close_item(item, cx);
        }
    }

    fn refuse_tidy(&mut self, agent: u64, why: String, cx: &mut Context<Self>) {
        self.keep_tidying(None, cx);
        self.tidy.refused = Some((agent, why));
    }

    fn end_tidy(&mut self, agent: u64, end: End, cx: &mut Context<Self>) {
        let quickchat = self.tidying().and_then(|tidying| tidying.quickchat);
        let tidied = Tidied {
            agent,
            quickchat,
            end,
        };
        let ended = vec![
            (TIDYING.to_owned(), None),
            (TIDIED.to_owned(), tidied.value()),
        ];
        self.edit_tidy(ended, cx);
    }

    fn keep_tidying(&mut self, tidying: Option<&Tidying>, cx: &mut Context<Self>) {
        let value = tidying.and_then(Tidying::value);
        self.edit_tidy(
            vec![(TIDYING.to_owned(), value), (TIDIED.to_owned(), None)],
            cx,
        );
    }

    fn edit_tidy(&mut self, items: Vec<(String, Value)>, cx: &mut Context<Self>) {
        if let Err(refusal) = Shared::edit(self, Write::Edit, items, cx) {
            cx.log_refused("keeping Tidy", &refusal);
        }
    }
}
