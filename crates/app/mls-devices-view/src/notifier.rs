//! The notifier of mls, which the app runs whether or not the page is open: it offers this device to its
//! account's others, brings in those that wait, and gets the next key to them once one left.
use mls_client::{InApp, KeptBy, Slot, keeps_up, kept_by};
use view::Notifier;
use view::prelude::*;

use crate::read::Seat;

pub struct SharesTheKey {
    slot: Slot<InApp>,
    seat: Option<Seat>,
    keeping: Option<Task<()>>,
    passing: Option<Task<()>>,
    has_moved: bool,
}

impl Notifier for SharesTheKey {
    const NAME: &'static str = crate::sentences::encryption_key.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Key,
        Capability::Store,
        Capability::Device,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |shares, session, cx| match session {
            Ok(session) => shares.seated(Seat::of(&session), cx),
            Err(refused) => log(cx, "the session", &refused),
        })
        .detach();
        Self {
            slot: Slot::default(),
            seat: None,
            keeping: None,
            passing: None,
            has_moved: false,
        }
    }
}

impl SharesTheKey {
    fn seated(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        if self.seat == seat {
            return;
        }
        self.slot = Slot::default();
        self.passing = None;
        self.has_moved = false;
        self.keeping = seat.clone().map(|seat| self.follows(seat, cx));
        self.seat = seat;
    }

    fn follows(&self, seat: Seat, cx: &mut Context<Self>) -> Task<()> {
        cx.keep(
            move |_, reading| goes_by(reading.host(), seat.clone()),
            |shares, by, cx| match by {
                Ok(Some(_)) => shares.passes(cx),
                Ok(None) => {}
                Err(refused) => log(cx, "this account's key", &refused),
            },
        )
    }

    /// One pass at a time, and one more after it where what it goes by moved meanwhile.
    fn passes(&mut self, cx: &mut Context<Self>) {
        self.has_moved = self.passing.is_some();
        let Some(seat) = self.seat.clone().filter(|_| !self.has_moved) else {
            return;
        };
        let (host, slot) = (cx.host(), self.slot.clone());
        let passing = async move { keeps_up(&host, &slot, seat.account, &seat.signer).await };
        self.passing = Some(cx.land(passing, |shares, ended, cx| {
            shares.passing = None;
            if let Err(refused) = ended {
                log(cx, "this device's pass over its account's key", &refused);
            }
            if shares.has_moved {
                shares.passes(cx);
            }
        }));
    }
}

/// What a pass goes by, where the app signs one with nobody looking.
async fn goes_by(host: Host, of: Seat) -> Result<Option<KeptBy>, Error> {
    if !host
        .hosted()
        .await
        .is_some_and(|app| app.signs_for_program())
    {
        return Ok(None);
    }
    kept_by(&host, of.account, &of.signer).await.map(Some)
}

fn log(cx: &Context<SharesTheKey>, what: &str, refused: &Error) {
    let name = SharesTheKey::NAME;
    cx.host().log(format!("{name}: {what} refused: {refused}"));
}
