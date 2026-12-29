//! Secrets: the account's secrets, each one's value as the vault keeps it, who else may open it and
//! the asks waiting for its owner, who answers them in approvals; those others shared with it; and a
//! secret asked for and opened on this device. A value typed here leaves it only sealed to the
//! vault's node.

#[macro_use(say)]
extern crate view as _;

mod act;
mod aloud;
mod mine;
mod open;
mod read;
mod sealing;
#[cfg(test)]
mod tests;
mod ui;
mod whom;
mod words;

use std::future::Future;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Found, Principal};
use view::methods::{HostRoute, KeyState, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;

use mine::Mine;
use open::{LET_IN, Open, OpenAsk, OpenSecret, Opener, PUT_NEW, Put};
use whom::Picking;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    Secret {
        owner: u64,
        name: String,
    },
    Ask(u64),
}

impl Route {
    fn path(&self) -> String {
        match self {
            Route::List => String::new(),
            Route::Secret { owner, name } => format!("secret/{owner}/{name}"),
            Route::Ask(id) => format!("ask/{id}"),
        }
    }

    fn depth(&self) -> usize {
        usize::from(*self != Route::List)
    }
}

fn secret_of(address: &str) -> Option<Route> {
    let (owner, name) = address.split_once('/')?;
    let owner = owner.parse().ok()?;
    let name = name.to_owned();
    (!name.is_empty()).then_some(Route::Secret { owner, name })
}

pub(crate) fn route_of(route: &str) -> Route {
    let opened = match route.trim_start_matches('/').split_once('/') {
        Some(("ask", id)) => id.trim_end_matches('/').parse().ok().map(Route::Ask),
        Some(("secret", address)) => secret_of(address),
        _ => None,
    };
    opened.unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Reader {
    chain: String,
    signer: Vec<u8>,
    account: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Making {
    name: TextField,
    label: TextField,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Secrets {
    route: Route,
    #[serde(skip)]
    visits: view::Visits,
    reader: Option<Reader>,
    whose: view::Whose,
    #[serde(skip)]
    key: Option<KeyState>,
    form: Option<Making>,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    mine: Option<Entity<Mine>>,
    #[serde(skip)]
    open: Open,
    #[serde(skip)]
    out: Option<Task<()>>,
    #[serde(skip)]
    refused: Option<String>,
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    shared_stand: design::Stand,
    #[serde(skip)]
    people: Found,
    #[serde(skip)]
    picking: Option<Picking>,
    #[serde(skip)]
    told: aloud::Aloud,
    #[serde(skip)]
    keys: design::KeysOwed<&'static str>,
}

impl View for Secrets {
    const NAME: &'static str = crate::sentences::secrets.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/lock.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        // the X25519 key this device opens a delivered value with, kept as a view secret
        Capability::Store,
        // a delivered value copied
        Capability::Clipboard,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.people = Found::who_answer();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.go(route_of(&route), cx)
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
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
        cx.observe_self(Self::settle).detach();
        self.read(cx);
    }
}

export_view!(Secrets);

impl Secrets {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        let reader = Reader {
            chain: session.chain_id,
            signer: design::unhex(&session.signer).unwrap_or_default(),
            account: session.account,
        };
        if self.reader.as_ref() == Some(&reader) {
            return;
        }
        if somebody_else {
            *self = Self {
                route: std::mem::take(&mut self.route),
                visits: std::mem::take(&mut self.visits),
                accounts: std::mem::take(&mut self.accounts),
                people: Found::who_answer(),
                whose: std::mem::take(&mut self.whose),
                key: self.key.take(),
                ..Self::default()
            };
        }
        self.reader = Some(reader);
        self.read(cx);
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.mine = self.reader.clone().and_then(|reader| {
            let account = reader.account?;
            Some(cx.new(|cx| Mine::of(account, reader.signer, cx)))
        });
        if matches!(self.open, Open::Nothing) {
            self.open = self.opened(cx);
        }
    }

    fn account(&self) -> Option<u64> {
        self.reader.as_ref()?.account
    }

    fn nobody(&self) -> Option<Nobody> {
        let reader = self.reader.as_ref()?;
        Nobody::of(&reader.chain, reader.account, self.key.as_ref())
    }

    fn is_another(&self, account: u64) -> bool {
        self.account() != Some(account)
    }

    fn opened(&self, cx: &mut Context<Self>) -> Open {
        let Some(account) = self.account() else {
            return Open::Nothing;
        };
        match self.route.clone() {
            Route::Secret { owner, name } => {
                let open = cx.new(|cx| OpenSecret::open(account, owner, name, cx));
                cx.observe(&open, |_, _, cx| cx.notify()).detach();
                Open::Secret(open)
            }
            Route::Ask(id) => Open::Ask(cx.new(|cx| OpenAsk::open(id, cx))),
            Route::List => Open::Nothing,
        }
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.refused = None;
        if let Route::Secret { owner, name } = &route {
            let stand = match self.is_another(*owner) {
                true => &mut self.shared_stand,
                false => &mut self.stand,
            };
            *stand = stand.goes_to(ui::row_id(*owner, name), stand.at());
        }
        if route != self.route {
            self.route = route;
            self.picking = None;
            self.open = self.opened(cx);
        }
        self.name_place(cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).map_or(Route::List, route_of);
        self.go(route, cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> (usize, Vec<u8>) {
        (self.route.depth(), self.route.path().into_bytes())
    }

    fn dismiss_refused(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        if let Open::Secret(open) = &self.open {
            open.update(cx, |open, _| open.unopened = None);
        }
        cx.notify();
    }

    fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.route.depth()) {
            true => self.go(Route::List, cx),
            false => self.visits.back(cx),
        }
    }

    fn show_list(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(Route::List, cx);
    }

    fn select(&mut self, owner: u64, name: String, cx: &mut Context<Self>) {
        self.form = None;
        self.go(Route::Secret { owner, name }, cx);
    }

    fn act(
        &mut self,
        of: String,
        work: impl Future<Output = act::Done> + 'static,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.out.is_some() {
            return;
        }
        self.refused = None;
        let from = self.route.clone();
        self.out = Some(cx.hear(work, move |view, ended, cx| {
            view.out = None;
            match ended {
                Ok(()) => done(view, cx),
                Err(said) => {
                    view.keys.end();
                    view.refused = Some(match view.route == from {
                        true => said,
                        false => words::refused_of(&of, &said),
                    });
                }
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn start_form(&mut self, cx: &mut Context<Self>) {
        self.form = Some(Making::default());
        cx.notify();
    }

    fn leave_form(&mut self, cx: &mut Context<Self>) {
        self.form = None;
        cx.notify();
    }

    fn link_to(&self, owner: u64, name: &str) -> Option<String> {
        let chain = &self.reader.as_ref()?.chain;
        let name = name.to_owned();
        let path = Route::Secret { owner, name }.path();
        let tail: Vec<&str> = path.split('/').collect();
        ducklink::mint(chain, secrets_contract::PROGRAM, &tail)
    }

    fn policy(&self, id: u64) -> Option<String> {
        let chain = &self.reader.as_ref()?.chain;
        let tail = ["policy", &id.to_string()];
        ducklink::mint(chain, identity_contract::PROGRAM, &tail)
    }

    fn approvals(&self, request: Option<u64>) -> Option<String> {
        let chain = &self.reader.as_ref()?.chain;
        let request = request.map(|n| n.to_string());
        let path: Vec<&str> = request.as_deref().into_iter().collect();
        ducklink::mint(chain, approvals_contract::PROGRAM, &path)
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_whom(cx);
        let Some(to) = self.keys.to() else {
            return;
        };
        let has_landed = match &self.open {
            Open::Secret(open) => self.out.is_none() & open.get().draws(to),
            Open::Ask(_) | Open::Nothing => false,
        };
        if has_landed {
            self.keys.end();
            window.focus(to);
        }
    }

    fn is_open(&self, secret: &Entity<OpenSecret>) -> bool {
        matches!(&self.open, Open::Secret(open) if open == secret)
    }

    fn make(&mut self, by_keys: bool, cx: &mut Context<Self>) {
        let (Some(form), Some(owner)) = (&self.form, self.account()) else {
            return;
        };
        let name = form.name.text().trim().to_owned();
        let label = form.label.text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        if by_keys & self.out.is_none() {
            self.keys.owe(PUT_NEW);
        }
        let work = act::make(cx.host(), owner, name.clone(), label);
        let made = name.clone();
        self.act(
            name,
            work,
            move |view, cx| {
                let form = view.form.as_ref();
                match form.is_some_and(|form| form.name.text().trim() == made) {
                    true => view.select(owner, made, cx),
                    false => view.keys.end(),
                }
            },
            cx,
        );
    }

    fn put(&mut self, name: String, put: Entity<Put>, by_keys: bool, cx: &mut Context<Self>) {
        let Some(owner) = self.account() else {
            return;
        };
        let value = put.get().typed.text();
        if value.is_empty() {
            return;
        }
        let is_of_the_page = move |view: &Self, put: &Entity<Put>| match &view.open {
            Open::Secret(open) => open.get().put == *put,
            Open::Ask(_) | Open::Nothing => false,
        };
        let closes_a_form = put.get().is_open & is_of_the_page(self, &put);
        if by_keys & closes_a_form & self.out.is_none() {
            self.keys.owe(PUT_NEW);
        }
        let work = act::put(cx.host(), owner, name.clone(), value);
        self.act(
            name,
            work,
            move |view, cx| {
                put.update(cx, Put::close);
                if !is_of_the_page(view, &put) {
                    view.keys.end();
                }
            },
            cx,
        );
    }

    fn let_in(&mut self, open: &Entity<OpenSecret>, account: u64, cx: &mut Context<Self>) {
        let (name, who) = (open.get().name.clone(), self.named(account));
        let sent = act::let_in(cx.host(), name.clone(), account);
        let work = async move { sent.await.map_err(|why| words::not_let_in(&who, &why)) };
        self.act(name, work, |_, _| {}, cx);
    }

    fn take_off(
        &mut self,
        open: Entity<OpenSecret>,
        reader: Opener,
        by_keys: bool,
        cx: &mut Context<Self>,
    ) {
        if by_keys & self.out.is_none() {
            self.keys.owe(LET_IN);
        }
        let name = open.get().name.clone();
        let who = self.reader_named(&open.get(), reader);
        let sent = act::take_off(cx.host(), name.clone(), reader);
        let work = async move { sent.await.map_err(|why| words::not_taken_off(&who, &why)) };
        self.act(
            name,
            work,
            move |view, cx| {
                open.update(cx, |open, cx| open.asks_to_take_off(None, cx));
                if !view.is_open(&open) {
                    view.keys.end();
                }
            },
            cx,
        );
    }

    fn ask_here(&mut self, owner: u64, name: String, cx: &mut Context<Self>) {
        let work = act::ask_here(cx.host(), owner, name.clone());
        self.act(name, work, |_, _| {}, cx);
    }

    fn done(&mut self, id: u64, open: Entity<OpenSecret>, cx: &mut Context<Self>) {
        let name = open.get().name.clone();
        let work = act::close(cx.host(), id);
        self.act(
            name,
            work,
            move |_, cx| open.update(cx, OpenSecret::hide),
            cx,
        );
    }

    fn named(&self, account: u64) -> String {
        let names = self.accounts.names();
        words::account(account, names.name(&Principal::Account(account)))
    }

    fn reader_named(&self, open: &OpenSecret, reader: Opener) -> String {
        match reader {
            Opener::Account(account) => self.named(account),
            Opener::Policy(id) => {
                let name = open.policy.ready().and_then(Option::as_deref);
                words::policy(id, name)
            }
        }
    }

    fn policy_named(&self, open: &OpenSecret) -> Option<String> {
        let id = open.read_policy_named()?;
        Some(self.reader_named(open, Opener::Policy(id)))
    }

    /// Whom the open secret is from, null of one's own.
    fn owner_named(&self, open: &OpenSecret) -> Option<String> {
        (!open.is_mine()).then(|| self.named(open.owner))
    }
}

impl Render for Secrets {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

view::sentences!();
