//! A frame its embedder keeps out of sight (`Given::hidden`): it leaves its conversation, stands no
//! question, plays nothing and draws nothing, for the host shows its last drawing as it comes back.
//! Shown again, it opens the place a route named meanwhile, or the one it left.
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::Conversation;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sight {
    #[default]
    Shown,
    Hidden(Option<Opens>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Opens {
    Left {
        place: String,
        thread: Option<u64>,
    },
    Routed {
        place: String,
        seq: u64,
        thread: Option<u64>,
    },
}

impl Conversation {
    pub(crate) fn is_out_of_sight(&self) -> bool {
        matches!(self.sight, Sight::Hidden(_))
    }

    pub(crate) fn sighted(&mut self, hidden: bool, cx: &mut Context<Self>) {
        match (std::mem::take(&mut self.sight), hidden) {
            (Sight::Shown, true) => self.sight = Sight::Hidden(self.leave_sight()),
            (Sight::Hidden(opens), false) => self.come_into_sight(opens, cx),
            (same, _) => self.sight = same,
        }
    }

    fn leave_sight(&mut self) -> Option<Opens> {
        let thread = self.alone();
        self.enlarge(None);
        self.opening = None;
        self.files_mut().silence();
        self.route_landing = None;
        let place = self.leave_room()?;
        Some(Opens::Left { place, thread })
    }

    fn come_into_sight(&mut self, opens: Option<Opens>, cx: &mut Context<Self>) {
        match opens {
            Some(Opens::Routed { place, seq, thread }) => self.routed_to(place, seq, thread, cx),
            Some(Opens::Left {
                place,
                thread: Some(root),
            }) => self.open_routed_thread(place, root, root, cx),
            Some(Opens::Left {
                place,
                thread: None,
            }) => self.open_at(place, 0, cx),
            None => {}
        }
    }
}
