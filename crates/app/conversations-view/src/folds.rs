//! The Details folds and snippets a reader opened in place, by the key each is drawn under.
use std::collections::BTreeSet;

use view::prelude::*;

use crate::Conversation;

#[derive(Default)]
pub(crate) struct Folds {
    opened: BTreeSet<String>,
}

impl Conversation {
    pub(crate) fn opened(&self, key: &str) -> bool {
        self.folds.opened.contains(key)
    }

    pub(crate) fn opened_under(&self, prefix: &str) -> Vec<String> {
        (self.folds.opened.range(prefix.to_owned()..))
            .take_while(|key| key.starts_with(prefix))
            .cloned()
            .collect()
    }

    pub(crate) fn toggle_opened(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.folds.opened.remove(key) {
            self.folds.opened.insert(key.to_owned());
        }
        cx.notify();
    }
}
