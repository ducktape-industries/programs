//! The seated account's boards with something unsent, each in a record of the device's store
//! (`view::unsent::Slots`): what a pane that is gone left unsent goes on in this one, under the
//! requests it was first sent with.
use std::collections::BTreeMap;

use view::methods::{decode, encode};
use view::prelude::*;
use view::unsent::{Sends, Slots};

use crate::keep::Unsent;
use crate::{Editor, Sketches};

impl Sends for Sketches {
    fn slots(&mut self) -> &mut Slots {
        &mut self.slots
    }
    fn writer(&self) -> Option<u64> {
        self.session.account
    }
    fn unsent(&self) -> BTreeMap<String, Vec<u8>> {
        let here = self.editors().filter_map(Editor::kept);
        here.filter(|kept| self.seated(kept.place))
            .map(|kept| (kept.place.1.to_string(), encode(&kept)))
            .collect()
    }
    fn go_on_with(&mut self, _: &str, words: &[u8], cx: &mut Context<Self>) -> bool {
        let kept = decode::<Unsent>(words).ok();
        let Some(kept) = kept.filter(|kept| self.seated(kept.place)) else {
            return false;
        };
        let place = kept.place;
        let editor = Editor::from(kept);
        let refused = editor.rejected.last().map(|(_, why)| why.clone());
        self.left.insert(place, editor);
        if self.editor.place == Some(place) {
            self.enter(cx);
        } else {
            self.follow(place, cx);
            self.refresh(place, cx);
        }
        if let Some(why) = refused {
            self.say_elsewhere(place, &why);
        }
        true
    }
    fn recorded(&mut self, name: &str, is_recorded: bool) {
        let place = self.session.account.zip(name.parse().ok());
        if let Some(editor) = place.and_then(|place| self.at(place)) {
            editor.is_recorded = is_recorded;
        }
    }
}
