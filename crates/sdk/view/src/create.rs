//! An ask `host.create_asks` handed this view, held while the view makes the thing: answered once,
//! with the item made, or as let go when it is dropped unanswered.
use crate::host::Host;
use crate::methods::{AnswerCreated, CreateAnswer};

/// One ask to make a thing, answered once.
pub struct Asked {
    host: Host,
    ask: u64,
    answered: bool,
}

impl Asked {
    pub fn new(host: Host, ask: u64) -> Self {
        Self {
            host,
            ask,
            answered: false,
        }
    }

    pub fn made(mut self, item: String) {
        self.answer(Some(item));
    }

    fn answer(&mut self, item: Option<String>) {
        if std::mem::replace(&mut self.answered, true) {
            return;
        }
        let answer = CreateAnswer {
            ask: self.ask,
            item,
        };
        self.host.notify::<AnswerCreated>(answer);
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.answer(None);
    }
}
