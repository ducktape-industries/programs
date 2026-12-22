//! Models: the model accounts the network's nodes serve agents with, as model's Status tells
//! them: each one's standing, the usage its provider told and what happened since, and its place
//! in its provider's order. `accounts` writes them, `login` asks which login one is, `ui` draws.
mod accounts;
mod login;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use view::methods::{Session, Submitted};
use view::prelude::*;

use accounts::{AccountsDraft, Press};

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
    Move(u64),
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

pub(crate) struct Renaming {
    pub account: model_contract::Registered,
    pub name: TextField,
}

pub(crate) struct Login {
    pub account: model_contract::Registered,
    pub shown: login::Shown,
    asking: Option<Task<()>>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Models {
    #[serde(default)]
    accounts: AccountsDraft,
    #[serde(skip)]
    me: Option<u64>,
    #[serde(skip)]
    signer: Option<Vec<u8>>,
    #[serde(skip)]
    menu: Option<RowMenu>,
    #[serde(skip)]
    picking: Option<Picking>,
    #[serde(skip)]
    search: TextField,
    #[serde(skip)]
    choices: UniformListScrollHandle,
    #[serde(skip)]
    renaming: Option<Renaming>,
    #[serde(skip)]
    removing: Option<model_contract::Registered>,
    #[serde(skip)]
    logins: Vec<Login>,
    #[serde(skip)]
    kept_read: Option<Task<()>>,
    #[serde(skip)]
    names: BTreeMap<u64, String>,
    #[serde(skip)]
    naming: BTreeSet<u64>,
}

pub(crate) fn applied(answer: Result<Submitted, Error>) -> Result<Vec<u8>, String> {
    match answer {
        Ok(Submitted::Applied { output, .. }) => Ok(output),
        answer => Err(design::failure(&answer).expect("only a landed write has no failure")),
    }
}

pub(crate) fn page(after: Option<Vec<u8>>) -> model_contract::PageRequest {
    model_contract::PageRequest {
        after,
        ..model_contract::PageRequest::every()
    }
}

pub(crate) fn registered(status: &model_contract::AccountStatus) -> model_contract::Registered {
    model_contract::Registered {
        provider: status.account.provider.clone(),
        name: status.account.name.clone(),
        number: status.registration,
    }
}

pub(crate) fn key(account: &model_contract::Registered) -> String {
    format!("{}-{}", account.provider, account.name)
}

pub(crate) fn more(account: &model_contract::Registered) -> SharedString {
    SharedString::from(format!("account-more-{}", key(account)))
}

impl View for Models {
    const NAME: &'static str = "Models";
    const DESCRIPTION: &'static str =
        "The model accounts agents are served with: each one's limits, usage and order.";
    const ICON: &'static str = "icons/gauge.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Chain,
        Capability::Key,
        Capability::Lane,
        Capability::Store,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        let status = model_contract::ask::Status { page: page(None) };
        let limits = model_contract::ask::Limits { page: page(None) };
        let order = model_contract::ask::Order {
            provider: String::new(),
        };
        let owners = model_contract::ask::Owners;
        cx.follow_reads::<model_contract::Contract>(
            &[&status, &limits, &order, &owners],
            |view, change, cx| match change {
                Ok(_) => view.read_held(cx),
                Err(refusal) => cx.log_refused("model's live heads", &refusal),
            },
        )
        .detach();
        self.read_accounts(cx);
    }
}

export_view!(Models);

impl Models {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let signer = login::unhex(&session.signer).filter(|key| !key.is_empty());
        if (self.me, &self.signer) == (session.account, &signer) {
            return;
        }
        self.me = session.account;
        self.signer = signer;
        self.logins.clear();
        self.read_kept(cx);
        self.read_accounts(cx);
        cx.notify();
    }

    pub(crate) fn held(&self) -> &[model_contract::AccountStatus] {
        let held = self.accounts.held.ready();
        held.map_or(&[][..], |held| held.accounts.as_slice())
    }

    pub(crate) fn status(
        &self,
        account: &model_contract::Registered,
    ) -> Option<&model_contract::AccountStatus> {
        self.held().iter().find(|held| registered(held) == *account)
    }

    fn moves_of(&self, account: &model_contract::Registered) -> [Option<u64>; 2] {
        let Some(held) = self.accounts.held.ready() else {
            return [None, None];
        };
        let moves = accounts::moves(&held.accounts, held.orders);
        let rows = held.accounts.iter();
        let at = rows.map(registered).position(|row| row == *account);
        at.and_then(|at| moves.get(at).copied()).unwrap_or_default()
    }

    pub(crate) fn acts(&self, status: &model_contract::AccountStatus, touch: bool) -> Vec<Item> {
        let [up, down] = self.moves_of(&registered(status));
        let mut acts = Vec::new();
        let renames = touch && self.me == Some(status.account.owner);
        if renames {
            acts.push(("rename", "Rename…", Act::Rename, false));
        }
        if let Some(at) = up {
            acts.push(("up", "Move up", Act::Move(at), false));
        }
        if let Some(at) = down {
            acts.push(("down", "Move down", Act::Move(at), false));
        }
        if self.me.is_some() {
            acts.push(("remove", "Remove…", Act::Remove, true));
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
            Act::Move(at) => {
                let press = Press::Move(account.provider, account.name, at);
                self.press_account(press, cx);
            }
            Act::Rename => self.start_rename(account, cx),
            Act::Remove => self.removing = Some(account),
        }
        cx.notify();
    }

    pub(crate) fn start_rename(
        &mut self,
        account: model_contract::Registered,
        cx: &mut Context<Self>,
    ) {
        let Some(status) = self.status(&account) else {
            return;
        };
        let name = TextField::new(status.label.clone().unwrap_or_default());
        self.renaming = Some(Renaming { account, name });
        cx.notify();
    }

    pub(crate) fn rename(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = &self.renaming else {
            return;
        };
        let label = renaming.name.text().trim().to_owned();
        let press = Press::Rename(renaming.account.clone(), label);
        self.press_account(press, cx);
    }

    pub(crate) fn remove(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.removing.clone() else {
            return;
        };
        self.press_account(Press::Remove(account.provider, account.name), cx);
    }

    pub(crate) fn covered(&self) -> bool {
        let asked = [self.removing.is_some(), self.renaming.is_some()];
        asked.contains(&true) || self.accounts.shown
    }

    pub(crate) fn toggle_picker(
        &mut self,
        picked: Picked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.picking.as_ref().map(|picking| picking.picked);
        if open == Some(picked) {
            return self.close_picker(window, cx);
        }
        let draft = &self.accounts;
        let place = match picked {
            Picked::Provider => {
                let picked = draft.offered().map(|offered| offered.provider.clone());
                let providers = draft.providers();
                providers
                    .iter()
                    .position(|at| Some(&at.provider) == picked.as_ref())
            }
            Picked::Node => {
                let chosen = draft.chosen_node();
                draft
                    .nodes()
                    .iter()
                    .position(|node| Some(node) == chosen.as_ref())
            }
        };
        let active = place.unwrap_or_default();
        self.search.reset("");
        self.choices.scroll_to_item(active, ScrollStrategy::Nearest);
        self.picking = Some(Picking {
            picked,
            over: None,
            active,
        });
        cx.notify();
    }

    pub(crate) fn place_picker(
        &mut self,
        trigger: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picking) = &mut self.picking else {
            return;
        };
        if picking.over.is_none() {
            picking.over = Some(trigger);
            window.focus(design::picker_search(ui::picker_id(picking.picked)));
            cx.notify();
        }
    }

    pub(crate) fn move_in_picker(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(picking) = &mut self.picking {
            picking.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(picking) = self.picking.take() {
            window.focus(ui::picker_id(picking.picked));
            cx.notify();
        }
    }

    pub(crate) fn pick(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        self.close_picker(window, cx);
        self.press_account(press, cx);
    }

    pub(crate) fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.picking.take().is_some() {
            return cx.notify();
        }
        let removing = self.removing.take().is_some();
        let renaming = self.renaming.take().is_some();
        if [removing, renaming].contains(&true) {
            self.accounts.problem = None;
            return cx.notify();
        }
        if self.menu.take().is_some() {
            return cx.notify();
        }
        if self.accounts.shown {
            self.press_account(Press::Toggle, cx);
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
        let placed = self.accounts.model_nodes.ready();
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
                    let named = matches!(shown, login::Shown::Named(_));
                    view.show_login(key, shown, None);
                    if named {
                        view.keep_logins(cx);
                    }
                    cx.notify();
                });
                (login::Shown::Asking, Some(task))
            }
            (None, ..) => failed("Sign in to see which login this is."),
            (_, None, _) => failed("This app holds no key to sign the ask with."),
            (_, _, None) => failed("Still reading where model runs."),
        };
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

    fn keep_logins(&mut self, cx: &mut Context<Self>) {
        let named = self.logins.iter().filter_map(|held| match &held.shown {
            login::Shown::Named(login) => Some((held.account.clone(), login.clone())),
            _ => None,
        });
        let kept: Kept = named.collect();
        let write = cx.store().secret_set(KEPT, Some(&kept));
        cx.land(write, |_, written, cx| {
            if let Err(refusal) = written {
                cx.log_refused("keeping the sign-in email", &refusal);
            }
        })
        .detach();
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
        let added = self.held().iter().map(|held| held.account.owner);
        let placed = self.accounts.model_nodes.ready();
        let holding = placed
            .into_iter()
            .flat_map(|placed| placed.owners.values().copied());
        let owners: BTreeSet<u64> = added.chain(holding).collect();
        for owner in owners {
            let known = self.me == Some(owner) || self.names.contains_key(&owner);
            if known || !self.naming.insert(owner) {
                continue;
            }
            let read = cx
                .host()
                .query(identity_contract::ask::Get { number: owner });
            cx.land(read, move |view, read, cx| {
                view.naming.remove(&owner);
                match read {
                    Ok(account) => {
                        let name = account.map(|account| account.card.name);
                        let name = name.unwrap_or_else(|| "a removed account".to_owned());
                        view.names.insert(owner, name);
                        cx.notify();
                    }
                    Err(refusal) => cx.log_refused("who added an account", &refusal),
                }
            })
            .detach();
        }
    }
}

impl Render for Models {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}
