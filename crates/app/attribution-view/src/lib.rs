//! What rings an account beside what calls it: one of three steps, each the reasons of whichever program
//! keeps what is said that attribution alerts it of (`AlertMeOf`), read back from there (`Alerts`). A
//! screen that frames it, such as Account, gets the steps alone, at their own height.

#[macro_use(say)]
extern crate view as _;

mod rings;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use serde::{Deserialize, Serialize};
use view::Whose;
use view::methods::{FrameLayout, HostSession, KeyState, Session, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;

use crate::rings::Rings;

#[derive(Default, Serialize, Deserialize)]
pub struct Alerts {
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    whose: Whose,
    #[serde(skip)]
    key: Option<KeyState>,
    #[serde(skip)]
    is_framed: bool,
    #[serde(skip)]
    rings: Rings,
    #[serde(skip)]
    results: design::Results,
}

impl View for Alerts {
    const NAME: &'static str = crate::sentences::what_rings_you.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const DOORLESS: bool = true;
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Host, Capability::Program, Capability::Op];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.signed_in(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.key = Some(key);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("this device's key", &refusal),
        })
        .detach();
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => {
                view.is_framed = framing.layout != FrameLayout::Fill;
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the frame", &refusal),
        })
        .detach();
    }
}

impl Alerts {
    fn signed_in(&mut self, session: Session, cx: &mut Context<Self>) {
        let is_same =
            (&self.session.chain_id, self.session.account) == (&session.chain_id, session.account);
        if self.whose.changes(&session) {
            self.rings = Rings::default();
        }
        self.session = session;
        if !is_same {
            self.read_rings(cx);
        }
        cx.notify();
    }

    fn nobody(&self) -> Option<Nobody> {
        Nobody::of(
            &self.session.chain_id,
            self.session.account,
            self.key.as_ref(),
        )
    }
}

export_view!(Alerts);

view::sentences!();
