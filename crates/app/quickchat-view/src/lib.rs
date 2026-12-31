//! Quickchat: the circle over every screen, the history or a talk whole on a page, and the notifier.
//! The reader picks an agent (`asking`) and opens the talk going with it or begins one (`going`).
//! Conversations-view draws every conversation.

#[macro_use(say)]
extern crate view as _;

mod agent;
mod asking;
mod card;
mod circle;
mod going;
mod history;
mod kept;
mod listed;
mod lists;
mod offered;
mod readers;
mod render;
mod seal;
mod talk;
#[cfg(test)]
mod tests;
mod words;

use conversations_sealed::talk as agent_talk;
use conversations_sealed::talk::Waits;
use encryption_role::device::Keys;
use question_view::{Asked, Asking};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use view::Ended;
use view::accounts::{Accounts, Principal, Read};
use view::methods::{ChainHeads, HostRandom, HostRoute, KeyState, OverAll, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;

pub use lists::QuickchatLists;
view::export_notifier!(QuickchatLists);

/// The quickchat as the header shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shown {
    pub(crate) id: u64,
    pub(crate) agent: u64,
    pub(crate) named: Option<String>,
    /// The name or the line we read it from is encrypted.
    #[serde(default)]
    pub(crate) sealed: bool,
    /// The versions of its key that its name is under and this device has not yet.
    #[serde(default)]
    pub(crate) shut: BTreeSet<u32>,
}

/// The open quickchat's new name, from its box opening to the name's end: opening another
/// quickchat puts it away.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Rename {
    pub(crate) name: TextField,
    opened_as: String,
    /// Once typed under a lock this name can only be saved under one.
    sealed: bool,
    #[serde(skip)]
    pub(crate) stands: Naming,
}

#[derive(Default)]
pub(crate) enum Naming {
    #[default]
    Typed,
    Sent(Rc<()>),
    Refused(String),
}

impl Rename {
    fn type_again(&mut self) {
        if let Naming::Refused(_) = self.stands {
            self.stands = Naming::Typed;
        }
    }

    pub(crate) fn is_sent(&self) -> bool {
        matches!(self.stands, Naming::Sent(_))
    }

    fn is_refused(&self) -> bool {
        matches!(self.stands, Naming::Refused(_))
    }

    fn went_as(&self, sent: &Rc<()>) -> bool {
        matches!(&self.stands, Naming::Sent(held) if Rc::ptr_eq(held, sent))
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Quickchats {
    opened: Option<u64>,
    #[serde(skip)]
    goes_on: bool,
    quickchat: Reread<Option<Shown>>,
    rename: Option<Rename>,
    told: Option<String>,
    /// Whether `told` holds a name its reader typed whose box is gone, so nothing else here does.
    holds_what_they_wrote: bool,
    draft: TextField,
    asking: BTreeMap<u64, Asking>,
    records: view::unsent::Records,
    /// What keeps this network's conversations.
    pub(crate) talks: view::Seat,
    agents: view::Seat,
    whose: view::Whose,
    circle: circle::Circle,
    history: history::History,
    /// Where the host says the place over every screen is; what this view is waits for it.
    #[serde(skip)]
    over_all: Option<OverAll>,
    /// A route heard before that was known.
    #[serde(skip)]
    unopened_route: Option<String>,
    #[serde(skip)]
    key: Option<KeyState>,
    /// Whether a link's card frames it, cut off at the card's edge.
    #[serde(skip)]
    in_a_card: bool,
    #[serde(skip)]
    framing_heard: bool,
    #[serde(skip)]
    chain: Option<String>,
    runs_as: String,
    #[serde(skip)]
    account: Option<u64>,
    #[serde(skip)]
    offered: offered::Offered,
    #[serde(skip)]
    going: going::Going,
    #[serde(skip)]
    seal: seal::Seal,
    /// The keys that names and the search of messages wait for.
    #[serde(skip)]
    history_keys: Waits,
    #[serde(skip)]
    to_ask: Option<u64>,
    #[serde(skip)]
    picking: Option<asking::Picking>,
    #[serde(skip)]
    picked: agent::Picked,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    results: design::Results,
}

impl View for Quickchats {
    const NAME: &'static str = crate::sentences::quickchat.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/message-circle.svg";
    const TAKES: &'static [&'static str] = &["ducktape-industries/quickchat/quickchat"];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        Capability::Store,
        // the picture of the agent it is asked of
        Capability::Blob,
        // the words of an encrypted quickchat, and the keys they are under
        Capability::Key,
        Capability::Device,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.routed(route, cx),
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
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
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.key = Some(key);
                cx.notify();
            }
            Err(refused) => cx.log_refused("this device's key", &refused),
        })
        .detach();
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |view| &mut view.talks,
            |_, _| {},
        );
        cx.follow_seat(self, agents_trait::NAME, |view| &mut view.agents, |_, _| {});
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refused) => cx.log_refused("the network's time", &refused),
        })
        .detach();
        self.hear_what_frames_it(cx);
        self.follow_the_circle(cx);
        view::unsent::Records::follow(cx);
        self.reread(cx);
        cx.observe_self(|view, window, cx| view.settle(window, cx))
            .detach();
    }
}

export_view!(Quickchats);

impl Quickchats {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.quickchat,
            |view, cx| read_quickchat(cx.host(), view.runs_as.clone(), view.opened),
            Self::reread,
        );
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let is_the_first = self.chain.is_none();
        let runs_as = session.runs_as(quickchat_contract::PROGRAM);
        let changed = !self.runs_as.is_empty() && self.runs_as != runs_as;
        let somebody_else = self.whose.changes(&session) || changed;
        if somebody_else {
            self.records.starts_anew();
            self.draft.reset("");
            self.asking.clear();
            self.history = history::History::default();
            self.quickchat = Reread::default();
            self.goes_on = false;
            self.rename = None;
            self.told = None;
            self.results = design::Results::default();
            self.holds_what_they_wrote = false;
        }
        if somebody_else || is_the_first {
            self.chain = Some(session.chain_id.clone());
            self.runs_as = runs_as.to_owned();
            self.reread(cx);
            cx.notify();
        }
        self.follow_pick(&session, cx);
        let is_the_same = !somebody_else && self.account == session.account;
        if is_the_same && !is_the_first {
            return;
        }
        self.account = session.account;
        self.to_ask = None;
        self.picking = None;
        self.going = going::Going::default();
        self.leave_reader(cx);
        self.history_keys = Waits::default();
        self.seat_the_circle(is_the_first, cx);
        self.read_history(cx);
        self.offered = offered::Offered::default();
        self.look(cx);
        cx.notify();
    }

    pub(crate) fn nobody(&self) -> Option<Nobody> {
        Nobody::of(self.chain.as_deref()?, self.account, self.key.as_ref())
    }

    fn open(&mut self, quickchat: Option<u64>, cx: &mut Context<Self>) {
        let listed = quickchat.and_then(|id| self.history.shown(id));
        self.open_as(quickchat, listed, cx);
    }

    /// Opens a quickchat under what is `known` of it here, while it is read as it stands now.
    fn open_as(&mut self, quickchat: Option<u64>, known: Option<Shown>, cx: &mut Context<Self>) {
        self.to_ask = None;
        if self.opened != quickchat {
            self.opened = quickchat;
            self.goes_on = false;
            self.rename = None;
            self.told = None;
            self.picking = None;
            self.quickchat = match known {
                Some(known) => Loadable::Ready(Some(known)).into(),
                None => Reread::default(),
            };
            self.reread(cx);
        }
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => {
                self.visits.replaces();
                self.open(None, cx);
            }
            false => self.visits.back(cx),
        }
    }

    /// From a quickchat a link or a return landed on to the list, as a visit of its own: Back returns here.
    fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.open(None, cx);
    }

    fn shown(&self) -> Option<&Shown> {
        match &*self.quickchat {
            Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
            _ => None,
        }
    }

    fn is_being_read(&self) -> bool {
        matches!(&*self.quickchat, Loadable::Idle | Loadable::Loading(_))
    }

    fn agent_named(&self, agent: u64) -> Option<String> {
        let named = self.offered.named(agent);
        let named = named.map(|listed| listed.name.clone());
        named.or_else(|| self.answers(agent))
    }

    /// What a quickchat is called on the screen.
    pub(crate) fn title_of(&self, shown: &Shown) -> String {
        let named = shown.named.clone();
        named.unwrap_or_else(|| self.title_unnamed(shown.agent))
    }

    /// What one is called that has no name, or none that opens on this device.
    pub(crate) fn title_unnamed(&self, agent: u64) -> String {
        match self.agent_named(agent) {
            Some(name) => words::quickchat_with(&name),
            None => say!(new_quickchat).to_owned(),
        }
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
        if let Some(agent) = self.agent_asked() {
            let landed = Self::landed(account, agent);
            return question_view::again(
                self,
                Self::asking_of(account),
                question_view::Talk::Going,
                landed,
                cx,
            );
        }
        let text = self.draft.text().trim().to_owned();
        let Some(agent) = self.chosen().filter(|_| !text.is_empty()) else {
            return;
        };
        self.asking.entry(account).or_default();
        let landed = Self::landed(account, agent);
        let asking = Self::asking_of(account);
        question_view::ask(
            self,
            asking,
            (agent, question_view::Talk::Going),
            text,
            landed,
            cx,
        );
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        if let Some((account, agent)) = self.account.zip(self.agent_asked()) {
            let landed = Self::landed(account, agent);
            question_view::look(self, Self::asking_of(account), landed, cx);
        }
    }

    fn agent_asked(&self) -> Option<u64> {
        self.asking().question().map(|question| question.agent)
    }

    /// Whom the question goes to, or went to where its answer is missing.
    pub(crate) fn asks_whom(&self) -> Option<u64> {
        self.agent_asked().or_else(|| self.chosen())
    }

    /// The question as it went out, else as it is written.
    pub(crate) fn words_asked(&self) -> String {
        let sent = self.asking().question();
        sent.map_or_else(|| self.draft.text(), |question| question.text.clone())
    }

    fn asking_of(account: u64) -> impl Fn(&mut Self) -> Option<&mut Asking> + 'static {
        move |view| view.asking.get_mut(&account)
    }

    fn landed(
        account: u64,
        agent: u64,
    ) -> impl FnOnce(&mut Self, &str, Asked, &mut Context<Self>) + 'static {
        move |view, text, asked, cx| view.asked((account, agent), text, asked, cx)
    }

    fn asked(
        &mut self,
        (account, agent): (u64, u64),
        text: &str,
        asked: Asked,
        cx: &mut Context<Self>,
    ) {
        let asker_is_here = self.whose.account() == Some(account);
        if asker_is_here {
            self.a_question_ended();
        }
        match asked {
            Asked::Opened(opened) => {
                self.posted(account, text);
                let ours = quickchat_contract::view::of_conversation(&self.runs_as, &opened.at);
                let Some(quickchat) = ours else {
                    let link = self.chain.as_deref().and_then(|chain| opened.link(chain));
                    if let Some(link) = link.filter(|_| asker_is_here) {
                        cx.host().open_link(&link);
                    }
                    cx.notify();
                    return;
                };
                let asked_in_the_circle = asker_is_here & self.is_the_circle();
                if asked_in_the_circle {
                    self.asked_in_the_circle((quickchat, agent), text, cx);
                } else if asker_is_here && self.opened.is_none() {
                    self.results.say(say!(sent));
                    let known = self.history.shown(quickchat);
                    let known = known.unwrap_or_else(|| Shown {
                        id: quickchat,
                        agent,
                        named: words::title_of(text),
                        ..Shown::default()
                    });
                    self.open_as(Some(quickchat), Some(known), cx);
                    self.goes_on = true;
                }
            }
            Asked::Refused(why) if asker_is_here && self.opened.is_some() => {
                self.told = Some(words::not_asked(text, &why));
                self.holds_what_they_wrote = false;
            }
            Asked::Refused(_) => {}
            Asked::InDoubt => self.look(cx),
        }
        cx.notify();
    }

    fn posted(&mut self, account: u64, text: &str) {
        self.asking.remove(&account);
        if (self.whose.account() == Some(account)) & (self.draft.text().trim() == text) {
            self.draft.reset("");
        }
    }

    fn start_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(shown), Some(sealed)) = (self.shown(), self.seals_a_name()) else {
            return;
        };
        let named = shown.named.clone().unwrap_or_default();
        let mut rename = Rename {
            opened_as: named.clone(),
            sealed,
            ..Rename::default()
        };
        rename.name.reset(&named);
        self.rename = Some(rename);
        self.told = None;
        window.focus(render::NAME);
        cx.notify();
    }

    fn dismiss_refused(&mut self, cx: &mut Context<Self>) {
        match self.rename.as_mut().filter(|rename| rename.is_refused()) {
            Some(rename) => rename.type_again(),
            None => self.told = None,
        }
        cx.notify();
    }

    fn stop_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rename = None;
        self.told = None;
        window.focus(render::TITLE);
        cx.notify();
    }

    fn send_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(quickchat), Some(rename)) = (self.opened, self.rename.as_ref()) else {
            return;
        };
        let Some(sealed) = self.seals_a_name() else {
            return;
        };
        let title = rename.name.text().trim().to_owned();
        let nothing_to_send = title.is_empty() | rename.is_sent();
        if nothing_to_send {
            return;
        }
        let is_as_opened = rename.opened_as.trim() == title;
        let named = self.shown().and_then(|shown| shown.named.as_deref());
        let is_named_so = named == Some(title.as_str());
        if is_as_opened | is_named_so {
            return self.stop_renaming(window, cx);
        }
        let Some(sender) = self.account else {
            return;
        };
        let at = quickchat_contract::resource(&self.runs_as, quickchat);
        let sent = Rc::new(());
        if let Some(rename) = self.rename.as_mut() {
            rename.stands = Naming::Sent(sent.clone());
        }
        let (host, whose) = (cx.host(), self.whose.clone());
        cx.spawn(async move |this, cx| {
            let named = title.clone();
            let answer = match names(&host, (quickchat, &at), sender, title, sealed).await {
                Ok(op) => {
                    let here = this.update(cx, |view, cx| {
                        if view.whose != whose || view.runs_as != at.program {
                            return false;
                        }
                        if view.account == Some(sender) {
                            return true;
                        }
                        if let Some(rename) =
                            view.rename.as_mut().filter(|rename| rename.went_as(&sent))
                        {
                            rename.stands = Naming::Refused(say!(session_changed).to_owned());
                            cx.notify();
                        }
                        false
                    });
                    if !matches!(here, Ok(true)) {
                        return;
                    }
                    let sent = host.ask::<Submit<quickchat_contract::Contract>>(op);
                    sent.await
                }
                Err(refused) => Err(refused),
            };
            let ended = host.ended(quickchat_contract::PROGRAM, answer).await;
            let _ = this.update(cx, |view, cx| {
                if view.runs_as == at.program {
                    view.renamed(&whose, &sent, &named, &ended, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn renamed(
        &mut self,
        whose: &view::Whose,
        sent: &Rc<()>,
        name: &str,
        ended: &Ended,
        cx: &mut Context<Self>,
    ) {
        let said = design::ended(ended);
        match (
            self.rename.as_mut().filter(|rename| rename.went_as(sent)),
            said,
        ) {
            (Some(_), None) => {
                self.rename = None;
                self.results.say(words::renamed(name));
            }
            (Some(rename), Some(said)) => rename.stands = Naming::Refused(said),
            (None, Some(said)) if self.whose == *whose && self.opened.is_some() => {
                self.told = Some(words::not_renamed(name, &said));
                self.holds_what_they_wrote = true;
            }
            (None, _) => return,
        }
        cx.notify();
    }

    pub(crate) fn agents_link(&self) -> Option<String> {
        let path = [agents_trait::link::AGENTS];
        ducklink::mint(self.chain.as_deref()?, self.agents.program()?, &path)
    }

    pub(crate) fn show_agents(&self, cx: &mut Context<Self>) {
        if let Some(link) = self.agents_link() {
            cx.host().open_link(&link);
        }
    }

    fn link_to(&self, quickchat: u64) -> Option<String> {
        let chain = self.chain.as_ref()?;
        ducklink::mint(chain, &self.runs_as, &[&quickchat.to_string()])
    }

    fn talk_at(&self, quickchat: u64) -> messaging_trait::Address {
        messaging_trait::Address::of(quickchat_contract::resource(&self.runs_as, quickchat))
    }

    fn talk_link(&self, quickchat: u64) -> Option<String> {
        let at = self.talk_at(quickchat);
        view::talk::link_to(self.chain.as_ref()?, self.talks.program()?, &at, None)
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let erased = matches!(self.asking(), Asking::Refused(_)) & self.draft.is_blank();
        if let Some(account) = self.account.filter(|_| erased) {
            self.asking.remove(&account);
        }
        match self.over_all {
            None => return,
            Some(OverAll::Here { .. }) => {
                self.follow_offered(cx);
                return self.settle_the_circle(window, cx);
            }
            Some(OverAll::Elsewhere) => {}
            Some(OverAll::Nowhere) => {
                self.follow_offered(cx);
                self.follow_the_page(cx);
            }
        }
        self.follow_the_seal(cx);
        self.follow_the_search(cx);
        self.follow_the_name(cx);
        let read = self
            .shown()
            .filter(|shown| !shown.sealed || shown.named.is_some())
            .map(|shown| self.title_of(shown));
        let title = match self.opened {
            Some(_) => read.unwrap_or_default(),
            None => say!(quickchat).to_owned(),
        };
        cx.set_title(title);
        self.visits.settle(self.where_it_stands(), cx);
        cx.set_showing(self.showing());
    }

    fn follow_the_name(&mut self, cx: &mut Context<Self>) {
        if self.seals_a_name() == Some(true)
            && let Some(rename) = &mut self.rename
        {
            rename.sealed = true;
        }
        let Some(shown) = self.shown().filter(|shown| !shown.shut.is_empty()) else {
            return;
        };
        let at = quickchat_contract::resource(&self.runs_as, shown.id);
        let lacked = shown.shut.clone();
        self.history_keys.wait(
            &at,
            &lacked,
            |view| &mut view.history_keys,
            Self::key_here,
            cx,
        );
    }

    fn showing(&self) -> String {
        self.opened.map(|id| id.to_string()).unwrap_or_default()
    }

    fn where_it_stands(&self) -> view::Stands {
        let depth = usize::from(self.opened.is_some());
        view::Stands::page(depth, self.showing())
    }

    /// Who answers here: nothing while its name is being read, and its number once no name comes.
    fn answers(&self, agent: u64) -> Option<String> {
        let names = self.accounts.names();
        let is_coming = matches!(names.read(agent), Read::Coming);
        let is_awaited = is_coming && self.accounts.refused().is_none();
        let name = || names.name(&Principal::Account(agent)).map(str::to_owned);
        (!is_awaited).then(|| name().unwrap_or_else(|| words::account(agent)))
    }

    fn agent(&self, agent: u64) -> String {
        let name = self.answers(agent);
        name.as_deref().map(words::with).unwrap_or_default()
    }
}

async fn read_quickchat(
    host: Host,
    runs_as: String,
    opened: Option<u64>,
) -> Result<Option<Shown>, Error> {
    let Some(quickchat) = opened else {
        return Ok(None);
    };
    let row = host
        .query(quickchat_contract::ask::Quickchat { quickchat })
        .await?;
    let rows = Vec::from_iter(row);
    Ok(listed::shown(&host, &runs_as, &rows).await?.pop())
}

/// What gives a quickchat its name: encrypted, where what is said in it is.
async fn names(
    host: &Host,
    (quickchat, at): (u64, &messaging_trait::Resource),
    sender: u64,
    name: String,
    sealed: bool,
) -> Result<quickchat_contract::Op, Error> {
    use quickchat_contract::Op;
    if !sealed && !agent_talk::is_encrypted(host, at).await? {
        let title = name;
        return Ok(Op::Retitle { quickchat, title });
    }
    let drawn = host.ask::<HostRandom>(8).await?;
    let item: String = drawn.iter().map(|byte| format!("{byte:02x}")).collect();
    let keys = Keys(host.clone());
    let words = agent_talk::named(host, &keys, (at, sender), (&item, &name)).await;
    let words = words?;
    Ok(Op::Name { quickchat, words })
}

view::sentences!();
