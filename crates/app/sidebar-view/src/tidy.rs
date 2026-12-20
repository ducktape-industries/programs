//! Tidy: Desk's unstarred rows asked, in a new quickchat, of the agent the person picked, and the
//! first desk-tidy answer that agent writes there applied once across devices as Desk's own remove
//! and one order edit, with Undo while the rows it changed stand as it left them.
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use conversations::{Block, MsgRow, Principal, Resource};
use files_sealed::settings::{self, Field, Kind, Shared, Value, WriteMode};
use quickchat_ask::Asked;
use serde::{Deserialize, Serialize};
use view::Task;
use view::methods::{Change, HostRandom};
use view::prelude::*;

use crate::model::{self, OPEN, OpenItem, Rows, Writes};
use crate::{Sidebar, Target};

pub(crate) const TIDIER: &str = "desk/tidier";
pub(crate) const TIDYING: &str = "desk/tidying";
const ANSWER: &str = "desk-tidy";
pub(crate) const ASKED: &str = "tidy/asked";

pub(crate) fn fields() -> [Field; 2] {
    [
        settings::field(TIDIER, Kind::Number),
        settings::field(TIDYING, Kind::Text),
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
        serde_json::to_string(self)
            .ok()
            .map(|text| settings::encode(&text))
    }
}

/// An agent's tidy: the request's row numbers to keep, in their new order, and to take off Desk.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Answer {
    #[serde(default)]
    pub(crate) order: Vec<usize>,
    #[serde(default)]
    pub(crate) remove: Vec<usize>,
}

/// What one of the agent's messages in the quickchat says to Tidy.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// The answer its desk-tidy block holds.
    Tidy(Answer),
    /// Words with no desk-tidy block, as their first sentence.
    Said(String),
}

pub(crate) fn heard(row: &MsgRow, agent: u64) -> Option<Heard> {
    let by_the_agent = row.author == Principal::Account(agent);
    let standing = by_the_agent & !row.deleted;
    if !standing {
        return None;
    }
    let answer = row.blocks.iter().find_map(|block| match block {
        Block::Code {
            lang: Some(lang),
            text,
        } if lang == ANSWER => serde_json::from_str(text).ok(),
        _ => None,
    });
    Some(match answer {
        Some(answer) => Heard::Tidy(answer),
        None => Heard::Said(first_sentence(&row.text)),
    })
}

fn first_sentence(text: &str) -> String {
    let text = text.trim();
    let ends = text
        .char_indices()
        .find(|(_, mark)| matches!(mark, '.' | '?' | '!' | '\n'))
        .map_or(text.len(), |(at, mark)| at + mark.len_utf8());
    text[..ends].trim().to_owned()
}

pub(crate) fn request(links: &[String]) -> String {
    let mut text = String::from(
        "Tidy my Desk. These are its unstarred rows, numbered, each by its item's link. Read each \
         item from its link (a finished task, a merged or closed change, an archived room and the \
         like), then answer with a sentence or two on why and one code block whose language is \
         `desk-tidy`, holding JSON: `order`, the numbers of the rows to keep in their new order, \
         and `remove`, the numbers of the rows to take off Desk. Rows named in neither stay after \
         the ordered ones as they are; starred rows are not listed and stay where they are.\n\n\
         ```desk-tidy\n{\"order\": [2, 1], \"remove\": [3]}\n```\n",
    );
    for (at, link) in links.iter().enumerate() {
        text.push_str(&format!("\n{}. {link}", at + 1));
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
        let kept: Vec<&String> = (self.unstarred().into_iter())
            .map(|(key, _)| key)
            .filter(|key| !removed.contains(key))
            .collect();
        let mut places: Vec<u64> = (kept.iter())
            .map(|key| self.open[key.as_str()].place)
            .collect();
        places.sort_unstable();
        let mut order: Vec<&String> = Vec::new();
        let asked = answer.order.iter().filter_map(&standing);
        for key in asked.chain(kept.iter().copied()) {
            let placed_already = order.contains(&key) | removed.contains(key);
            if !placed_already {
                order.push(key);
            }
        }
        let mut writes = Writes {
            dropped: removed.into_iter().cloned().collect(),
            ..Writes::default()
        };
        for (key, place) in order.into_iter().zip(places) {
            let row = &self.open[key.as_str()];
            if row.place != place {
                writes.open.push((
                    key.clone(),
                    OpenItem {
                        place,
                        ..row.clone()
                    },
                ));
            }
        }
        writes
    }
}

type Standing = Option<(u64, bool)>;

fn standing(row: Option<&OpenItem>) -> Standing {
    row.map(|row| (row.place, row.favourite))
}

/// A tidy applied here: its agent, the rows it took off, those it changed as they were and as it left them.
pub(crate) struct Undo {
    pub(crate) agent: u64,
    pub(crate) removed: usize,
    before: Vec<(String, OpenItem)>,
    left: BTreeMap<String, Standing>,
}

impl Undo {
    pub(crate) fn before(rows: &Rows, writes: &Writes, agent: u64) -> Self {
        let touched = (writes.dropped.iter()).chain(writes.open.iter().map(|(key, _)| key));
        let before = touched
            .filter_map(|key| Some((key.clone(), rows.open.get(key)?.clone())))
            .collect();
        Self {
            agent,
            removed: writes.dropped.len(),
            before,
            left: BTreeMap::new(),
        }
    }

    pub(crate) fn left(self, rows: &Rows) -> Self {
        let left = (self.before.iter())
            .map(|(key, _)| (key.clone(), standing(rows.open.get(key))))
            .collect();
        Self { left, ..self }
    }

    pub(crate) fn outlives(
        &self,
        key: &str,
        was: Option<&OpenItem>,
        now: Option<&OpenItem>,
    ) -> bool {
        let unmoved = standing(was) == standing(now);
        let as_left = self.left.get(key) == Some(&standing(now));
        unmoved | as_left
    }

    pub(crate) fn writes(&self) -> Writes {
        Writes {
            open: self.before.clone(),
            ..Writes::default()
        }
    }
}

/// What the quickchat holds for Tidy past a point: the agent's first tidy, its latest words, where reading goes on.
pub(crate) struct Read {
    tidy: Option<Answer>,
    said: Option<String>,
    next: u64,
}

async fn read_answer(
    host: Host,
    resource: Resource,
    account: u64,
    agent: u64,
    from: u64,
) -> Result<Read, Error> {
    let mut read = Read {
        tidy: None,
        said: None,
        next: from,
    };
    loop {
        let rows = host
            .query(conversations::ask::MessagesAround {
                resource: resource.clone(),
                seq: read.next,
                viewer: vec![Principal::Account(account)],
                page: conversations::PageRequest {
                    after: None,
                    limit: None,
                },
            })
            .await?;
        let ahead: Vec<MsgRow> = (rows.into_iter())
            .filter(|row| row.seq >= read.next)
            .collect();
        let Some(last) = ahead.last().map(|row| row.seq) else {
            return Ok(read);
        };
        for row in &ahead {
            match heard(row, agent) {
                Some(Heard::Tidy(answer)) => {
                    read.tidy = Some(answer);
                    return Ok(read);
                }
                Some(Heard::Said(said)) => read.said = Some(said),
                None => {}
            }
        }
        read.next = last + 1;
    }
}

/// What Tidy holds on this device beside the shared record.
#[derive(Default)]
pub(crate) struct Tidy {
    pub(crate) agents: Vec<harness::AskableAgent>,
    reading_agents: Option<Task<()>>,
    asking: Option<Task<()>>,
    reading: Option<Task<()>>,
    read_again: bool,
    read_from: Option<(String, u64)>,
    pub(crate) said: Option<String>,
    pub(crate) undo: Option<Undo>,
    names: BTreeMap<u64, String>,
    asked: Option<String>,
    naming: BTreeMap<u64, Task<()>>,
}

impl Tidy {
    pub(crate) fn moved(&mut self, key: &str, was: Option<&OpenItem>, now: Option<&OpenItem>) {
        let outlived = (self.undo.as_ref()).is_some_and(|undo| !undo.outlives(key, was, now));
        if outlived {
            self.undo = None;
        }
    }
}

impl Sidebar {
    pub(crate) fn tidier(&self) -> Option<u64> {
        self.shared.value::<u64>(TIDIER)
    }

    pub(crate) fn tidying(&self) -> Option<Tidying> {
        Tidying::kept(&self.shared)
    }

    pub(crate) fn agent_name(&self, agent: u64) -> String {
        (self.tidy.names.get(&agent).cloned()).unwrap_or_else(|| format!("Agent {agent}"))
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
        let Some(agent) = self.tidy.agents.get(at).map(|picked| picked.agent) else {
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
        let Some(undo) = self.tidy.undo.take() else {
            return;
        };
        self.write(undo.writes(), cx);
        cx.notify();
    }

    pub(crate) fn tidy_shared(&mut self, cx: &mut Context<Self>) {
        match self.tidying() {
            None => {
                self.tidy.reading = None;
                self.tidy.read_again = false;
                self.tidy.read_from = None;
                self.tidy.said = None;
                if self.tidy.asked.take().is_some() {
                    cx.store().remove(ASKED);
                }
            }
            Some(tidying) => {
                self.name_agent(tidying.agent, cx);
                self.read_tidy(cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn tidy_heard(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(tidying) = self.tidying() else {
            return;
        };
        let wrote = tidying.quickchat.is_none_or(|quickchat| {
            let resource = quickchat::resource(quickchat::PROGRAM, quickchat);
            self.conversations_wrote(change, &resource)
        });
        if wrote {
            self.read_tidy(cx);
        }
    }

    fn read_tidiers(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        let host = cx.host();
        let read = async move {
            let mut agents = Vec::new();
            let mut after = None;
            loop {
                let page = harness::PageRequest { after, limit: None };
                let read = host.query(harness::ask::Askable { account, page }).await?;
                agents.extend(read.items);
                match read.next {
                    Some(next) => after = Some(next),
                    None => return Ok::<_, Error>(agents),
                }
            }
        };
        self.tidy.reading_agents = Some(cx.land(read, |view, read, cx| {
            view.tidy.reading_agents = None;
            match read {
                Ok(agents) => {
                    for agent in &agents {
                        view.tidy.names.insert(agent.agent, agent.name.clone());
                    }
                    view.tidy.agents = agents;
                }
                Err(refusal) => cx.log_refused("the agents that may tidy Desk", &refusal),
            }
            cx.notify();
        }));
    }

    fn start_tidying(&mut self, agent: u64, cx: &mut Context<Self>) {
        let asking = self.tidy.asking.is_some();
        if asking {
            return;
        }
        let sent: Vec<String> = (self.rows.unstarred().into_iter())
            .map(|(key, _)| key.clone())
            .collect();
        if sent.is_empty() {
            return;
        }
        self.tidy.said = None;
        self.tidy.undo = None;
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
                    cx.store().set(ASKED, &tidying.ask);
                    view.tidy.asked = Some(tidying.ask.clone());
                    view.ask_tidy(tidying.clone(), cx);
                    view.keep_tidying(Some(&tidying), cx);
                }
                Err(refused) => view.tidy.said = Some(refused.message),
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn tidies_here(&self, tidying: &Tidying) -> bool {
        let asked_here = self.tidy.asked.as_deref() == Some(tidying.ask.as_str());
        let files_here = model::filer(&self.windows) == Some(self.windows.here);
        asked_here & files_here
    }

    pub(crate) fn reread_asked(&mut self, cx: &mut Context<Self>) {
        let store = cx.store();
        cx.spawn(async move |this, cx| {
            let asked = store.get::<String>(ASKED).await.ok().flatten();
            let _ = this.update(cx, |view, cx| view.asked_here(asked, cx));
        })
        .detach();
    }

    pub(crate) fn asked_here(&mut self, asked: Option<String>, cx: &mut Context<Self>) {
        self.tidy.asked = asked;
        self.read_tidy(cx);
    }

    fn settle_ask(&mut self, tidying: Tidying, cx: &mut Context<Self>) {
        let idle = self.tidy.asking.is_none();
        if !idle {
            return;
        }
        let posted = conversations::ask::MessageById {
            message_id: tidying.ask.clone(),
        };
        let read = cx.host().query(posted);
        self.tidy.asking = Some(cx.land(read, move |view, posted, cx| {
            view.tidy.asking = None;
            match posted {
                Ok(posted) => {
                    let opened =
                        posted.and_then(|row| quickchat::view::of_conversation(&row.root_key));
                    if let Some(quickchat) = opened {
                        view.tidy_opened(&tidying.ask, quickchat, cx);
                    }
                }
                Err(refusal) => cx.log_refused("finding Tidy's ask", &refusal),
            }
        }));
    }

    fn tidy_opened(&mut self, ask: &str, quickchat: u64, cx: &mut Context<Self>) {
        let Some(mut tidying) = self.tidying() else {
            return;
        };
        let still_this_ask = tidying.ask == ask;
        if !still_this_ask {
            return;
        }
        self.tidy.said = None;
        tidying.quickchat = Some(quickchat);
        self.keep_tidying(Some(&tidying), cx);
        let link = self.link(quickchat::PROGRAM, &[quickchat.to_string()]);
        self.open(link, cx);
        cx.notify();
    }

    fn ask_tidy(&mut self, tidying: Tidying, cx: &mut Context<Self>) {
        let links: Vec<String> = (tidying.sent.iter())
            .map(|key| {
                let link =
                    item_of(key).and_then(|(program, item)| self.listed_link(&program, &item));
                link.unwrap_or_default()
            })
            .collect();
        let asked = quickchat_ask::ask(
            cx.host(),
            tidying.agent,
            Some(tidying.ask.clone()),
            request(&links),
        );
        let ask = tidying.ask;
        self.tidy.asking = Some(cx.land(
            async move { Ok::<_, Error>(asked.await) },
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
        match asked.unwrap_or_else(|refused| Asked::Refused(refused.message)) {
            Asked::Opened(quickchat) => self.tidy_opened(ask, quickchat, cx),
            Asked::InDoubt(_) => {
                self.tidy.said = Some("not yet known whether the ask went through".into());
                self.settle_ask(tidying, cx);
            }
            Asked::Refused(why) => {
                self.keep_tidying(None, cx);
                self.tidy.said = Some(why);
            }
        }
        cx.notify();
    }

    pub(crate) fn read_tidy(&mut self, cx: &mut Context<Self>) {
        let Some(tidying) = self.tidying() else {
            return;
        };
        if !self.tidies_here(&tidying) {
            return;
        }
        let Some(quickchat) = tidying.quickchat else {
            return self.settle_ask(tidying, cx);
        };
        if self.tidy.reading.is_some() {
            self.tidy.read_again = true;
            return;
        }
        let Some(account) = self.account else {
            return;
        };
        let from = match &self.tidy.read_from {
            Some((ask, next)) if *ask == tidying.ask => *next,
            _ => 0,
        };
        let resource = quickchat::resource(quickchat::PROGRAM, quickchat);
        let read = read_answer(cx.host(), resource, account, tidying.agent, from);
        self.tidy.reading = Some(cx.land(read, move |view, read, cx| {
            view.tidy_read(tidying, read, cx)
        }));
    }

    fn tidy_read(&mut self, tidying: Tidying, read: Result<Read, Error>, cx: &mut Context<Self>) {
        self.tidy.reading = None;
        let current = (self.tidying()).is_some_and(|kept| kept.ask == tidying.ask);
        if !current {
            return;
        }
        match read {
            Ok(Read {
                tidy: Some(answer), ..
            }) => self.apply_tidy(&tidying, &answer, cx),
            Ok(Read { said, next, .. }) => {
                self.tidy.read_from = Some((tidying.ask.clone(), next));
                if said.is_some() {
                    self.tidy.said = said;
                }
            }
            Err(refusal) => cx.log_refused("reading Tidy's quickchat", &refusal),
        }
        let again = std::mem::take(&mut self.tidy.read_again);
        if again {
            self.read_tidy(cx);
        }
        cx.notify();
    }

    fn apply_tidy(&mut self, tidying: &Tidying, answer: &Answer, cx: &mut Context<Self>) {
        let writes = self.rows.tidied(&tidying.sent, answer);
        let undo = Undo::before(&self.rows, &writes, tidying.agent);
        let closed: Vec<OpenItem> = (writes.dropped.iter())
            .filter_map(|key| self.rows.open.get(key).cloned())
            .collect();
        self.write_with(writes, vec![(TIDYING.to_owned(), None)], cx);
        for item in closed {
            self.close_item(item, cx);
        }
        self.name_agent(tidying.agent, cx);
        self.tidy.undo = Some(undo.left(&self.rows));
    }

    fn keep_tidying(&mut self, tidying: Option<&Tidying>, cx: &mut Context<Self>) {
        let value = tidying.and_then(Tidying::value);
        self.edit_tidy(vec![(TIDYING.to_owned(), value)], cx);
    }

    fn edit_tidy(&mut self, items: Vec<(String, Value)>, cx: &mut Context<Self>) {
        if let Err(refusal) = Shared::edit(self, WriteMode::Edit, items, cx) {
            cx.log_refused("keeping Tidy", &refusal);
        }
    }

    fn name_agent(&mut self, agent: u64, cx: &mut Context<Self>) {
        let known = self.tidy.names.contains_key(&agent) | self.tidy.naming.contains_key(&agent);
        if known {
            return;
        }
        let read = cx.host().query(identity::ask::Profile { number: agent });
        let landing = cx.land(read, move |view, profile, cx| {
            view.tidy.naming.remove(&agent);
            if let Some(profile) = profile.ok().flatten() {
                view.tidy.names.insert(agent, profile.name);
            }
            cx.notify();
        });
        self.tidy.naming.insert(agent, landing);
    }
}
