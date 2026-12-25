//! Secrets: the reader's secrets, each one's value as the vault keeps it and the asks waiting for
//! its owner, who answers them in approvals; and a secret asked for and opened on this device. A
//! value typed here leaves it only sealed to the vault's node.
mod act;
mod aloud;
mod mine;
mod open;
mod read;
mod sealing;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use std::future::Future;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Principal};
use view::methods::HostRoute;
use view::prelude::*;

use mine::Mine;
use open::{Open, OpenAsk, OpenSecret, Put};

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
    told: aloud::Aloud,
    #[serde(skip)]
    keys: design::KeysOwed<()>,
}

impl View for Secrets {
    const NAME: &'static str = words::NAME;
    const DESCRIPTION: &'static str =
        "Your secrets: put a value in the vault, get it on a device of yours, and answer who asks.";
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
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.go(route_of(&route), cx)
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.observe_self(Self::settle_keys).detach();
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
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
        }
        self.reader = Some(reader);
        self.read(cx);
        let fits = self.fitting(self.route.clone());
        if fits != self.route {
            self.route = fits;
            self.visits.replaces();
            self.name_place(cx);
        }
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.mine = self.reader.clone().and_then(|reader| {
            let owner = reader.account?;
            Some(cx.new(|cx| Mine::of(owner, reader.signer, cx)))
        });
        if matches!(self.open, Open::Nothing) {
            self.open = self.opened(cx);
        }
    }

    fn owner(&self) -> Option<u64> {
        self.reader.as_ref()?.account
    }

    fn fitting(&self, route: Route) -> Route {
        let is_anothers = match &route {
            Route::Secret { owner, .. } => self.owner().is_some_and(|mine| mine != *owner),
            Route::List | Route::Ask(_) => false,
        };
        if is_anothers { Route::List } else { route }
    }

    fn opened(&self, cx: &mut Context<Self>) -> Open {
        let Some(reader) = self.owner() else {
            return Open::Nothing;
        };
        match self.route.clone() {
            Route::Secret { owner, name } if owner == reader => {
                let open = cx.new(|cx| OpenSecret::open(owner, name, cx));
                cx.observe(&open, |_, _, cx| cx.notify()).detach();
                Open::Secret(open)
            }
            Route::Ask(id) => Open::Ask(cx.new(|cx| OpenAsk::open(id, cx))),
            Route::Secret { .. } | Route::List => Open::Nothing,
        }
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        let route = self.fitting(route);
        self.refused = None;
        if let Route::Secret { name, .. } = &route {
            self.stand = self.stand.goes_to(name.clone(), self.stand.at());
        }
        if route != self.route {
            self.route = route;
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
        let place = self.route.path().into_bytes();
        self.visits.settle(self.route.depth(), place, cx);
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

    fn select(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(owner) = self.owner() else {
            return;
        };
        self.form = None;
        self.go(Route::Secret { owner, name }, cx);
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        if let Some(mine) = &self.mine {
            mine.update(cx, Mine::more);
        }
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

    fn link_to(&self, name: &str) -> Option<String> {
        let reader = self.reader.as_ref()?;
        let secret = Route::Secret {
            owner: reader.account?,
            name: name.to_owned(),
        };
        let path = secret.path();
        let tail: Vec<&str> = path.split('/').collect();
        ducklink::mint(&reader.chain, secrets_contract::PROGRAM, &tail)
    }

    fn approvals(&self) -> Option<String> {
        let chain = &self.reader.as_ref()?.chain;
        ducklink::mint(chain, approvals_contract::PROGRAM, &[])
    }

    fn settle_keys(&mut self, window: &mut Window, _: &mut Context<Self>) {
        let has_landed = match &self.open {
            Open::Secret(open) => self.out.is_none() & open.get().offers_a_new_value(),
            Open::Ask(_) | Open::Nothing => false,
        };
        if has_landed & self.keys.to().is_some() {
            self.keys.end();
            window.focus(open::PUT_NEW);
        }
    }

    fn make(&mut self, by_keys: bool, cx: &mut Context<Self>) {
        let Some(form) = &self.form else {
            return;
        };
        let name = form.name.text().trim().to_owned();
        let label = form.label.text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        if by_keys & self.out.is_none() {
            self.keys.owe(());
        }
        let work = act::make(cx.host(), name.clone(), label);
        let made = name.clone();
        self.act(
            name,
            work,
            move |view, cx| {
                let form = view.form.as_ref();
                match form.is_some_and(|form| form.name.text().trim() == made) {
                    true => view.select(made, cx),
                    false => view.keys.end(),
                }
            },
            cx,
        );
    }

    fn put(&mut self, name: String, put: Entity<Put>, by_keys: bool, cx: &mut Context<Self>) {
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
            self.keys.owe(());
        }
        let work = act::put(cx.host(), name.clone(), value);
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

    fn ask_here(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(owner) = self.owner() else {
            return;
        };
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
}

impl Render for Secrets {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}
