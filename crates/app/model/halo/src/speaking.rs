//! An answer's words said as they form, on this node's feed of the attempt: a line for each event,
//! what came in one read joined into the next say. A say answers at once whoever hears it. Whether
//! this node has feeds is its halo's to tell, by the first say it takes or refuses. Of a request whose
//! words are encrypted the feed is too (`sealed_words::feed`), under a key drawn here for it.
use std::collections::VecDeque;

use abi::role::halo::LaneAsk;
use contract::talk::{self, Own, Text};
use contract::{Attempt, feed};
use model_wire::Event;
use model_wire::forming;
use program::{Ctx, Error};
use sealed_words::feed::Telling;

use crate::hosted;
use crate::sealing::Sealing;

pub(crate) struct Speaking {
    feed: Vec<u8>,
    unsaid: VecDeque<Event>,
    encrypted: Option<Telling>,
}

impl Speaking {
    pub(crate) fn new(attempt: &Attempt) -> Speaking {
        Speaking {
            feed: feed::named(attempt.call, attempt.turn),
            unsaid: VecDeque::new(),
            encrypted: None,
        }
    }

    /// Says how an encrypted feed begins. None where the halo takes no feed.
    pub(crate) async fn encrypted(
        ctx: &Ctx,
        attempt: &Attempt,
        own: &Own,
        sealing: &Sealing,
    ) -> Result<Option<Speaking>, Error> {
        let key = hosted::drawn(ctx).await?;
        let kept = Text {
            item: talk::feed_item(own),
            bytes: key.to_vec(),
        };
        let Some(sealed) = sealing.sealed(ctx, &[kept]).await?.pop() else {
            return Ok(None);
        };
        let (first, telling) = Telling::begin(key, &talk::begun(own, sealed));
        let speaking = Speaking {
            encrypted: Some(telling),
            ..Speaking::new(attempt)
        };
        Ok(speaking.says(ctx, first).await.ok().map(|()| speaking))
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
        let lines: Vec<u8> = self.unsaid.iter().flat_map(forming::line).collect();
        self.unsaid.clear();
        let bytes = match &mut self.encrypted {
            Some(telling) => telling.say(&lines),
            None => lines,
        };
        self.says(ctx, bytes).await
    }

    async fn says(&self, ctx: &Ctx, bytes: Vec<u8>) -> Result<(), Error> {
        let feed = self.feed.clone();
        let says = LaneAsk::Say { feed, bytes };
        hosted::lane(ctx, &says).await.map(drop)
    }
}
