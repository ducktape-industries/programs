//! An answer's words said as they form, on this node's feed of the attempt: a line for each event,
//! what came in one read joined into the next say. A say answers at once whoever hears it. Whether
//! this node has feeds is its halo's to tell, by the first say it takes or refuses. Of a request whose
//! words are encrypted the feed is too (`sealed_words::feed`), and it ends with the whole answer.
use std::collections::VecDeque;

use abi::role::halo::LaneAsk;
use contract::{Attempt, feed};
use model_wire::Event;
use model_wire::forming;
use program::{Ctx, Error, code, wrong_state};
use sealed_words::feed::{Begun, Key, Said, Telling};

use crate::hosted;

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

    /// Says how an encrypted feed begins. Refused with `WRONG_STATE` while another run says it.
    pub(crate) async fn encrypted(
        ctx: &Ctx,
        attempt: &Attempt,
        key: &Key,
        begun: &Begun,
    ) -> Result<Speaking, Error> {
        let (first, telling) = Telling::begin(key, begun);
        let speaking = Speaking {
            encrypted: Some(telling),
            ..Speaking::new(attempt)
        };
        speaking.says(ctx, first).await?;
        Ok(speaking)
    }

    /// Whether another run is answering the attempt now: it says the feed, which nobody else can then.
    pub(crate) async fn is_said(ctx: &Ctx, attempt: &Attempt) -> bool {
        let says = Speaking::new(attempt).says(ctx, Vec::new()).await;
        says.is_err_and(|refused| refused.code == code::WRONG_STATE)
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
        let lines = self.unsaid.iter().flat_map(forming::line).collect();
        self.unsaid.clear();
        let bytes = match &mut self.encrypted {
            Some(telling) => telling.say(&Said::Words(lines)),
            None => lines,
        };
        self.says(ctx, bytes).await
    }

    /// Says the whole answer to a request whose words are encrypted, for an app to have it landed.
    pub(crate) async fn answers(&mut self, ctx: &Ctx, answer: Vec<u8>) -> Result<(), Error> {
        let Some(telling) = &mut self.encrypted else {
            return Err(wrong_state("an answer in the clear lands by itself"));
        };
        let bytes = telling.say(&Said::Answer(answer));
        self.says(ctx, bytes).await
    }

    async fn says(&self, ctx: &Ctx, bytes: Vec<u8>) -> Result<(), Error> {
        let feed = self.feed.clone();
        let says = LaneAsk::Say { feed, bytes };
        hosted::lane(ctx, &says).await.map(drop)
    }
}
