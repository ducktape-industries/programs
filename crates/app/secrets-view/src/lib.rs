//! Secrets: the account's secrets and those others let it read, each value sealed to its readers'
//! devices and opened on this one, who else may open one, and whether a value is worth rotating.
//! This device is brought into its account's group as Secrets opens (secrets-sealed), and what the
//! account owes others is paid by it.

#[macro_use(say)]
extern crate view as _;

mod act;
mod aloud;
mod delete;
mod mine;
mod notifier;
mod open;
mod read;
#[cfg(test)]
mod tests;
mod ui;
mod value;
mod whom;
mod words;

use std::future::Future;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Found, Principal};
use view::methods::{KeyState, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;

use act::Device;
use mine::Mine;
use open::{LET_IN, OpenSecret, PUT_NEW, Put};
use secrets_sealed::{Ended, Entering, InApp, Press};
use whom::Picking;

pub(crate) type Slot = secrets_sealed::Slot<InApp>;

/// A key an earlier version kept on this device, which opens nothing any more.
const KEY_BEFORE: &str = "secrets.device";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    Secret {
        owner: u64,
        name: String,
    },
}

impl Route {
    fn path(&self) -> String {
        match self {
            Route::List => String::new(),
            Route::Secret { owner, name } => format!("secret/{owner}/{name}"),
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

pub(crate) fn route_of(route: &str) -> Option<Route> {
    let route = route.trim_start_matches('/');
    match route.split_once('/') {
        Some(("secret", address)) => secret_of(address),
        _ => route.is_empty().then_some(Route::List),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Reader {
    chain: String,
    signer: Vec<u8>,
    account: Option<u64>,
}

/// A new secret as it is typed. The app keeps what is typed in a view, but for the value.
#[derive(Default, Serialize, Deserialize)]
struct Making {
    name: TextField,
    #[serde(skip)]
    value: TextField,
    label: TextField,
    #[serde(skip)]
    is_sent: bool,
}

impl Making {
    fn is_whole(&self) -> bool {
        !self.name.text().trim().is_empty() & !self.value.text().is_empty()
    }
}

/// Where an act is asked for, which is also where it is said why it was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    /// The form of a new secret.
    New,
    /// The box a value is typed in.
    Value,
    Share,
    /// The question before somebody's access is removed.
    Reader,
    Delete,
    /// Over whatever the person has gone on to since.
    Elsewhere,
}

struct Refused {
    at: At,
    said: String,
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
    open: Option<Entity<OpenSecret>>,
    // this device's member of its account's group for secrets
    #[serde(skip)]
    slot: Slot,
    #[serde(skip)]
    entering: Entering,
    #[serde(skip)]
    press: Press,
    /// Whether a pass its person pressed for is on its way.
    #[serde(skip)]
    is_opening: bool,
    #[serde(skip)]
    keeping: Option<Task<()>>,
    #[serde(skip)]
    out: Option<Task<()>>,
    #[serde(skip)]
    refused: Option<Refused>,
    #[serde(skip)]
    deleted: Option<String>,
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

async fn forget_the_key_before(host: Host) -> Result<(), Error> {
    let kept = view::store::secret_get::<[u8; 32]>(&host, KEY_BEFORE).await?;
    match kept {
        Some(_) => view::store::secret_set::<[u8; 32]>(&host, KEY_BEFORE, None).await,
        None => Ok(()),
    }
}

impl View for Secrets {
    const NAME: &'static str = crate::sentences::secrets.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/lock.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        // the network this device's member is of
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        // the copies of a value
        Capability::Blob,
        // this device's member of its account's group for secrets
        Capability::Key,
        Capability::Store,
        // a value copied
        Capability::Clipboard,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.people = Found::who_answer();
        view::Visits::follow_links(cx, |view| &mut view.visits, route_of, Self::go);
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
        let forgotten = forget_the_key_before(cx.host());
        cx.land(forgotten, |_, forgotten, cx| {
            if let Err(refused) = forgotten {
                cx.log_refused("forgetting the key kept before", &refused);
            }
        })
        .detach();
        self.read(cx);
    }
}

export_view!(Secrets);
view::export_notifier!(notifier::SecretsDevices);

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
        let account = self.account();
        self.mine = account.map(|account| cx.new(|cx| Mine::of(account, cx)));
        if self.open.is_none() {
            self.open = self.opened(cx);
        }
        self.entering = Entering::Unread;
        self.press = Press::given();
        self.keeping = account.map(|me| self.follow_account(me, cx));
    }

    /// Keeps this device in its account's group, and pays what the account's devices owe: a copy to
    /// each reader that has none.
    fn follow_account(&mut self, me: u64, cx: &mut Context<Self>) -> Task<()> {
        let slot = self.slot.clone();
        cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move { secrets_sealed::kept_by::<InApp>(&host, &slot, me).await }
            },
            move |view, by, cx| match by {
                Ok(_) => view.enter(false, cx),
                Err(refusal) => view.entered(me, Err(refusal), cx),
            },
        )
    }

    fn device(&self, host: Host) -> Option<Device> {
        let reader = self.reader.as_ref()?;
        Some(Device {
            host,
            slot: self.slot.clone(),
            me: reader.account?,
            signer: reader.signer.clone(),
        })
    }

    fn enter(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        let Some(device) = self.device(cx.host().unfelt()) else {
            return;
        };
        let me = device.me;
        let entering = async move {
            let Device { host, slot, .. } = &device;
            secrets_sealed::enter(host, slot, me, &device.signer, by_hand).await
        };
        if by_hand {
            self.is_opening = true;
            cx.notify();
        }
        cx.land(entering, move |view, kept, cx| {
            view.is_opening &= !by_hand;
            view.entered(me, kept, cx);
        })
        .detach();
    }

    fn entered(&mut self, me: u64, kept: Result<Ended, Error>, cx: &mut Context<Self>) {
        if self.account() != Some(me) {
            return;
        }
        if let Err(refusal) = &kept {
            cx.log_refused("this device's place in its account", refusal);
        }
        let entering = Entering::of(&kept);
        if self.press.is_used_by(&entering) {
            return self.enter(true, cx);
        }
        self.entering = entering;
        if let Some(open) = &self.open {
            open.update(cx, OpenSecret::entered);
        }
        cx.notify();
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

    fn opened(&self, cx: &mut Context<Self>) -> Option<Entity<OpenSecret>> {
        let account = self.account()?;
        let Route::Secret { owner, name } = self.route.clone() else {
            return None;
        };
        let open = cx.new(|cx| OpenSecret::open(account, owner, name, cx));
        cx.observe(&open, |_, _, cx| cx.notify()).detach();
        Some(open)
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.refused = None;
        self.deleted = None;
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
        let route = std::str::from_utf8(place).ok().and_then(route_of);
        self.go(route.unwrap_or_default(), cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        view::Stands::page(self.route.depth(), self.route.path())
    }

    fn dismiss_refused(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
    }

    pub(crate) fn refused_at(&self, at: At) -> Option<&str> {
        let refused = self.refused.as_ref().filter(|refused| refused.at == at)?;
        Some(&refused.said)
    }

    /// The person leaves what they asked for there, and why it was refused goes with it.
    pub(crate) fn leaves(&mut self, at: At, cx: &mut Context<Self>) {
        if self.refused_at(at).is_some() {
            self.dismiss_refused(cx);
        }
    }

    fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.route.depth()) {
            true => {
                self.visits.replaces();
                self.go(Route::List, cx);
            }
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

    fn act<T: 'static>(
        &mut self,
        at: At,
        of: String,
        work: impl Future<Output = Result<T, String>> + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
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
                Ok(answer) => done(view, answer, cx),
                Err(said) => {
                    view.keys.end();
                    view.refused = Some(match view.route == from {
                        true => Refused { at, said },
                        false => Refused {
                            at: At::Elsewhere,
                            said: words::refused_of(&of, &said),
                        },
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
        self.leaves(At::New, cx);
        cx.notify();
    }

    fn link_to(&self, owner: u64, name: &str) -> Option<String> {
        let chain = &self.reader.as_ref()?.chain;
        let name = name.to_owned();
        let path = Route::Secret { owner, name }.path();
        let tail: Vec<&str> = path.split('/').collect();
        ducklink::mint(chain, secrets_contract::PROGRAM, &tail)
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_whom(cx);
        let Some(to) = self.keys.to() else {
            return;
        };
        let is_drawn = match &self.open {
            Some(open) => open.get().draws(to),
            None => (to == ui::NEW) & self.form.is_none(),
        };
        if self.out.is_none() & is_drawn {
            self.keys.end();
            window.focus(to);
        }
    }

    fn is_open(&self, secret: &Entity<OpenSecret>) -> bool {
        self.open.as_ref() == Some(secret)
    }

    fn make(&mut self, by_keys: bool, cx: &mut Context<Self>) {
        let device = self.device(cx.host());
        let form = self.form.as_mut().filter(|form| form.is_whole());
        let (Some(device), Some(form), None) = (device, form, &self.out) else {
            return;
        };
        form.is_sent = true;
        let name = form.name.text().trim().to_owned();
        let label = form.label.text().trim().to_owned();
        let value = form.value.text();
        if by_keys {
            self.keys.owe(PUT_NEW);
        }
        let (owner, made) = (device.me, name.clone());
        let work = act::make(device, name.clone(), label, value);
        self.act(
            At::New,
            name,
            work,
            move |view, (), cx| match view.form.as_ref().is_some_and(|form| form.is_sent) {
                true => view.select(owner, made, cx),
                false => view.keys.end(),
            },
            cx,
        );
    }

    fn delete(&mut self, open: Entity<OpenSecret>, by_keys: bool, cx: &mut Context<Self>) {
        if by_keys & self.out.is_none() {
            self.keys.owe(ui::NEW);
        }
        let name = open.get().name.clone();
        let work = act::delete(cx.host(), name.clone());
        let deleted = words::deleted(&name);
        self.act(
            At::Delete,
            name,
            work,
            move |view, (), cx| {
                if !view.is_open(&open) {
                    return view.keys.end();
                }
                view.visits.replaces();
                view.go(Route::List, cx);
                view.deleted = Some(deleted);
            },
            cx,
        );
    }

    fn put(&mut self, name: String, put: Entity<Put>, by_keys: bool, cx: &mut Context<Self>) {
        let Some(device) = self.device(cx.host()) else {
            return;
        };
        let value = put.get().typed.text();
        if value.is_empty() {
            return;
        }
        if by_keys & self.out.is_none() {
            self.keys.owe(PUT_NEW);
        }
        let work = act::put(device, name.clone(), value);
        self.act(
            At::Value,
            name,
            work,
            move |view, (), cx| {
                put.update(cx, Put::close);
                let is_of = |open: &Entity<OpenSecret>| open.get().put == put;
                if !view.open.as_ref().is_some_and(is_of) {
                    view.keys.end();
                }
            },
            cx,
        );
    }

    /// Lets a person in at once; before an agent, who else that lets in is asked about.
    fn picks(&mut self, open: &Entity<OpenSecret>, account: u64, cx: &mut Context<Self>) {
        let (Some(device), who) = (self.device(cx.host()), self.named(account)) else {
            return;
        };
        let (open, name) = (open.clone(), open.get().name.clone());
        let let_in = act::let_in(device.clone(), name.clone(), account, who.clone());
        let work = async move {
            let agent = act::whom(device.host, account).await;
            let agent = agent.map_err(|why| words::not_let_in(&who, &why))?;
            if agent.is_none() {
                let_in.await?;
            }
            Ok(agent)
        };
        self.act(
            At::Share,
            name,
            work,
            move |_, agent, cx| {
                open.update(cx, |open, cx| open.asks_to_let_in(agent, cx));
            },
            cx,
        );
    }

    fn let_in(
        &mut self,
        open: Entity<OpenSecret>,
        account: u64,
        by_keys: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(device), who) = (self.device(cx.host()), self.named(account)) else {
            return;
        };
        if by_keys & self.out.is_none() {
            self.keys.owe(LET_IN);
        }
        let name = open.get().name.clone();
        let work = act::let_in(device, name.clone(), account, who);
        self.act(
            At::Share,
            name,
            work,
            move |view, (), cx| {
                open.update(cx, |open, cx| open.asks_to_let_in(None, cx));
                if !view.is_open(&open) {
                    view.keys.end();
                }
            },
            cx,
        );
    }

    fn take_off(
        &mut self,
        open: Entity<OpenSecret>,
        account: u64,
        by_keys: bool,
        cx: &mut Context<Self>,
    ) {
        if by_keys & self.out.is_none() {
            self.keys.owe(LET_IN);
        }
        let (name, who) = (open.get().name.clone(), self.named(account));
        let work = act::take_off(cx.host(), name.clone(), account, who);
        self.act(
            At::Reader,
            name,
            work,
            move |view, (), cx| {
                open.update(cx, |open, cx| open.asks_to_take_off(None, cx));
                if !view.is_open(&open) {
                    view.keys.end();
                }
            },
            cx,
        );
    }

    /// Opens the value on this device, to show it or to copy it.
    fn show(&mut self, open: &Entity<OpenSecret>, copy: bool, cx: &mut Context<Self>) {
        let Some(device) = self.device(cx.host()) else {
            return;
        };
        let from = self.owner_named(&open.get());
        let opening = act::open(device, open.get().of());
        open.update(cx, |open, cx| {
            open.unopened = None;
            cx.notify();
            cx.hear(opening, move |open, opened, cx| {
                open.opened(opened, copy, from.as_deref(), cx);
            })
            .detach();
        });
    }

    fn named(&self, account: u64) -> String {
        let names = self.accounts.names();
        words::account(account, names.name(&Principal::Account(account)))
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
