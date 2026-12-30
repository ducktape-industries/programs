//! How a view tells the account's last pass on this device, and whether its person's press is still to
//! be used for the next; and what a program's notifier keeps while no view of it is open (`Devices`).
use error::Error;
use view::design;
use view::methods::refusal;
use view::prelude::*;

use crate::{Groups, kept_by};

/// How this device's last pass into its account ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Entering {
    #[default]
    Unread,
    Within,
    /// Another device of the account has to let it in, or its person's press.
    Waiting,
    /// This app keeps no member of a sealed group.
    Unsupported,
    Refused(String),
}

impl Entering {
    /// What a pass into the account answered.
    pub fn of(kept: &Result<bool, Error>) -> Entering {
        match kept {
            Ok(true) => Entering::Within,
            Ok(false) => Entering::Waiting,
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => Entering::Unsupported,
            Err(refused) => Entering::Refused(design::sentence(refused)),
        }
    }

    pub fn enrolled(&self) -> bool {
        matches!(self, Entering::Within | Entering::Waiting)
    }
}

/// The press that opened a program, which starts its account's group anew where this device waits for
/// another to let it in. It does so once: whoever starts the group lets the account's other devices in
/// again, and two open devices that each pressed as often as they waited would put each other out
/// without end.
#[derive(Debug, Default)]
pub struct Press {
    is_unused: bool,
}

impl Press {
    pub fn given() -> Self {
        Self { is_unused: true }
    }

    /// Whether a pass that ended so is to be run again with the press, which one that ended within its
    /// account has no more use for.
    pub fn is_used_by(&mut self, ended: &Entering) -> bool {
        let is_unused = self.is_unused;
        self.is_unused &= !ended.enrolled();
        is_unused & (*ended == Entering::Waiting)
    }
}

/// The part of a program's notifier that keeps this device among its account's others: an older one
/// lets a new one in and hands it the keys while the program is closed on both, and the last one left
/// puts out those that were removed. It asks for
/// [`Devices::CAPABILITIES`] alone, and only of an app that signs this with nobody looking
/// (`Hosted::keeps_devices`). An account whose devices share no key for the program yet gets no group
/// by it: the first of them that opens the program founds that.
pub struct Devices<P: Groups<Host = Host>> {
    slot: mls_view::Slot<P>,
    seat: Option<Seat>,
    keeping: Option<Task<()>>,
}

/// Which key of which account this device signs with, on which network.
#[derive(Clone, Debug, PartialEq)]
struct Seat {
    chain: String,
    signer: Vec<u8>,
    account: u64,
}

impl Seat {
    fn of(session: &Session) -> Option<Self> {
        let signer = design::unhex(&session.signer).filter(|signer| !signer.is_empty())?;
        Some(Self {
            chain: session.chain_id.clone(),
            signer,
            account: session.account?,
        })
    }
}

impl<P: Groups<Host = Host>> Devices<P> {
    pub const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Key,
        Capability::Store,
    ];

    pub fn keep(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |devices, session, cx| match session {
            Ok(session) => devices.seated(Seat::of(&session), cx),
            Err(refused) => Self::log(&cx.host(), "the session", &refused),
        })
        .detach();
        Self {
            slot: Default::default(),
            seat: None,
            keeping: None,
        }
    }

    fn seated(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        if self.seat == seat {
            return;
        }
        self.seat = seat.clone();
        self.keeping = seat.map(|seat| self.follow(seat.account, cx));
    }

    fn follow(&self, me: u64, cx: &mut Context<Self>) -> Task<()> {
        let slot = self.slot.clone();
        cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move {
                    if !host.hosted().await.is_some_and(|app| app.keeps_devices()) {
                        return Ok(None);
                    }
                    let held = mls_view::ready(&host, &slot, me).await?;
                    let by = kept_by::<P>(&host, &held).await?;
                    Ok::<_, Error>(by.is_shared().then_some(by))
                }
            },
            |devices, by, cx| match by {
                Ok(Some(_)) => devices.pass(cx),
                Ok(None) => {}
                Err(refused) => Self::log(&cx.host(), "this account's devices", &refused),
            },
        )
    }

    fn pass(&self, cx: &mut Context<Self>) {
        let Some(Seat {
            signer, account, ..
        }) = self.seat.clone()
        else {
            return;
        };
        let (host, slot) = (cx.host(), self.slot.clone());
        let passing = async move {
            let held = mls_view::ready(&host, &slot, account).await?;
            P::keep_devices(&host, &held, &signer).await
        };
        cx.land(passing, |_, kept: Result<bool, Error>, cx| {
            if let Err(refused) = kept {
                Self::log(&cx.host(), "this device's place in its account", &refused);
            }
        })
        .detach();
    }

    fn log(host: &Host, what: &str, refused: &Error) {
        host.log(format!("{}: {what} refused: {refused}", P::PROGRAM));
    }
}
