//! The reader's question kept in the device's store until it is posted: its words, and once it went
//! out the message id it went under, so a question the app closed over is looked for and never asked
//! twice.
use std::collections::BTreeMap;

use quickchat_ask::{Asking, Question};
use view::methods::{decode, encode};
use view::prelude::*;
use view::unsent::{Records, Writes};

use crate::Quickchats;

const QUESTION: &str = "question";

type Kept = (String, Option<Question>);

impl Writes for Quickchats {
    fn records(&mut self) -> &mut Records {
        &mut self.records
    }

    fn writer(&self) -> Option<u64> {
        self.account
    }

    fn written(&self) -> BTreeMap<String, Vec<u8>> {
        let kept: Kept = (self.draft.text(), self.asking().question().cloned());
        let is_nothing = self.draft.is_blank() & kept.1.is_none();
        let question = (!is_nothing).then(|| (QUESTION.to_owned(), encode(&kept)));
        question.into_iter().collect()
    }

    fn take_up(&mut self, _: &str, words: Option<&[u8]>, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        let kept = words.map_or(Ok(Kept::default()), decode::<Kept>);
        let Ok((text, question)) = kept else {
            return;
        };
        self.draft.reset(text);
        if self.asking().sending() {
            return;
        }
        self.asking.insert(account, Asking::from(question));
        let posted = move |view: &mut Self, text: &str, _, cx: &mut Context<Self>| {
            view.posted(account, text);
            cx.notify();
        };
        let runs_as = self.runs_as.clone();
        quickchat_ask::look(self, Self::asking_of(account), runs_as, posted, cx);
    }

    fn hand_over(&mut self, _: &mut Context<Self>) {
        self.draft.reset("");
    }
}
