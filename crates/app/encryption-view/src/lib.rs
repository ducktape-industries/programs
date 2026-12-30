//! Encryption: what this account opens of what the programs here keep encrypted, and who else opens each,
//! with what the devices of one who can't yet wait for. It sends nothing: the notifier does what is due, and
//! `answers` serves the programs whose things these are.

#[macro_use(say)]
extern crate view as _;

mod answers;
mod notifier;
mod read;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use encryption_contract::{Opener, Resource};
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::Accounts;
use view::methods::{KeyState, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;

use read::Thing;

/// The openers of the thing whose row is unfolded.
struct Unfolded {
    of: Resource,
    openers: Paged<Opener, Encryption>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Encryption {
    unfolds: Option<Resource>,
    whose: view::Whose,
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    key: Option<KeyState>,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    things: Option<Paged<Thing, Encryption>>,
    #[serde(skip)]
    unfolded: Option<Unfolded>,
}

impl View for Encryption {
    const NAME: &'static str = crate::sentences::encryption.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/key-round.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Key,
        Capability::Store,
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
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
    }
}

export_view!(Encryption);
view::export_notifier!(notifier::KeepsKeys);
view::export_answers!(answers::OpensThings);

impl Encryption {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let is_same =
            (&self.session.chain_id, self.session.account) == (&session.chain_id, session.account);
        if self.whose.changes(&session) {
            self.unfolds = None;
        }
        self.session = session;
        if !is_same {
            self.read(cx);
        }
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let is_somebody = self.session.account.is_some();
        self.things = is_somebody.then(|| {
            Paged::new(
                |reading, after| read::things(reading.host(), after),
                |view: &mut Self| view.things.as_mut(),
                cx,
            )
        });
        self.unfold(self.unfolds.clone().filter(|_| is_somebody), cx);
    }

    fn unfold(&mut self, of: Option<Resource>, cx: &mut Context<Self>) {
        self.unfolded = of.clone().map(|of| Unfolded {
            of: of.clone(),
            openers: Paged::new(
                move |reading, after| read::openers(reading.host(), of.clone(), after),
                |view: &mut Self| view.unfolded.as_mut().map(|unfolded| &mut unfolded.openers),
                cx,
            ),
        });
        self.unfolds = of;
        cx.notify();
    }

    fn press(&mut self, of: Resource, cx: &mut Context<Self>) {
        let opens = (self.unfolds.as_ref() != Some(&of)).then_some(of);
        self.unfold(opens, cx);
    }

    fn openers(&mut self) -> Option<&mut Paged<Opener, Encryption>> {
        self.unfolded.as_mut().map(|unfolded| &mut unfolded.openers)
    }

    fn unfolded(&self, of: &Resource) -> Option<&Paged<Opener, Encryption>> {
        let unfolded = self.unfolded.as_ref()?;
        (unfolded.of == *of).then_some(&unfolded.openers)
    }

    fn nobody(&self) -> Option<Nobody> {
        let session = &self.session;
        Nobody::of(&session.chain_id, session.account, self.key.as_ref())
    }
}

view::sentences!();
