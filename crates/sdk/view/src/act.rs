//! An ask `host.act_asks` handed this view, held while the view acts on its item: answered once,
//! done or refused, or as let go when it is dropped unanswered.
use crate::host::Host;
use crate::methods::{ActAnswer, Acted, AnswerActed};

/// One ask to act on an item, answered once.
pub struct Acting {
    host: Host,
    ask: u64,
    answered: bool,
}

impl Acting {
    pub fn new(host: Host, ask: u64) -> Self {
        Self {
            host,
            ask,
            answered: false,
        }
    }

    pub fn done(mut self) {
        self.answer(Acted::Done);
    }

    pub fn refused(mut self, reason: String) {
        self.answer(Acted::Refused(reason));
    }

    fn answer(&mut self, outcome: Acted) {
        if std::mem::replace(&mut self.answered, true) {
            return;
        }
        let answer = ActAnswer {
            ask: self.ask,
            outcome,
        };
        self.host.notify::<AnswerActed>(answer);
    }
}

impl Drop for Acting {
    fn drop(&mut self) {
        self.answer(Acted::Cancelled);
    }
}
