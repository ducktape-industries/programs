//! Models: the model accounts the network's nodes serve agents with, as model's Status tells
//! them: each one's standing, the usage its provider told and what happened since, and its place
//! in its provider's order. `accounts` reads them, `form` writes them, `linked` opens the form a link
//! names, `login` asks which login one is, `ui` draws.

#[macro_use(say)]
extern crate view as _;

mod accounts;
mod form;
mod linked;
mod login;
#[cfg(test)]
mod tests;
mod ui;
mod unseen;
mod words;

use serde::{Deserialize, Serialize};
use view::Entity;
use view::accounts::Accounts;
use view::methods::{HostRoute, Session};
use view::prelude::*;

use accounts::{Press, Served};
use form::{AskedBy, Asks, Form};
use unseen::News;
use words::Told;

pub(crate) const MENU: &str = "account-menu";

const KEPT: &str = "logins";

type Kept = Vec<(model_contract::Registered, String)>;

pub(crate) type Item = (&'static str, &'static str, Act, bool);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowMenu {
    pub account: model_contract::Registered,
    pub at: Option<view::Point<Pixels>>,
    pub active: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Act {
    Rename,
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
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    me: Option<u64>,
    #[serde(skip)]
    signer: Option<Vec<u8>>,
    #[serde(skip)]
    menu: Option<RowMenu>,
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

pub(crate) fn more(account: &model_contract::Registered) -> SharedString {
    SharedString::from(format!("account-more-{}", key(account)))
}

impl View for Models {
    const NAME: &'static str = crate::sentences::models.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/gauge.svg";
    const GROUP: &'static str = crate::sentences::monitor.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Chain,
        Capability::Key,
        Capability::Lane,
        Capability::Store,
        Capability::Clipboard,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const SHARED_LANES: &'static [&'static str] = &[model_contract::feed::NAME];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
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
        self.read_accounts(cx);
    }
}

export_view!(Models);

impl Models {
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
        takes_a_login && words::is_out_of_use(told) && self.is_mine(told)
    }

    /// The accounts this one may be moved past, up and down.
    fn passes(&self, account: &model_contract::Registered) -> [Option<&str>; 2] {
        let held = self.served.held.ready().filter(|held| held.orders);
        held.map(|held| accounts::beside(&held.accounts, account))
            .unwrap_or_default()
    }

    pub(crate) fn acts(&self, told: &Told, touch: bool) -> Vec<Item> {
        let [up, down] = self.passes(&registered(told));
        let mut acts = Vec::new();
        let is_mine = self.is_mine(told);
        if touch & is_mine {
            acts.push(("rename", say!(rename_ellipsis), Act::Rename, false));
        }
        if up.is_some() {
            acts.push(("up", say!(move_up), Act::Up, false));
        }
        if down.is_some() {
            acts.push(("down", say!(move_down), Act::Down, false));
        }
        if is_mine {
            acts.push(("remove", say!(remove_ellipsis), Act::Remove, true));
        }
        acts
    }

    pub(crate) fn open_menu(
        &mut self,
        account: model_contract::Registered,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some(RowMenu {
            account,
            at: None,
            active: 0,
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
            menu.at = Some(button.bottom_left());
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
            window.focus(more(&menu.account));
            cx.notify();
        }
    }

    pub(crate) fn run(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.clone() else {
            return;
        };
        self.close_menu(window, cx);
        let account = menu.account;
        match act {
            Act::Up => {
                let [up, _] = self.passes(&account);
                let passed = up.map(str::to_owned);
                if let Some(of) = passed {
                    self.leaves_its_place(&account);
                    self.ahead(&account, account.name.clone(), of, cx);
                }
            }
            Act::Down => {
                let [_, down] = self.passes(&account);
                let passed = down.map(str::to_owned);
                if let Some(name) = passed {
                    self.leaves_its_place(&account);
                    self.ahead(&account, name, account.name.clone(), cx);
                }
            }
            Act::Rename => self.start_rename(account, cx),
            Act::Remove => self.open_form(Asks::Remove(account), cx),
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
