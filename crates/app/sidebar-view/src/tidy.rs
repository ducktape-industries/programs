//! Tidy: Desk's unstarred rows asked, in a new quickchat and in the person's words if they gave any,
//! of the agent they picked; its first message there ends the ask, and what it said (its desk-tidy
//! block applied as Desk's own edits with Undo, or why not) is kept for every device.
mod line;
pub(crate) use line::{Chat, Says};
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Address, Block, MsgRow, Principal, Resource};
use files_sealed::settings::{self, Field, Kind, Shared, Value, Write};
use harness_contract::Mark;
use quickchat_ask::{Asked, Question};
use serde::{Deserialize, Serialize};
use view::methods::HostRandom;
use view::prelude::*;
use view::{Running, Task};
use working_view::{Doing, Turns};

use crate::Sidebar;
use crate::groups::group_name;
use crate::model::{OPEN, OpenItem, Rows, Writes};
use crate::offered::Offered;
use crate::sharing::ROW;
use crate::words;
use notifications_contract::Filed;

pub(crate) const TIDIER: &str = "desk/tidier";
pub(crate) const TIDYING: &str = "desk/tidying";
pub(crate) const TIDIED: &str = "desk/tidied";
pub(crate) const HEARD: &str = "desk/tidy-heard";
const SAID_BEFORE: &str = "desk/tidy-said";
const SAID_KEPT: usize = 3;
const ANSWER: &str = "desk-tidy";

pub(crate) fn fields() -> [Field; 5] {
    [
        settings::field(SAID_BEFORE, Kind::TextList),
        settings::field(TIDIER, Kind::Number),
        settings::field(TIDYING, Kind::Text).joins_with(ROW),
        settings::field(TIDIED, Kind::Text).joins_with(ROW),
        settings::field(HEARD, Kind::Text).joins_with(ROW),
    ]
}

/// A tidy asked and not yet applied or stopped: its ask's message id, agent, quickchat, rows with
/// the group each stood in, and the person's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tidying {
    pub(crate) ask: String,
    pub(crate) agent: u64,
    pub(crate) quickchat: Option<u64>,
    pub(crate) sent: Vec<String>,
    #[serde(default)]
    pub(crate) groups: Vec<Option<String>>,
    #[serde(default)]
    pub(crate) said: Option<String>,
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

fn record_of(tidying: Option<&Tidying>) -> Vec<(String, Value)> {
    let value = tidying.and_then(Tidying::value);
    vec![(TIDYING.to_owned(), value), (TIDIED.to_owned(), None)]
}

fn record_ended(tidying: &Tidying, end: End) -> Vec<(String, Value)> {
    let tidied = Tidied::of(tidying, end).value();
    vec![(TIDYING.to_owned(), None), (TIDIED.to_owned(), tidied)]
}

fn encoded(record: &impl Serialize) -> Value {
    serde_json::to_string(record)
        .ok()
        .map(|text| settings::encode(&text))
}

/// How the last ask ended, kept for every device until the next ask or Undo. One kept before
/// it named its ask was said while it stood, so it says nothing more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tidied {
    #[serde(default)]
    pub(crate) ask: Option<String>,
    pub(crate) agent: u64,
    #[serde(default)]
    pub(crate) quickchat: Option<u64>,
    #[serde(default)]
    pub(crate) said: Option<String>,
    pub(crate) end: End,
}

impl Tidied {
    fn of(tidying: &Tidying, end: End) -> Self {
        Self {
            ask: Some(tidying.ask.clone()),
            agent: tidying.agent,
            quickchat: tidying.quickchat,
            said: tidying.said.clone(),
            end,
        }
    }

    fn is_of(&self, ask: &str) -> bool {
        self.ask.as_deref() == Some(ask)
    }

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

/// One way an ask ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum End {
    /// The agent's tidy, applied, with what Undo writes back.
    Applied(Undo),
    /// The agent's desk-tidy block did not read, with why.
    Unread(String),
    /// The agent answered without a desk-tidy block, as its first sentence.
    Said(String),
    /// The person stopped it. What its agent answers after that changes nothing on Desk.
    Stopped,
}

/// An agent's tidy: the rows to take off Desk and, if it names groups, every sent row's group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Answer {
    #[serde(default)]
    pub(crate) groups: Option<Vec<Group>>,
    #[serde(default)]
    pub(crate) remove: Vec<usize>,
}

/// One group of an answer: its name, the request's row numbers in it and how it folds, if it says.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Group {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) rows: Vec<usize>,
    #[serde(default)]
    pub(crate) folded: Option<bool>,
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

pub(crate) fn sentence(written: &str) -> Option<String> {
    let words: Vec<&str> = written.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn said_first(said: &str, before: Vec<String>) -> Vec<String> {
    let before = before.into_iter().filter(|earlier| earlier != said);
    (std::iter::once(said.to_owned()).chain(before))
        .take(SAID_KEPT)
        .collect()
}

const ASKS: Words = Words::as_is("Tidy my Desk");
const HOW: Words = Words::as_is(
    "These are its unstarred rows, numbered, each by its item's link and the \
     group it is in now, if any. Read each item from its link, then answer in one message: a \
     sentence or two on why and one code block whose language is `desk-tidy`, holding JSON: \
     `remove`, the numbers of the rows to take off Desk (a finished task, a merged or closed \
     change, an archived room and the like), and `groups`, the rows that stay sorted into \
     groups by what they are about, each a one-line `name` and its `rows`. `groups` is the \
     whole new grouping: a listed row in no group and not removed leaves its group. Desk \
     keeps each row where it sits, and starred rows are not listed and stay as they are. \
     A link that names an app and nothing in it is that app itself, kept there to open it: it is \
     never finished, so only group it. A quickchat's link says its title, which is all you are \
     shown of one that is not yours. \
     Your first message here is the answer: without that block, Desk stays as it is.",
);

const IN_MY_WORDS: Words = Words::as_is(
    "The words after \"Tidy my Desk:\" are how I want it this time, and \
     they come before anything here that says otherwise. Leave `groups` out to keep the groups as \
     they are. A group may also hold `folded`: true folds it, false unfolds it, and without it the \
     group stays as it is. What I do not want to see now goes in a folded group, not in `remove`; \
     an unfinished row is removed only if my words ask for it. Name groups in the language of my \
     words.",
);

const OPENS: Words = Words::as_is("```desk-tidy\n");
const IN_GROUP: Words = Words::as_is("group: ");

const EXAMPLE: &str = r#"{"groups": [{"name": "Release", "rows": [1, 4]}], "remove": [3]}"#;

const FOLDING_EXAMPLE: &str = r#"{"groups": [{"name": "Release", "rows": [1, 4]}, {"name": "Later", "rows": [2], "folded": true}], "remove": [3]}"#;

/// A row as the request lists it: its item's link and the group it is in. What Desk calls it is
/// sealed and the request is not, so none says that but a quickchat (`called`): its title is no more
/// sealed than the request, and quickchat tells it to nobody but the quickchat's two.
pub(crate) struct Sent {
    link: String,
    called: Option<String>,
    group: Option<String>,
}

impl Sent {
    fn listed(&self) -> String {
        let called = self.called.as_deref().and_then(sentence);
        let link = match called {
            Some(called) => {
                let called = called.replace('[', "(").replace(']', ")");
                format!("[{called}]({})", self.link)
            }
            None => self.link.clone(),
        };
        match &self.group {
            Some(group) => format!("{link} ({IN_GROUP}{group})"),
            None => link,
        }
    }
}

pub(crate) fn request(said: Option<&str>, rows: &[Sent]) -> String {
    let (asks, example) = match said {
        None => (format!("{ASKS}. {HOW}"), EXAMPLE),
        Some(said) => (
            format!("{ASKS}: {said}\n\n{HOW}\n\n{IN_MY_WORDS}"),
            FOLDING_EXAMPLE,
        ),
    };
    let mut text = format!("{asks}\n\n{OPENS}{example}\n```\n");
    for (at, row) in rows.iter().enumerate() {
        text.push_str(&format!("\n{}. {}", at + 1, row.listed()));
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

    pub(crate) fn tidied(
        &self,
        sent: &[String],
        groups: &[Option<String>],
        answer: &Answer,
    ) -> Writes {
        let standing = |number: &usize| {
            let at = number.checked_sub(1)?;
            let (key, row) = self.open.get_key_value(sent.get(at)?)?;
            let regrouped = groups.get(at).is_some_and(|group| *group != row.group);
            let is_the_persons = row.favourite | regrouped;
            (!is_the_persons).then_some(key)
        };
        let removed: BTreeSet<&String> = answer.remove.iter().filter_map(&standing).collect();
        let mut writes = Writes {
            dropped: removed.iter().map(|key| (*key).clone()).collect(),
            ..Writes::default()
        };
        let Some(groups) = &answer.groups else {
            return self.ending_folds(writes);
        };
        let mut grouped: BTreeMap<&String, &str> = BTreeMap::new();
        let mut folds: BTreeMap<&str, bool> = BTreeMap::new();
        for group in groups {
            let Some(name) = group.name() else {
                continue;
            };
            if let Some(folded) = group.folded {
                folds.entry(name).or_insert(folded);
            }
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
        let holds_a_row = |name: &str| {
            (grouped.iter()).any(|(key, group)| (*group == name) & !removed.contains(*key))
        };
        writes.folds = (folds.into_iter())
            .filter(|fold| holds_a_row(fold.0))
            .map(|(name, folded)| (name.to_owned(), folded))
            .collect();
        self.ending_folds(writes)
    }
}

/// Desk's rows by key, each as its place, star and group: what a tidy left and Undo checks.
type Standings = BTreeMap<String, (u64, bool, Option<String>)>;

fn standings(rows: &Rows) -> Standings {
    (rows.open.iter())
        .map(|(key, row)| (key.clone(), (row.place, row.favourite, row.group.clone())))
        .collect()
}

/// A tidy applied: the rows it took off, those and the folds it changed as they were, and Desk as
/// it left it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Undo {
    pub(crate) removed: usize,
    before: Vec<(String, OpenItem)>,
    #[serde(default)]
    folds: Vec<(String, bool)>,
    left: Standings,
}

impl Undo {
    pub(crate) fn of(rows: &Rows, writes: &Writes) -> Self {
        let touched = (writes.dropped.iter()).chain(writes.open.iter().map(|(key, _)| key));
        let before = touched
            .filter_map(|key| Some((key.clone(), rows.open.get(key)?.clone())))
            .collect();
        let folds = (writes.folds.iter())
            .map(|(group, _)| (group.clone(), rows.folded_groups.contains(group)))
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
            folds,
            left,
        }
    }

    pub(crate) fn stands(&self, rows: &Rows) -> bool {
        standings(rows) == self.left
    }

    pub(crate) fn took_off(&self) -> Option<String> {
        let removed = self.removed;
        (removed > 0).then(|| say!(removed_removed, removed))
    }

    pub(crate) fn writes(&self) -> Writes {
        Writes {
            open: self.before.clone(),
            folds: self.folds.clone(),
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

/// What became of an ask in its quickchat.
#[derive(Clone, Debug, PartialEq)]
enum Came {
    Answered(Heard),
    /// Not answered yet, with the mark of the turn its agent has for it, if it has one.
    Open(Option<Mark>),
}

/// The turn is read before the answer, so one that is over has its answer in what is read after it.
async fn read_ask(host: Host, resource: Resource, account: u64, agent: u64) -> Result<Came, Error> {
    let at = Address {
        resource: resource.clone(),
        anchor: Vec::new(),
    };
    let page = harness_contract::PageRequest::first(1);
    let marks = (host.query(harness_contract::ask::Marks { at, page })).await;
    match read_answer(host, resource, account, agent).await? {
        Some(answer) => Ok(Came::Answered(answer)),
        None => Ok(Came::Open(marks?.items.into_iter().next())),
    }
}

/// What the ask waits on: its quickchat, then its agent's answer there. Of the windows of one device
/// one ends it, and each says how it stands.
#[derive(PartialEq, Eq)]
struct Awaited {
    ask: String,
    quickchat: Option<u64>,
    account: u64,
    quickchat_runs_as: String,
    ends_it: bool,
}

/// What Tidy holds in this sidebar beside the shared record.
#[derive(Default)]
pub(crate) struct Tidy {
    pub(crate) quickchat: Running,
    pub(crate) refused: Option<(u64, String)>,
    pub(crate) offered: Offered,
    asking: Option<Task<()>>,
    reading: Option<(Awaited, Task<()>)>,
    mark: Option<Mark>,
    turns: Turns,
    pub(crate) in_doubt: bool,
    in_sight: Option<line::InSight>,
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
            let key = (self.desk.rows).key(&self.reader.quickchat_runs_as, &quickchat.to_string());
            self.desk.rows.key(&filed.program, &filed.item) == key
        })
    }

    pub(crate) fn undoable(&self) -> Option<Undo> {
        match self.tidied()?.end {
            End::Applied(undo) if undo.stands(&self.desk.rows) => Some(undo),
            End::Applied(_) | End::Unread(_) | End::Said(_) | End::Stopped => None,
        }
    }

    pub(crate) fn agent_name(&self, agent: u64) -> String {
        let name = self.accounts.faces().name(agent);
        name.map_or_else(|| say!(agent_agent, agent), str::to_owned)
    }

    /// Words that say the agent's name, unseen until it is read.
    pub(crate) fn once_named<E: Styled>(&self, words: E, agent: u64) -> E {
        let name = (self.accounts.names()).member(&Principal::Account(agent));
        self.accounts.once_named(words, [name.as_str()])
    }

    pub(crate) fn asks_for_a_tidy(&self) -> bool {
        self.desk.rows.clears() & self.tidy.quickchat.runs()
    }

    pub(crate) fn tidies(&self) -> bool {
        let tidying = self.tidying().is_some() & self.tidy.quickchat.runs();
        tidying | self.asks_for_a_tidy() | self.undoable().is_some()
    }

    pub(crate) fn tidy_word(&self) -> Words {
        match self.tidying() {
            Some(_) => words::STOP,
            None => words::TIDY,
        }
    }

    pub(crate) fn said_before(&self) -> Vec<String> {
        (self.shared.value::<Vec<String>>(SAID_BEFORE)).unwrap_or_default()
    }

    pub(crate) fn see_chat(&mut self, quickchat: u64, cx: &mut Context<Self>) {
        let link = self.listed_link(quickchat_contract::PROGRAM, &quickchat.to_string());
        self.glance(link, cx);
    }

    pub(crate) fn press_tidy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.tidying() {
            Some(tidying) => self.end_tidy(&tidying, End::Stopped, cx),
            None => self.ask_how(window, cx),
        }
    }

    pub(crate) fn keep_tidier(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.edit_tidy(
            vec![(TIDIER.to_owned(), Some(settings::encode(&agent)))],
            cx,
        );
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
            self.tidy.in_doubt = false;
        }
        if self.to_read().is_none() {
            self.tidy.reading = None;
            self.let_the_tidier_go();
        }
    }

    fn let_the_tidier_go(&mut self) {
        self.tidy.mark = None;
        self.tidy.turns = Turns::default();
    }

    /// What the agent asked is doing for the ask, once it has a turn for it.
    fn tidier_does(&self) -> Option<Doing> {
        let mark = self.tidy.mark.as_ref()?;
        Some(self.tidy.turns.doing(mark.conversation, &mark.state))
    }

    fn open_ask(&self, ask: &str) -> Option<Tidying> {
        self.tidying().filter(|tidying| tidying.ask == ask)
    }

    /// The ask something is still to be read of and its quickchat, once that is known. An ask is
    /// read until it ends, and one that ended before its quickchat was known until it is.
    fn to_read(&self) -> Option<(String, Option<u64>)> {
        if let Some(tidying) = self.tidying() {
            return Some((tidying.ask, tidying.quickchat));
        }
        let ended = self.tidied().filter(|ended| ended.quickchat.is_none())?;
        Some((ended.ask?, None))
    }

    pub(crate) fn start_tidying(
        &mut self,
        agent: u64,
        said: Option<String>,
        cx: &mut Context<Self>,
    ) {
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
                    let open = &view.desk.rows.open;
                    let group = |key| open.get(key).and_then(|row| row.group.clone());
                    let groups = sent.iter().map(group).collect();
                    let tidying = Tidying {
                        ask,
                        agent,
                        quickchat: None,
                        sent,
                        groups,
                        said,
                    };
                    view.ask_tidy(tidying.clone(), cx);
                    view.keep_said(&tidying, cx);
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

    /// An ask's quickchat, kept with the record that names the ask, open or ended.
    fn tidy_opened(&mut self, ask: &str, quickchat: u64, cx: &mut Context<Self>) {
        if let Some(mut tidying) = self.open_ask(ask) {
            self.tidy.in_doubt = false;
            tidying.quickchat = Some(quickchat);
            self.keep_tidying(Some(&tidying), cx);
        } else if let Some(mut ended) = self.tidied().filter(|ended| ended.is_of(ask)) {
            ended.quickchat = Some(quickchat);
            self.edit_tidy(vec![(TIDIED.to_owned(), ended.value())], cx);
        }
        cx.notify();
    }

    fn ask_tidy(&mut self, tidying: Tidying, cx: &mut Context<Self>) {
        let rows: Vec<Sent> = (tidying.sent.iter())
            .zip(tidying.groups)
            .map(|(key, group)| self.row_sent(key, group))
            .collect();
        let question = Question {
            message_id: tidying.ask,
            agent: tidying.agent,
            text: request(tidying.said.as_deref(), &rows),
        };
        let ask = question.message_id.clone();
        let (host, runs_as) = (cx.host(), self.reader.quickchat_runs_as.clone());
        self.tidy.asking = Some(cx.land(
            async move {
                let aside = quickchat_ask::asked_aside(&question);
                Ok::<_, Error>(quickchat_ask::send(host, &runs_as, &question, aside).await)
            },
            move |view, asked, cx| view.tidy_asked(&ask, asked, cx),
        ));
    }

    fn row_sent(&self, key: &str, group: Option<String>) -> Sent {
        let (rows, quickchat) = (&self.desk.rows, &self.reader.quickchat_runs_as);
        let named = item_of(key);
        let link = (named.as_ref()).and_then(|(program, item)| self.listed_link(program, item));
        let is_a_quickchat = named.is_some_and(|(_, item)| rows.key(quickchat, &item) == key);
        let row = rows.open.get(key).filter(|_| is_a_quickchat);
        Sent {
            link: link.unwrap_or_default(),
            called: row.map(|row| row.title.clone()),
            group,
        }
    }

    fn tidy_asked(&mut self, ask: &str, asked: Result<Asked, Error>, cx: &mut Context<Self>) {
        self.tidy.asking = None;
        let open = self.open_ask(ask);
        match asked.unwrap_or_else(|refused| Asked::Refused(design::sentence(&refused))) {
            Asked::Opened(quickchat) => self.tidy_opened(ask, quickchat, cx),
            Asked::InDoubt => self.tidy.in_doubt = open.is_some(),
            Asked::Refused(why) => {
                if let Some(tidying) = open {
                    self.refuse_tidy(tidying.agent, why, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn read_tidy(&mut self, cx: &mut Context<Self>) {
        let Some(((ask, quickchat), account)) = self.to_read().zip(self.reader.account) else {
            return;
        };
        let asked = self.tidy.asking.is_none();
        let ends_it = self.files_here();
        if !(asked & self.desk_ready() & (ends_it | quickchat.is_some())) {
            return;
        }
        let runs_as = self.reader.quickchat_runs_as.clone();
        let awaited = Awaited {
            ask: ask.clone(),
            quickchat,
            account,
            quickchat_runs_as: runs_as.clone(),
            ends_it,
        };
        let held = self.tidy.reading.as_ref().map(|(held, _)| held);
        if held == Some(&awaited) {
            return;
        }
        if held.is_some_and(|held| held.ask != ask) {
            self.let_the_tidier_go();
        }
        let reading = match self.tidying().zip(quickchat) {
            None => {
                let named = ask.clone();
                cx.keep(
                    move |_, reading| {
                        let (host, ask) = (reading.host(), named.clone());
                        let runs_as = runs_as.clone();
                        async move { quickchat_ask::posted(&host, &runs_as, ask).await }
                    },
                    move |view, opened, cx| view.tidy_asked_in(&ask, opened, cx),
                )
            }
            Some((tidying, quickchat)) => {
                let resource = quickchat_contract::resource(&runs_as, quickchat);
                let agent = tidying.agent;
                cx.keep(
                    move |_, reading| read_ask(reading.host(), resource.clone(), account, agent),
                    move |view, came, cx| view.tidy_read(&tidying, came, cx),
                )
            }
        };
        self.tidy.reading = Some((awaited, reading));
    }

    fn tidy_read(&mut self, tidying: &Tidying, came: Result<Came, Error>, cx: &mut Context<Self>) {
        let current = (self.tidying()).is_some_and(|kept| kept.ask == tidying.ask);
        if !current {
            return;
        }
        match came {
            Ok(Came::Answered(answer)) if self.files_here() => {
                self.tidy_answered(tidying, answer, cx);
            }
            Ok(Came::Answered(_)) => {}
            Ok(Came::Open(mark)) => self.tidier_is_at(mark, cx),
            Err(refusal) => cx.log_refused("reading Tidy's quickchat", &refusal),
        }
    }

    fn tidy_answered(&mut self, tidying: &Tidying, answer: Heard, cx: &mut Context<Self>) {
        match answer {
            Heard::Tidy(answer) => self.apply_tidy(tidying, &answer, cx),
            Heard::Unread(why) => self.end_tidy(tidying, End::Unread(why), cx),
            Heard::Said(words) => self.end_tidy(tidying, End::Said(words), cx),
        }
        cx.notify();
    }

    fn tidier_is_at(&mut self, mark: Option<Mark>, cx: &mut Context<Self>) {
        let works_in = mark.as_ref().map(|mark| mark.conversation);
        let said = self.tidy_says();
        self.tidy.mark = mark;
        working_view::follow(
            self,
            |view| &mut view.tidy.turns,
            Self::tidy_says,
            works_in,
            cx,
        );
        if self.tidy_says() != said {
            cx.notify();
        }
    }

    fn apply_tidy(&mut self, tidying: &Tidying, answer: &Answer, cx: &mut Context<Self>) {
        let writes = (self.desk.rows).tidied(&tidying.sent, &tidying.groups, answer);
        let undo = Undo::of(&self.desk.rows, &writes);
        let closed: Vec<OpenItem> = (writes.dropped.iter())
            .filter_map(|key| self.desk.rows.open.get(key).cloned())
            .collect();
        self.write_with(writes, record_ended(tidying, End::Applied(undo)), cx);
        for item in closed {
            self.close_item(item, cx);
        }
    }

    fn refuse_tidy(&mut self, agent: u64, why: String, cx: &mut Context<Self>) {
        self.keep_tidying(None, cx);
        self.tidy.refused = Some((agent, why));
    }

    /// What Clear writes beside the rows it takes: an open tidy is about those alone, so it stops with
    /// them, and whoever pressed Clear needs no line that says so.
    pub(crate) fn tidy_of_what_is_cleared(&self) -> Vec<(String, Value)> {
        let Some(tidying) = self.tidying() else {
            return Vec::new();
        };
        let heard = (HEARD.to_owned(), Some(settings::encode(&tidying.ask)));
        let ended = record_ended(&tidying, End::Stopped);
        ended.into_iter().chain([heard]).collect()
    }

    fn end_tidy(&mut self, tidying: &Tidying, end: End, cx: &mut Context<Self>) {
        self.edit_tidy(record_ended(tidying, end), cx);
    }

    fn keep_said(&mut self, tidying: &Tidying, cx: &mut Context<Self>) {
        let mut items = record_of(Some(tidying));
        if let Some(said) = &tidying.said {
            let said = said_first(said, self.said_before());
            items.push((SAID_BEFORE.to_owned(), Some(settings::encode(&said))));
        }
        self.edit_tidy(items, cx);
    }

    fn keep_tidying(&mut self, tidying: Option<&Tidying>, cx: &mut Context<Self>) {
        self.edit_tidy(record_of(tidying), cx);
    }

    fn edit_tidy(&mut self, items: Vec<(String, Value)>, cx: &mut Context<Self>) {
        if let Err(refusal) = Shared::edit(self, Write::Edit, items, cx) {
            cx.log_refused("keeping Tidy", &refusal);
        }
    }
}
