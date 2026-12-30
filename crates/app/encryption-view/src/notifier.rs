//! The notifier of encryption, which the app runs whether or not the page is open: it makes the keys that are
//! due, seals them to the accounts that wait for one and lends the newest for the notices that come while
//! the app is closed.
use std::collections::BTreeSet;
use std::rc::Rc;

use encryption_client::{Client, Lender, Opener, has_one_of, keeps_up};
use encryption_contract::{Held, Owed, ask};
use mls_contract::AccountKey;
use view::Notifier;
use view::prelude::*;

/// Whose devices this one is of, on which network.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Seat {
    chain: String,
    account: u64,
}

impl Seat {
    fn of(session: &Session) -> Option<Seat> {
        let chain = session.chain_id.clone();
        let account = session.account.filter(|_| !chain.is_empty())?;
        Some(Seat { chain, account })
    }
}

/// This device's keys, from the first pass of an account on.
struct Kept {
    opener: Opener<Host>,
    lender: Lender,
}

#[derive(Default)]
pub struct KeepsKeys {
    seat: Option<Seat>,
    kept: Option<Rc<Kept>>,
    keeping: Option<Task<()>>,
    passing: Option<Task<()>>,
    waiting: Option<Task<()>>,
    has_moved: bool,
}

impl Notifier for KeepsKeys {
    const NAME: &'static str = crate::sentences::encryption.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Key,
        Capability::Store,
        Capability::Device,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |keeps, session, cx| match session {
            Ok(session) => keeps.seated(Seat::of(&session), cx),
            Err(refused) => log(cx, "the session", &refused),
        })
        .detach();
        Self::default()
    }
}

impl KeepsKeys {
    fn seated(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        if self.seat == seat {
            return;
        }
        *self = Self::default();
        self.keeping = seat.as_ref().map(|seat| self.follows(seat.account, cx));
        self.seat = seat;
    }

    fn follows(&self, me: u64, cx: &mut Context<Self>) -> Task<()> {
        cx.keep(
            move |_, reading| goes_by(reading.host(), me),
            |keeps, by, cx| match by {
                Ok(Some(_)) => keeps.passes(cx),
                Ok(None) => {}
                Err(refused) => log(cx, "what this account opens", &refused),
            },
        )
    }

    fn passes(&mut self, cx: &mut Context<Self>) {
        self.has_moved = self.passing.is_some();
        let Some(seat) = self.seat.clone().filter(|_| !self.has_moved) else {
            return;
        };
        let (host, kept) = (cx.host(), self.kept.clone());
        self.passing = Some(cx.land(pass(host, kept, seat), |keeps, ended, cx| {
            keeps.passing = None;
            match ended {
                Ok((kept, lacks)) => {
                    keeps.kept = Some(kept);
                    keeps.waits(lacks, cx);
                }
                Err(refused) => log(cx, "this device's pass over its keys", &refused),
            }
            if keeps.has_moved {
                keeps.passes(cx);
            }
        }));
    }

    fn waits(&mut self, lacks: BTreeSet<u32>, cx: &mut Context<Self>) {
        let host = cx.host();
        let here = async move { has_one_of(&host, &lacks).await };
        self.waiting = Some(cx.land(here, |keeps, here, cx| match here {
            Ok(()) => keeps.passes(cx),
            Err(refused) => log(cx, "this account's own key", &refused),
        }));
    }
}

async fn pass(
    host: Host,
    kept: Option<Rc<Kept>>,
    of: Seat,
) -> Result<(Rc<Kept>, BTreeSet<u32>), Error> {
    let kept = match kept {
        Some(kept) => kept,
        None => Rc::new(Kept {
            lender: Lender::of(&host).await?,
            opener: Opener::new(host, &of.chain),
        }),
    };
    let lacks = keeps_up(&kept.opener, &kept.lender, of.account).await?;
    Ok((kept, lacks))
}

/// What a pass goes by: what is asked of this account's devices, the newest keys of what it opens, and its
/// own key, which has to be there first.
type GoesBy = (Vec<Owed>, Vec<Held>, Vec<Option<AccountKey>>);

async fn goes_by(host: Host, me: u64) -> Result<Option<GoesBy>, Error> {
    if !host
        .hosted()
        .await
        .is_some_and(|app| app.signs_for_program())
    {
        return Ok(None);
    }
    let owed = host.query_all(|page| ask::Owed { page });
    let things = host.query_all(|page| ask::Things { page });
    let own = Client::query(&host, mls_contract::ask::Keys { accounts: vec![me] });
    Ok(Some((owed.await?, things.await?, own.await?)))
}

fn log(cx: &Context<KeepsKeys>, what: &str, refused: &Error) {
    let name = KeepsKeys::NAME;
    cx.host().log(format!("{name}: {what} refused: {refused}"));
}
