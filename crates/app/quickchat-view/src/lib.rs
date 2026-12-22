//! Quickchat: the reader's quickchats newest first beside the open one, whose header (its title,
//! which its opener renames in place, and its agent) sits over its conversation drawn by
//! conversations-view; the composer that opens a new one; and the notifier that tells the sidebar.
mod lists;
mod render;
#[cfg(test)]
mod tests;
mod words;

use std::collections::{BTreeMap, BTreeSet};

use harness_contract::AskableAgent;
use quickchat_ask::{Asked, Asking};
use quickchat_contract::QuickchatRow;
use serde::{Deserialize, Serialize};
use view::Paged;
use view::methods::{Change, HostRoute, HostShowing, HostTitle};
use view::prelude::*;

pub use lists::QuickchatLists;
view::export_notifier!(QuickchatLists);

/// The quickchat as the header shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shown {
    pub(crate) id: u64,
    pub(crate) agent: u64,
    pub(crate) named: Option<String>,
}

impl Shown {
    fn title(&self) -> &str {
        self.named
            .as_deref()
            .unwrap_or(quickchat_contract::UNTITLED)
    }
}

/// The agents the reader may ask on this network, as harness answers them (`Askable`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Agents {
    #[default]
    Unread,
    Read(Vec<AskableAgent>),
    Refused(String),
}

const AGENT: &str = "agent";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Quickchats {
    opened: Option<u64>,
    quickchat: Reread<Option<Shown>>,
    renaming: bool,
    name: TextField,
    failed: Option<String>,
    draft: TextField,
    asking: BTreeMap<u64, Asking>,
    #[serde(skip)]
    submitting: Option<Task<()>>,
    #[serde(skip)]
    chain: Option<String>,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    listed: Option<Paged<QuickchatRow, Quickchats>>,
    #[serde(skip)]
    due: BTreeSet<u64>,
    #[serde(skip)]
    refreshing: Option<Task<()>>,
    #[serde(skip)]
    agents: Agents,
    #[serde(skip)]
    choosing: bool,
    #[serde(skip)]
    kept: Option<u64>,
    #[serde(skip)]
    keeping: Option<Task<()>>,
    #[serde(skip)]
    reading_agents: Option<Task<()>>,
    #[serde(skip)]
    agent_name: Option<(u64, Option<String>)>,
    #[serde(skip)]
    naming: Option<Task<()>>,
    #[serde(skip)]
    title: Option<String>,
    #[serde(skip)]
    showing: Option<String>,
    #[serde(skip)]
    visits: view::Visits,
}

impl View for Quickchats {
    const NAME: &'static str = "Quickchat";
    const DESCRIPTION: &'static str =
        "A light conversation with an agent, opened at once and named by the agent.";
    const ICON: &'static str = "icons/message-circle.svg";
    const TAKES: &'static [&'static str] = &["ducktape-industries/quickchat/quickchat"];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        Capability::Store,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(620.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.open(words::route_of(&route), cx);
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| {
                view.visits.returned();
                let place = String::from_utf8(place).unwrap_or_default();
                view.open(words::route_of(&place), cx);
            },
        );
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = words::item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session.chain_id, session.account, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow_reads::<quickchat_contract::Contract>(
            &[&mine()],
            |view, change, cx| match change {
                Ok(change) => view.heard(change, cx),
                Err(refused) => cx.log_refused("quickchat's changes", &refused),
            },
        )
        .detach();
        self.reread(cx);
        self.read_list(cx);
    }
}

export_view!(Quickchats);

/// The query whose tables hold every row this view and its notifier show.
pub(crate) fn mine() -> quickchat_contract::ask::Mine {
    quickchat_contract::ask::Mine {
        account: 0,
        page: quickchat_contract::PageRequest::every(),
    }
}

impl Quickchats {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.quickchat,
            |view, cx| read_quickchat(cx.host(), view.opened),
            Self::reread,
        );
    }

    fn seated(&mut self, chain: String, account: Option<u64>, cx: &mut Context<Self>) {
        self.chain = Some(chain);
        if self.account != account {
            self.account = account;
            self.read_list(cx);
            self.read_agents(cx);
            self.look(cx);
        }
        cx.notify();
    }

    fn read_list(&mut self, cx: &mut Context<Self>) {
        self.due.clear();
        self.refreshing = None;
        let Some(account) = self.account else {
            self.listed = None;
            return;
        };
        let host = cx.host();
        let page = move |after| {
            let host = host.clone();
            async move {
                let page = quickchat_contract::PageRequest { after, limit: None };
                let mine = host
                    .query(quickchat_contract::ask::Mine { account, page })
                    .await?;
                Ok((mine.items, mine.next))
            }
        };
        let by_number = |row: &QuickchatRow| row.id;
        let listed =
            Paged::newest_first(page, by_number, |view: &mut Self| view.listed.as_mut(), cx);
        self.listed = Some(listed);
    }

    fn read_agents(&mut self, cx: &mut Context<Self>) {
        self.agents = Agents::Unread;
        self.kept = None;
        self.keeping = None;
        self.reading_agents = None;
        let Some(account) = self.account else {
            return;
        };
        let kept = cx.store().get::<u64>(AGENT);
        self.keeping = Some(cx.land(kept, |view, kept, cx| {
            view.keeping = None;
            match kept {
                Ok(kept) => view.kept = kept,
                Err(refused) => cx.log_refused("the quickchat agent kept here", &refused),
            }
            cx.notify();
        }));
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
        self.reading_agents = Some(cx.land(read, |view, read, cx| {
            view.reading_agents = None;
            view.agents = match read {
                Ok(agents) => Agents::Read(agents),
                Err(refused) => Agents::Refused(refused.message),
            };
            cx.notify();
        }));
    }

    fn heard(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        self.look(cx);
        let Some(change) = change else {
            if let Some(listed) = &mut self.listed {
                listed.reread(cx);
            }
            return self.reread(cx);
        };
        let written = quickchat_contract::view::written(&change.keys, self.account);
        if self
            .opened
            .is_some_and(|opened| written.rows.contains(&opened))
        {
            self.reread(cx);
        }
        let held: BTreeSet<u64> = (self.listed.iter())
            .flat_map(|listed| listed.rows().iter().map(|row| row.id))
            .collect();
        self.due.extend(written.listed);
        self.due.extend(written.rows.intersection(&held));
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let idle = self.refreshing.is_none() & !self.due.is_empty();
        if !idle {
            return;
        }
        let due = std::mem::take(&mut self.due);
        let host = cx.host();
        let read = async move {
            let mut rows = Vec::new();
            for quickchat in due {
                let row = host
                    .query(quickchat_contract::ask::Quickchat { quickchat })
                    .await;
                rows.push((quickchat, row));
            }
            Ok::<_, Error>(rows)
        };
        self.refreshing = Some(cx.land(read, |view, read, cx| view.refreshed(read, cx)));
    }

    fn refreshed(&mut self, read: Result<Refreshed, Error>, cx: &mut Context<Self>) {
        self.refreshing = None;
        for (quickchat, row) in read.unwrap_or_default() {
            match (row, self.listed.as_mut()) {
                (Ok(row), Some(listed)) => {
                    listed.put(|held| held.id == quickchat, row, cx);
                }
                (Ok(_), None) => {}
                (Err(refused), _) => cx.log_refused("a quickchat's row", &refused),
            }
        }
        self.refresh(cx);
    }

    fn open(&mut self, quickchat: Option<u64>, cx: &mut Context<Self>) {
        if self.opened != quickchat {
            self.opened = quickchat;
            self.renaming = false;
            self.failed = None;
            self.choosing = false;
            *self.quickchat = Loadable::Idle;
            self.reread(cx);
        }
        cx.notify();
    }

    fn shown(&self) -> Option<&Shown> {
        match &*self.quickchat {
            Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
            _ => None,
        }
    }

    fn askable(&self) -> &[AskableAgent] {
        match &self.agents {
            Agents::Read(agents) => agents,
            Agents::Unread | Agents::Refused(_) => &[],
        }
    }

    fn chosen(&self) -> Option<u64> {
        if self.keeping.is_some() {
            return None;
        }
        let agents = self.askable();
        let askable = |kept: &u64| agents.iter().any(|listed| listed.agent == *kept);
        let kept = self.kept.filter(askable);
        kept.or_else(|| agents.first().map(|listed| listed.agent))
    }

    fn agent_named(&self, agent: u64) -> String {
        let named = (self.askable().iter()).find(|listed| listed.agent == agent);
        match named {
            Some(listed) => listed.name.clone(),
            None => words::account(agent),
        }
    }

    fn toggle_choosing(&mut self, cx: &mut Context<Self>) {
        self.choosing = !self.choosing;
        cx.notify();
    }

    fn choose(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.choosing = false;
        self.keeping = None;
        self.kept = Some(agent);
        cx.store().set(AGENT, &agent);
        cx.notify();
    }

    fn asking(&self) -> &Asking {
        let asking = self.account.and_then(|account| self.asking.get(&account));
        asking.unwrap_or(&Asking::Idle)
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        if self.asking().sending() {
            return;
        }
        let landed = Self::landed(account);
        if self.asking().question().is_some() {
            return quickchat_ask::again(self, Self::asking_of(account), landed, cx);
        }
        let text = self.draft.text().trim().to_owned();
        let Some(agent) = self.chosen().filter(|_| !text.is_empty()) else {
            return;
        };
        self.asking.entry(account).or_default();
        quickchat_ask::ask(self, Self::asking_of(account), agent, text, landed, cx);
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        if let Some(account) = self.account {
            quickchat_ask::look(self, Self::asking_of(account), Self::landed(account), cx);
        }
    }

    fn asking_of(account: u64) -> impl Fn(&mut Self) -> Option<&mut Asking> + 'static {
        move |view| view.asking.get_mut(&account)
    }

    fn landed(account: u64) -> impl FnOnce(&mut Self, &str, Asked, &mut Context<Self>) + 'static {
        move |view, text, asked, cx| view.asked(account, text, asked, cx)
    }

    fn asked(&mut self, account: u64, text: &str, asked: Asked, cx: &mut Context<Self>) {
        let elsewhere = self.opened.is_some() | (self.account != Some(account));
        match asked {
            Asked::Opened(quickchat) => {
                self.asking.remove(&account);
                if self.draft.text().trim() == text {
                    self.draft.reset("");
                }
                if !elsewhere {
                    self.open(Some(quickchat), cx);
                }
            }
            Asked::Refused(why) if elsewhere => {
                self.failed = Some(words::not_asked(text, &why));
            }
            Asked::Refused(_) | Asked::InDoubt => {}
        }
        cx.notify();
    }

    fn start_renaming(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown() else {
            return;
        };
        let named = shown.named.clone().unwrap_or_default();
        self.name.reset(&named);
        self.renaming = true;
        self.failed = None;
        cx.notify();
    }

    fn stop_renaming(&mut self, cx: &mut Context<Self>) {
        self.renaming = false;
        self.failed = None;
        cx.notify();
    }

    fn rename(&mut self, cx: &mut Context<Self>) {
        let title = self.name.text().trim().to_owned();
        let Some(quickchat) = self.opened else {
            return;
        };
        let nothing_to_send = title.is_empty() | self.submitting.is_some();
        if nothing_to_send {
            return;
        }
        let named = self.shown().and_then(|shown| shown.named.as_deref());
        let unchanged = named == Some(title.as_str());
        if unchanged {
            return self.stop_renaming(cx);
        }
        let op = quickchat_contract::Op::Retitle { quickchat, title };
        let submit = cx.host().ask::<Submit<quickchat_contract::Contract>>(op);
        self.submitting = Some(cx.land(submit, |view, answer, cx| {
            view.submitting = None;
            match design::failure(&answer) {
                None => {
                    view.renaming = false;
                    view.reread(cx);
                }
                Some(said) => view.failed = Some(said),
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn talk_link(&self) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let at = conversations_contract::Address {
            resource: quickchat_contract::resource(quickchat_contract::PROGRAM, self.opened?),
            anchor: Vec::new(),
        };
        let path = conversations_contract::link::path(&at, None);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(chain, conversations_contract::PROGRAM, &path)
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        let title = match (self.opened, self.shown()) {
            (Some(_), Some(shown)) => shown.title().to_owned(),
            (_, _) => Self::NAME.to_owned(),
        };
        if self.title.as_deref() != Some(title.as_str()) {
            cx.host().notify::<HostTitle>(title.clone());
            self.title = Some(title);
        }
        let showing = self.opened.map(|id| id.to_string()).unwrap_or_default();
        let depth = usize::from(self.opened.is_some());
        self.visits.settle(depth, showing.clone().into_bytes(), cx);
        if self.showing.as_ref() != Some(&showing) {
            cx.host().notify::<HostShowing>(showing.clone());
            self.showing = Some(showing);
        }
    }

    fn agent(&mut self, agent: u64, cx: &mut Context<Self>) -> String {
        let named = self
            .agent_name
            .as_ref()
            .filter(|(account, _)| *account == agent);
        if let Some((_, name)) = named {
            return words::agent(agent, name.as_deref());
        }
        let asking_already = self.naming.is_some();
        if !asking_already {
            let read = cx
                .host()
                .query(identity_contract::ask::Profile { number: agent });
            self.naming = Some(cx.land(read, move |view, profile, cx| {
                view.naming = None;
                let name = profile.ok().flatten().map(|profile| profile.name);
                view.agent_name = Some((agent, name));
                cx.notify();
            }));
        }
        words::agent(agent, None)
    }
}

type Refreshed = Vec<(u64, Result<Option<QuickchatRow>, Error>)>;

async fn read_quickchat(host: Host, opened: Option<u64>) -> Result<Option<Shown>, Error> {
    let Some(quickchat) = opened else {
        return Ok(None);
    };
    let row = host
        .query(quickchat_contract::ask::Quickchat { quickchat })
        .await?;
    Ok(row.map(|row| Shown {
        id: row.id,
        agent: row.agent,
        named: row.title.map(|title| title.text),
    }))
}
