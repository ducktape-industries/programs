//! AI accounts: the accounts of AI providers the network's nodes serve agents with, as model's Status tells
//! them: each one's standing, how much of it is left and its place in its provider's order. The view that keeps
//! the agents frames it as a tab of its own, and a link opens it by itself (`layout`). `accounts` reads them,
//! `at_work` which of them answer now, `sifted` picks and sorts those shown, `form` writes them, `linked` opens
//! the form a link names, `login` asks which login one is, `ui` draws. With no page open, `notifier` tells the
//! words of what this person's agents ask in their encrypted talks (`talks`).

#[macro_use(say)]
extern crate view as _;

mod accounts;
mod at_work;
mod form;
mod linked;
mod login;
mod notifier;
mod sifted;
mod talks;
#[cfg(test)]
mod tests;
mod ui;
mod unseen;
mod words;

use serde::{Deserialize, Serialize};
use view::Entity;
use view::accounts::Accounts;
use view::methods::{ChainHeads, FrameLayout, HostRoute, Session};
use view::prelude::*;

use accounts::{Press, Served};
use at_work::AtWork;
use form::{AskedBy, Asks, Form};
use sifted::{Sifted, Sort};
use unseen::News;
use words::{Stand, Told};

pub(crate) const MENU: &str = "account-menu";

const KEPT: &str = "logins";

type Kept = Vec<(model_contract::Registered, String)>;

/// What a menu stands under: one account's acts, or a choice of how the accounts are shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MenuOf {
    Row(model_contract::Registered),
    Sort,
    Adder,
}

impl MenuOf {
    pub(crate) fn opener(&self) -> SharedString {
        match self {
            MenuOf::Row(account) => SharedString::from(format!("account-more-{}", key(account))),
            MenuOf::Sort => "accounts-sort".into(),
            MenuOf::Adder => "accounts-adder".into(),
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            MenuOf::Row(_) => say!(account_actions),
            MenuOf::Sort => say!(order),
            MenuOf::Adder => say!(added_by),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Menu {
    pub of: MenuOf,
    pub at: Option<Bounds<Pixels>>,
    pub active: usize,
}

pub(crate) struct Item {
    pub slug: String,
    pub word: String,
    pub act: Act,
    pub is_danger: bool,
    /// Whether it is the one picked, of a menu that is a choice.
    pub picked: Option<bool>,
}

impl Item {
    fn on(
        account: &model_contract::Registered,
        slug: &str,
        word: &'static str,
        act: RowAct,
    ) -> Item {
        Item {
            slug: slug.to_owned(),
            word: word.to_owned(),
            act: Act::On(account.clone(), act),
            is_danger: matches!(act, RowAct::Remove),
            picked: None,
        }
    }

    fn choice(slug: String, word: String, act: Act, is_picked: bool) -> Item {
        Item {
            slug,
            word,
            act,
            is_danger: false,
            picked: Some(is_picked),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    On(model_contract::Registered, RowAct),
    Sort(Sort),
    Adder(Option<u64>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RowAct {
    Rename,
    Email,
    Up,
    Down,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    Provider,
    Node,
}

pub(crate) struct Picking {
    pub picked: Picked,
    pub over: Option<Bounds<Pixels>>,
    pub active: usize,
}

pub(crate) struct Login {
    pub account: model_contract::Registered,
    pub shown: login::Shown,
    asking: Option<Task<()>>,
}

/// The presses on a row that are answered there: how many are on their way, and why one was refused.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OnRow {
    pub account: model_contract::Registered,
    pub sent: usize,
    pub refused: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Models {
    #[serde(default, skip_serializing_if = "form::is_passing")]
    form: Option<Entity<Form>>,
    #[serde(default)]
    sifted: Sifted,
    #[serde(skip)]
    at_work: Option<Entity<AtWork>>,
    /// The network's time, followed while the page is drawn.
    #[serde(skip)]
    clock: Option<Task<()>>,
    /// How each account stood as it was drawn last, so one that comes to stand another way is marked.
    #[serde(skip)]
    stood: design::Moves<String, Stand>,
    #[serde(skip)]
    problem: Option<String>,
    #[serde(skip)]
    on_rows: Vec<OnRow>,
    #[serde(skip)]
    news: Option<News>,
    #[serde(skip)]
    told: design::Told,
    #[serde(skip)]
    answers: design::Answers,
    #[serde(skip)]
    served: Served,
    /// Who runs the network's computers, on whose screen one is given to model.
    #[serde(skip)]
    computers: view::Seat,
    /// Who keeps the network's agents, whose view has the accounts as one of its tabs.
    #[serde(skip)]
    agents: view::Seat,
    #[serde(skip)]
    provider: view::Seat,
    #[serde(skip)]
    account_tab: Reread<bool>,
    /// How the frame this stands in is laid out: `Flow` in another view's page, `Fill` in a pane of its own.
    #[serde(skip)]
    layout: Option<FrameLayout>,
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    me: Option<u64>,
    #[serde(skip)]
    signer: Option<Vec<u8>>,
    #[serde(skip)]
    menu: Option<Menu>,
    #[serde(skip)]
    logins: Vec<Login>,
    #[serde(skip)]
    kept_read: Option<Task<()>>,
    #[serde(skip)]
    keeping: Option<Task<()>>,
    #[serde(skip)]
    owners: Accounts,
    #[serde(skip)]
    linked: Option<linked::Linked>,
    /// What its reader reads, the most wanted first.
    #[serde(skip)]
    languages: Vec<String>,
    /// The route of a link that names nothing here, until the reader goes on.
    #[serde(skip)]
    nowhere: Option<String>,
}

pub(crate) fn registered(told: &Told) -> model_contract::Registered {
    model_contract::Registered {
        provider: told.account.provider.clone(),
        name: told.account.name.clone(),
        number: told.registration,
    }
}

pub(crate) fn key(account: &model_contract::Registered) -> String {
    format!("{}-{}", account.provider, account.name)
}

impl View for Models {
    const NAME: &'static str = crate::sentences::ai_accounts.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/gauge.svg";
    const DOORLESS: bool = true;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Chain,
        Capability::Key,
        Capability::Lane,
        Capability::Store,
        Capability::Blob,
        Capability::Clipboard,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const SHARED_LANES: &'static [&'static str] = &[model_contract::feed::NAME];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.languages = window.locale();
        self.owners = Accounts::follow(cx, |view| &mut view.owners);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.led_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        cx.follow_framing(|view, framing, cx| {
            let layout = match framing {
                Ok(framing) => framing.layout,
                Err(refusal) => {
                    cx.log_refused("what frames it", &refusal);
                    FrameLayout::Fill
                }
            };
            view.layout = Some(layout);
            view.follow_tab(cx);
            cx.notify();
        })
        .detach();
        cx.observe_drawn(Self::watch).detach();
        self.watch(true, cx);
        let computers = abi::role::HALO;
        cx.follow_seat(self, computers, |view| &mut view.computers, |_, _| {});
        let agents = agents_trait::NAME;
        cx.follow_seat(self, agents, |view| &mut view.agents, Self::follow_tab);
        let provider = harness_provider_trait::NAME;
        cx.follow_seat(self, provider, |view| &mut view.provider, Self::follow_tab);
        self.read_accounts(cx);
    }
}

export_view!(Models);
view::export_notifier!(notifier::TellsTalks);

impl Models {
    fn tab_path(&self) -> Option<Vec<&'static str>> {
        harness_contract::in_ai_accounts(
            self.agents.program(),
            self.provider.program(),
            model_contract::PROGRAM,
            &[],
        )
    }

    fn follow_tab(&mut self, cx: &mut Context<Self>) {
        use harness_contract::account_tab;
        let alone = self.layout == Some(FrameLayout::Fill);
        let can_link = alone && self.tab_path().is_some();
        if !can_link {
            self.account_tab = Reread::default();
            return;
        }
        cx.stand(
            self,
            |view| &mut view.account_tab,
            account_tab::manifest(),
            account_tab::offered,
            |_, _| {},
        );
    }

    /// Follows what moves on its own only while somebody can see it move.
    fn watch(&mut self, is_drawn: bool, cx: &mut Context<Self>) {
        self.clock = is_drawn.then(|| {
            cx.follow::<ChainHeads>((), |view: &mut Models, head, cx| match head {
                Ok(head) => view.time_passed(head.time, cx),
                Err(refusal) => cx.log_refused("the network's time", &refusal),
            })
        });
        let at_work = match &self.at_work {
            Some(at_work) => at_work.clone(),
            None => cx.new(|_| AtWork::default()),
        };
        at_work.update(cx, |at_work, cx| at_work.drawn(is_drawn, cx));
        self.at_work = Some(at_work);
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.keeping = None;
        }
        if self.chain != session.chain_id {
            self.chain = session.chain_id;
            cx.notify();
        }
        let signer = login::unhex(&session.signer).filter(|key| !key.is_empty());
        if (self.me, &self.signer) == (session.account, &signer) {
            return;
        }
        self.me = session.account;
        self.signer = signer;
        self.logins.clear();
        self.read_kept(cx);
        self.read_accounts(cx);
        self.open_linked(cx);
        cx.notify();
    }

    pub(crate) fn told(&self, account: &model_contract::Registered) -> Option<&Told> {
        let mut held = self.served.accounts().iter();
        held.find(|held| registered(held) == *account)
    }

    pub(crate) fn on_row(&self, account: &model_contract::Registered) -> Option<&OnRow> {
        self.on_rows.iter().find(|row| row.account == *account)
    }

    /// Why a press was refused on a row that is on the page no more.
    pub(crate) fn refused_on_a_row_gone(&self) -> Option<&String> {
        let mut gone = (self.on_rows.iter()).filter(|row| self.told(&row.account).is_none());
        gone.find_map(|row| row.refused.as_ref())
    }

    pub(crate) fn dismiss_problem(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        let held = self.served.accounts();
        for row in &mut self.on_rows {
            let stands = held.iter().any(|held| registered(held) == row.account);
            if !stands {
                row.refused = None;
            }
        }
        cx.notify();
    }

    pub(crate) fn registration_of(
        &self,
        account: &model_contract::Account,
    ) -> Option<model_contract::Registered> {
        let mut held = self.served.accounts().iter();
        held.find(|held| held.account == *account).map(registered)
    }

    pub(crate) fn is_mine(&self, told: &Told) -> bool {
        self.me == Some(told.account.owner)
    }

    /// The reader alone puts this account back in use, by signing in again or with a new key.
    pub(crate) fn puts_back(&self, told: &Told) -> bool {
        let takes_a_login = told.account.kind != model_contract::Kind::None;
        takes_a_login && told.standing.stand.is_out_of_use() && self.is_mine(told)
    }

    /// The accounts this one may be moved past, up and down: its neighbours as the page shows them, so a
    /// move does what the eye sees, and none while they stand in another order than the one it changes.
    fn passes(&self, account: &model_contract::Registered) -> [Option<&str>; 2] {
        let is_in_order_of_use = self.sifted.sort == Sort::Use;
        let held = self.served.held.ready();
        let held = held.filter(|held| held.orders && is_in_order_of_use);
        let mut each = held
            .into_iter()
            .flat_map(|held| held.accounts.chunk_by(sifted::same_provider));
        let same = each.find(|same| same[0].account.provider == account.provider);
        accounts::beside(&self.shown(same.unwrap_or_default()), account)
    }

    /// Whether the node that holds this account could tell the reader which login it is, and has not yet.
    fn may_ask_its_login(&self, told: &Told) -> bool {
        let names_a_login = self.is_mine(told) && told.account.kind == model_contract::Kind::Grant;
        let shown = self.login_of(&registered(told));
        names_a_login && matches!(shown, None | Some(login::Shown::Failed(_)))
    }

    pub(crate) fn acts(&self, told: &Told) -> Vec<Item> {
        let account = registered(told);
        let [up, down] = self.passes(&account);
        let is_mine = self.is_mine(told);
        let offered = [
            (is_mine, "rename", say!(rename_ellipsis), RowAct::Rename),
            (
                self.may_ask_its_login(told),
                "email",
                say!(show_email),
                RowAct::Email,
            ),
            (up.is_some(), "up", say!(move_up), RowAct::Up),
            (down.is_some(), "down", say!(move_down), RowAct::Down),
            (is_mine, "remove", say!(remove_ellipsis), RowAct::Remove),
        ];
        let offered = offered.into_iter().filter(|(is_offered, ..)| *is_offered);
        offered
            .map(|(_, slug, word, act)| Item::on(&account, slug, word, act))
            .collect()
    }

    fn sorts(&self) -> Vec<Item> {
        let choice = |sort: Sort| {
            let is_picked = sort == self.sifted.sort;
            Item::choice(
                sort.slug().to_owned(),
                sort.word().to_owned(),
                Act::Sort(sort),
                is_picked,
            )
        };
        Sort::ALL.into_iter().map(choice).collect()
    }

    fn adder_choices(&self) -> Vec<Item> {
        let each = std::iter::once(None).chain(self.adders().into_iter().map(Some));
        let choice = |adder: Option<u64>| {
            let slug = adder.map_or_else(|| "anyone".to_owned(), |adder| adder.to_string());
            let is_picked = adder == self.sifted.adder;
            Item::choice(slug, self.added_by(adder), Act::Adder(adder), is_picked)
        };
        each.map(choice).collect()
    }

    pub(crate) fn added_by(&self, adder: Option<u64>) -> String {
        match adder {
            Some(adder) => words::added_by(adder, self.me, self.owners.names()),
            None => say!(added_by_anyone).to_owned(),
        }
    }

    pub(crate) fn items(&self, of: &MenuOf) -> Vec<Item> {
        match of {
            MenuOf::Row(account) => self
                .told(account)
                .map_or_else(Vec::new, |told| self.acts(told)),
            MenuOf::Sort => self.sorts(),
            MenuOf::Adder => self.adder_choices(),
        }
    }

    pub(crate) fn open_menu(&mut self, of: MenuOf, cx: &mut Context<Self>) {
        let items = self.items(&of);
        let picked = items.iter().position(|item| item.picked == Some(true));
        self.menu = Some(Menu {
            of,
            at: None,
            active: picked.unwrap_or_default(),
        });
        cx.notify();
    }

    pub(crate) fn place_menu(
        &mut self,
        button: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        if menu.at.is_none() {
            menu.at = Some(button);
            window.focus(MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.take() {
            window.focus(menu.of.opener());
            cx.notify();
        }
    }

    pub(crate) fn run(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_none() {
            return;
        }
        self.close_menu(window, cx);
        match act {
            Act::On(account, act) => self.run_on(account, act, cx),
            Act::Sort(sort) => self.sifted.sort = sort,
            Act::Adder(adder) => self.sifted.adder = adder,
        }
    }

    fn run_on(&mut self, account: model_contract::Registered, act: RowAct, cx: &mut Context<Self>) {
        match act {
            RowAct::Up => {
                let [up, _] = self.passes(&account);
                let passed = up.map(str::to_owned);
                if let Some(of) = passed {
                    self.leaves_its_place(&account);
                    self.ahead(&account, account.name.clone(), of, cx);
                }
            }
            RowAct::Down => {
                let [_, down] = self.passes(&account);
                let passed = down.map(str::to_owned);
                if let Some(name) = passed {
                    self.leaves_its_place(&account);
                    self.ahead(&account, name, account.name.clone(), cx);
                }
            }
            RowAct::Rename => self.start_rename(account, cx),
            RowAct::Email => {
                let node = self.told(&account).map(|told| told.account.node.clone());
                if let Some(node) = node {
                    self.ask_login(account, node, cx);
                }
            }
            RowAct::Remove => self.open_form(Asks::Remove(account), cx),
        }
    }

    fn leaves_its_place(&mut self, account: &model_contract::Registered) {
        self.news = self.place_of(account).map(|(was, _)| {
            let account = account.clone();
            News::Moved { account, was }
        });
    }

    fn ahead(
        &mut self,
        moved: &model_contract::Registered,
        name: String,
        of: String,
        cx: &mut Context<Self>,
    ) {
        let provider = moved.provider.clone();
        let ahead = model_contract::Op::Ahead { provider, name, of };
        self.write(ahead, AskedBy::Row(moved.clone()), cx);
    }

    pub(crate) fn ask_usage(
        &mut self,
        account: model_contract::Registered,
        cx: &mut Context<Self>,
    ) {
        self.write(model_contract::Op::AskUsage, AskedBy::Row(account), cx);
    }

    pub(crate) fn start_rename(
        &mut self,
        account: model_contract::Registered,
        cx: &mut Context<Self>,
    ) {
        let Some(told) = self.told(&account) else {
            return;
        };
        let opened = told.label.clone().unwrap_or_default();
        let name = TextField::new(opened.clone());
        self.open_form(Asks::Rename(account, name, opened), cx);
    }

    pub(crate) fn pick(&mut self, press: Press, cx: &mut Context<Self>) {
        self.close_picker(cx);
        self.press(press, cx);
    }

    pub(crate) fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.close_picker(cx) {
            return;
        }
        if self.form.is_some() {
            return self.close_form(cx);
        }
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn login_of(&self, account: &model_contract::Registered) -> Option<&login::Shown> {
        let held = self.logins.iter().find(|held| held.account == *account);
        held.map(|held| &held.shown)
    }

    fn show_login(
        &mut self,
        account: model_contract::Registered,
        shown: login::Shown,
        asking: Option<Task<()>>,
    ) {
        self.logins.retain(|held| held.account != account);
        self.logins.push(Login {
            account,
            shown,
            asking,
        });
    }

    pub(crate) fn ask_login(
        &mut self,
        account: model_contract::Registered,
        node: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let asking = |held: &Login| held.account == account && held.asking.is_some();
        if self.logins.iter().any(asking) {
            return;
        }
        let failed = |why: &str| (login::Shown::Failed(why.to_owned()), None);
        let placed = self.served.model_nodes.ready();
        let runs_as = placed.and_then(|placed| placed.runs_as.as_deref());
        let lane = runs_as.map(model_contract::login::lane);
        let (shown, task) = match (self.me, self.signer.clone(), lane) {
            (Some(me), Some(signer), Some(lane)) => {
                let asked = login::Asked {
                    node,
                    lane,
                    account: account.clone(),
                    me,
                    signer,
                };
                let host = cx.host();
                let work = async move { Ok::<_, Error>(login::shown(host, asked).await) };
                let key = account.clone();
                let task = cx.land(work, move |view, done, cx| {
                    let said = |error: Error| login::Shown::Failed(design::sentence(&error));
                    let shown = done.unwrap_or_else(said);
                    if let login::Shown::Named(login) = &shown {
                        view.keep_login((key.clone(), login.clone()), cx);
                    }
                    view.show_login(key, shown, None);
                    cx.notify();
                });
                (login::Shown::Asking, Some(task))
            }
            (None, ..) => failed(say!(to_see_which_login_create)),
            (_, None, _) => failed(say!(app_holds_no_key_to_sign)),
            (_, _, None) => failed(say!(still_reading_where_model_runs)),
        };
        self.news = Some(News::Login(account.clone()));
        self.show_login(account, shown, task);
        cx.notify();
    }

    fn read_kept(&mut self, cx: &mut Context<Self>) {
        self.kept_read = None;
        if self.me.is_none() {
            return;
        }
        let read = cx.store().secret_get::<Kept>(KEPT);
        let task = cx.land(read, |view, read, cx| match read {
            Ok(kept) => {
                for (account, login) in kept.unwrap_or_default() {
                    if view.login_of(&account).is_none() {
                        view.show_login(account, login::Shown::Named(login), None);
                    }
                }
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the sign-in emails kept here", &refusal),
        });
        self.kept_read = Some(task);
    }

    fn keep_login(&mut self, told: (model_contract::Registered, String), cx: &mut Context<Self>) {
        let before = self.keeping.take();
        let store = cx.store();
        self.keeping = Some(cx.spawn(async move |this, cx| {
            if let Some(before) = before {
                before.await;
            }
            let kept = async {
                let kept = store.secret_get::<Kept>(KEPT).await?;
                let mut kept = kept.unwrap_or_default();
                kept.retain(|(account, _)| *account != told.0);
                kept.push(told);
                store.secret_set(KEPT, Some(&kept)).await
            };
            if let Err(refusal) = kept.await {
                let _ = this.update(cx, |_, cx| {
                    cx.log_refused("keeping the sign-in email", &refusal);
                });
            }
        }));
    }
}

impl Render for Models {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
