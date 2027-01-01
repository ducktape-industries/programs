//! What a person had in front of them on this device, the last one left first: an item of a program, or
//! the program's own screen. A window's front pane is written down as something else comes before it,
//! by the one window that files for this reader, and an empty tab reads it (`new_tab.rs`).
//! Desk can't say it: its rows keep no time, and go to the account's other devices, so each would be
//! a write on the network for every turn from one tab to another.
use borsh::{BorshDeserialize, BorshSerialize};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::host::malformed;
use view::methods::{ChainHeads, SlotPane};
use view::prelude::*;

use crate::{Sidebar, model, shape};

const KEPT: usize = 48;

/// What stood in front, by the title it had as it was left, and when that was by the chain's time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub(crate) struct Left {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) title: String,
    pub(crate) at: u64,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub(crate) struct Lately(Vec<Left>);

impl Lately {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Left> {
        self.0.iter()
    }

    pub(crate) fn leave(&mut self, pane: SlotPane, at: u64) {
        (self.0).retain(|left| (&left.program, &left.item) != (&pane.program, &pane.item));
        let left = Left {
            program: pane.program,
            item: pane.item,
            title: pane.title,
            at,
        };
        self.0.insert(0, left);
        self.0.truncate(KEPT);
    }
}

/// The pane in front as the slot told it last, and those left since that wait to be written down.
#[derive(Default)]
pub(crate) struct Front {
    pane: Option<SlotPane>,
    left: Vec<SlotPane>,
    writing: Option<Task<()>>,
}

impl Sidebar {
    pub(crate) fn settle_lately(&mut self, cx: &mut Context<Self>) {
        let front = model::in_front(&self.slot.windows).cloned();
        if self.front.pane == front {
            return;
        }
        let place = |pane: &SlotPane| (pane.program.clone(), pane.item.clone());
        let stays = self.front.pane.as_ref().map(place) == front.as_ref().map(place);
        let before = std::mem::replace(&mut self.front.pane, front);
        let Some(left) = before.filter(|_| !stays & self.files_here()) else {
            return;
        };
        let is_writing = !self.front.left.is_empty();
        self.front.left.push(left);
        if !is_writing {
            self.write_what_was_left(cx);
        }
    }

    fn write_what_was_left(&mut self, cx: &mut Context<Self>) {
        let store = cx.store();
        let mut heads = cx.host().subscribe::<ChainHeads>(());
        let read = async move {
            let told = heads.next().await;
            let head = told
                .unwrap_or_else(|| Err(malformed(as_is!("the chain told no time").to_owned())))?;
            let lately = store.get::<Lately>(shape::LATELY).await?;
            Ok((head.time, lately.unwrap_or_default()))
        };
        self.front.writing = Some(cx.land(read, |view, read: Result<_, Error>, cx| {
            let left = std::mem::take(&mut view.front.left);
            match read {
                Ok((now, mut lately)) => {
                    for pane in left {
                        lately.leave(pane, now);
                    }
                    shape::keep_lately(&cx.store(), &lately);
                }
                Err(refused) => cx.log_refused("what was in front before", &refused),
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(program: &str, item: &str) -> SlotPane {
        SlotPane {
            program: program.to_owned(),
            item: item.to_owned(),
            title: format!("#{item}"),
        }
    }

    fn items(lately: &Lately) -> Vec<&str> {
        lately.iter().map(|left| left.item.as_str()).collect()
    }

    #[test]
    fn what_was_left_last_comes_first_and_stands_once() {
        let mut lately = Lately::default();
        for (at, item) in ["a", "b", "a"].into_iter().enumerate() {
            lately.leave(pane("chat", item), at as u64);
        }
        assert_eq!(items(&lately), ["a", "b"]);
        assert_eq!(lately.0[0].at, 2);
    }

    #[test]
    fn as_many_are_kept_as_there_are_places() {
        let mut lately = Lately::default();
        for at in 0..KEPT + 3 {
            lately.leave(pane("chat", &at.to_string()), at as u64);
        }
        assert_eq!(lately.0.len(), KEPT);
        assert_eq!(items(&lately)[0], (KEPT + 2).to_string());
    }
}
