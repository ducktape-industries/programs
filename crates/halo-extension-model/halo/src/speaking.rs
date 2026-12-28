//! An answer's words said as they form, on this node's feed of the attempt: a line for each event,
//! what came in one read joined into the next say. A say answers at once whoever hears it, and one
//! this node refuses ends the speaking alone: the answer goes on, and lands as it would have.
use std::collections::VecDeque;

use abi::role::halo::LaneAsk;
use contract::{Attempt, feed};
use model_wire::Event;
use model_wire::forming;
use program::{Ctx, Error};

use crate::hosted;

pub(crate) struct Speaking {
    feed: Vec<u8>,
    unsaid: VecDeque<Event>,
}

impl Speaking {
    pub(crate) fn new(attempt: &Attempt) -> Speaking {
        Speaking {
            feed: feed::named(attempt.call, attempt.turn),
            unsaid: VecDeque::new(),
        }
    }

    pub(crate) fn heard(&mut self, event: &Event) {
        for event in forming::spoken(event) {
            forming::joined(&mut self.unsaid, event);
        }
    }

    pub(crate) async fn said(&mut self, ctx: &Ctx) -> Result<(), Error> {
        if self.unsaid.is_empty() {
            return Ok(());
        }
        let bytes = self.unsaid.iter().flat_map(forming::line).collect();
        self.unsaid.clear();
        let feed = self.feed.clone();
        hosted::lane(ctx, &LaneAsk::Say { feed, bytes })
            .await
            .map(drop)
    }
}
