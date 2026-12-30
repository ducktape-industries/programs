//! Encryption key: how this device stands to the key that opens what is encrypted for its account, which
//! of the account's devices have it, and the one press there is, to go on without waiting for another.
//! While the page is open it brings this device in itself, and its notifier does while it is closed.

#[macro_use(say)]
extern crate view as _;

mod answers;
mod notifier;
mod read;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use mls_client::{InApp, Listed, Slot, Stands, enter, keeps_up};
use serde::{Deserialize, Serialize};
use view::methods::{KeyState, WatchKey, refusal};
use view::nobody::Nobody;
use view::prelude::*;

use read::Seat;

/// How this device's last pass over its account's key ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    Stands(Stands),
    /// This app keeps no member of a sealed group.
    Unsupported,
    Refused(String),
}

impl Ended {
    fn of(ended: Result<Stands, Error>) -> Ended {
        match ended {
            Ok(stands) => Ended::Stands(stands),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => Ended::Unsupported,
            Err(refused) => Ended::Refused(design::sentence(&refused)),
        }
    }
}

/// The question that stands before the press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub(crate) over: Stands,
    pub(crate) is_sent: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EncryptionKey {
    whose: view::Whose,
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    key: Option<KeyState>,
    #[serde(skip)]
    slot: Slot<InApp>,
    #[serde(skip)]
    devices: Option<Result<Vec<Listed>, Error>>,
    #[serde(skip)]
    ended: Option<Ended>,
    #[serde(skip)]
    asked: Option<Asked>,
    #[serde(skip)]
    keeping: Option<Task<()>>,
    #[serde(skip)]
    passing: Option<Task<()>>,
    #[serde(skip)]
    has_moved: bool,
}

impl View for EncryptionKey {
    const NAME: &'static str = crate::sentences::encryption_key.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/key-round.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        // the network this device's member is of
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        // this device's member of its account's group
        Capability::Key,
        Capability::Store,
        // its own ops, signed with nobody asked
        Capability::Device,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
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

export_view!(EncryptionKey);
view::export_notifier!(notifier::SharesTheKey);
view::export_answers!(answers::OpensWhatIsSealed);

impl EncryptionKey {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let is_somebody_else = self.whose.changes(&session);
        let before = Seat::of(&self.session);
        self.session = session;
        if is_somebody_else | (before != self.seat()) {
            self.slot = Slot::default();
            self.passing = None;
            self.has_moved = false;
            self.read(cx);
        }
        cx.notify();
    }

    fn seat(&self) -> Option<Seat> {
        Seat::of(&self.session)
    }

    fn is_this(&self, device: &Listed) -> bool {
        self.seat().is_some_and(|seat| seat.signer == device.signer)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.devices = None;
        self.ended = None;
        self.asked = None;
        self.keeping = self.seat().map(|seat| self.follow_account(seat, cx));
        cx.notify();
    }

    /// Reads who has the key, and brings this device in, each time that what a pass goes by has moved.
    fn follow_account(&self, seat: Seat, cx: &mut Context<Self>) -> Task<()> {
        cx.keep(
            move |_, reading| read::account(reading.host(), seat.clone()),
            |view, read, cx| {
                let is_read = read.is_ok();
                view.devices = Some(read.map(|(_, devices)| devices));
                if is_read {
                    view.passes(cx);
                }
                cx.notify();
            },
        )
    }

    /// One pass at a time, and one more after it where what it goes by moved meanwhile.
    fn passes(&mut self, cx: &mut Context<Self>) {
        self.has_moved = self.passing.is_some();
        let Some(seat) = self.seat().filter(|_| !self.has_moved) else {
            return;
        };
        let (host, slot) = (cx.host(), self.slot.clone());
        let passing = async move { keeps_up(&host, &slot, seat.account, &seat.signer).await };
        self.passing = Some(cx.land(passing, |view, ended, cx| {
            view.passing = None;
            view.ends(ended, cx);
            if view.has_moved {
                view.passes(cx);
            }
        }));
    }

    fn ends(&mut self, ended: Result<Stands, Error>, cx: &mut Context<Self>) {
        if let Err(refused) = &ended {
            cx.log_refused("this device's pass over its account's key", refused);
        }
        self.ended = Some(Ended::of(ended));
        cx.notify();
    }

    fn asks(&mut self, over: Option<Stands>, cx: &mut Context<Self>) {
        self.asked = over.map(|over| Asked {
            over,
            is_sent: false,
        });
        cx.notify();
    }

    /// The pass a person pressed for, which is told where it failed and not run again without them.
    fn goes_on(&mut self, over: Stands, cx: &mut Context<Self>) {
        let Some(seat) = self.seat() else {
            return;
        };
        self.asked = Some(Asked {
            over,
            is_sent: true,
        });
        let (host, slot, of) = (cx.host(), self.slot.clone(), seat.clone());
        let entering = async move {
            enter::<InApp>(&host, &slot, seat.account, &seat.signer, Some(over)).await
        };
        cx.land(entering, move |view, ended, cx| {
            if view.seat() != Some(of) {
                return;
            }
            view.asked = None;
            view.ends(ended, cx);
        })
        .detach();
        cx.notify();
    }

    fn nobody(&self) -> Option<Nobody> {
        let session = &self.session;
        Nobody::of(&session.chain_id, session.account, self.key.as_ref())
    }
}

view::sentences!();
