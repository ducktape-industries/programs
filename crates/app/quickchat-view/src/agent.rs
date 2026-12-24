//! The agent the reader picked to ask, one for all of the account's devices through files-sealed
//! settings. An earlier build kept it on each device alone: that one is offered to the shared
//! settings, and stands here until they hold one.
use files_sealed::settings::{self, Kind, Seat, Shared, Sharing, Write};
use view::prelude::*;

use crate::Quickchats;

const PROGRAM: &str = "quickchat";
pub(crate) const AGENT: &str = "agent";

impl Sharing for Quickchats {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_changed(&mut self, _: Vec<String>, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn shared_loaded(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl Quickchats {
    pub(crate) fn share_agent(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        self.kept_here = None;
        let fields = vec![settings::field(AGENT, Kind::Number)];
        if let Err(refused) = Shared::open(self, PROGRAM, fields, seat, cx) {
            cx.log_refused("opening the shared quickchat settings", &refused);
        }
        let kept = cx.store().get::<u64>(AGENT);
        self.reading_kept = Some(cx.land(kept, |view, kept, cx| {
            view.reading_kept = None;
            match kept {
                Ok(Some(agent)) => {
                    view.kept_here = Some(agent);
                    view.write_agent(Write::Offer, agent, cx);
                }
                Ok(None) => {}
                Err(refused) => cx.log_refused("the quickchat agent kept here", &refused),
            }
            cx.notify();
        }));
    }

    pub(crate) fn picked(&self) -> Option<u64> {
        self.shared.value(AGENT).or(self.kept_here)
    }

    pub(crate) fn has_read_the_pick(&self) -> bool {
        self.shared.loaded() && self.reading_kept.is_none()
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
