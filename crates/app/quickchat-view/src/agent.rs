//! The agent the reader picked to ask, one for all of the account's devices through files-sealed
//! settings. An earlier build kept it on each device alone: that one is offered to the shared
//! settings, and stands here until they hold one.
use files_sealed::settings::{self, Kind, Seat, Shared, Sharing, Write};
use view::prelude::*;

use crate::Quickchats;

const PROGRAM: &str = "quickchat";
pub(crate) const AGENT: &str = "agent";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pick {
    #[default]
    Unread,
    Read(Option<u64>),
}

#[derive(Default)]
pub(crate) struct Picked {
    pub(crate) pick: Pick,
    shared: Shared,
    seat: Option<Seat>,
    kept_here: Option<u64>,
    reading_kept: Option<Task<()>>,
}

impl Picked {
    fn read(&self) -> Pick {
        let is_read = self.shared.loaded() && self.reading_kept.is_none();
        match is_read {
            true => Pick::Read(self.shared.value(AGENT).or(self.kept_here)),
            false => Pick::Unread,
        }
    }
}

impl Sharing for Quickchats {
    fn shared(&mut self) -> &mut Shared {
        &mut self.picked.shared
    }

    fn shared_changed(&mut self, _: Vec<String>, cx: &mut Context<Self>) {
        self.pick_moved(cx);
    }

    fn shared_loaded(&mut self, cx: &mut Context<Self>) {
        self.pick_moved(cx);
    }
}

impl Quickchats {
    pub(crate) fn follow_pick(&mut self, session: &Session, cx: &mut Context<Self>) {
        let seat = Seat::of(session);
        let stands = (self.account == session.account) & (self.picked.seat == seat);
        if stands {
            return;
        }
        self.picked.seat = seat.clone();
        self.picked.kept_here = None;
        let fields = vec![settings::field(AGENT, Kind::Number)];
        if let Err(refused) = Shared::open(self, PROGRAM, fields, seat, cx) {
            cx.log_refused("opening the shared quickchat settings", &refused);
        }
        let kept = cx.store().get::<u64>(AGENT);
        self.picked.reading_kept = Some(cx.land(kept, |view, kept, cx| {
            view.picked.reading_kept = None;
            match kept {
                Ok(Some(agent)) => {
                    view.picked.kept_here = Some(agent);
                    view.write_agent(Write::Offer, agent, cx);
                }
                Ok(None) => {}
                Err(refused) => cx.log_refused("the quickchat agent kept here", &refused),
            }
            view.pick_moved(cx);
        }));
        self.pick_moved(cx);
    }

    fn pick_moved(&mut self, cx: &mut Context<Self>) {
        let pick = self.picked.read();
        if self.picked.pick != pick {
            self.picked.pick = pick;
            cx.notify();
        }
    }

    pub(crate) fn pick(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.write_agent(Write::Edit, agent, cx);
    }

    fn write_agent(&mut self, write: Write, agent: u64, cx: &mut Context<Self>) {
        let agent = vec![(AGENT.to_owned(), Some(settings::encode(&agent)))];
        if let Err(refused) = Shared::edit(self, write, agent, cx) {
            cx.log_refused("sharing the quickchat agent", &refused);
        }
    }
}
