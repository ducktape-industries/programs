//! A frame its embedder puts away (`Given::hidden`). It stands as it was for as long as the host has
//! it on the screen, as in the page that slides off a phone. Then it leaves its conversation, stands
//! no question, plays nothing and draws nothing. Shown again, it opens the place a route named
//! meanwhile, or the one it left.
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::Conversation;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sight {
    #[default]
    Shown,
    Hidden(Option<Opens>),
    /// Told to go, and still on the screen.
    Leaving,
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
            (Sight::Shown, true) => self.sight = Sight::Leaving,
            (Sight::Shown | Sight::Leaving, false) => {}
            (Sight::Hidden(opens), false) => self.come_into_sight(opens, cx),
            (put_away, true) => self.sight = put_away,
        }
        self.leaves_once_unseen();
    }

    pub(crate) fn leaves_once_unseen(&mut self) {
        let is_gone = matches!(self.sight, Sight::Leaving) & !self.reads.visible;
        if is_gone {
            self.sight = Sight::Hidden(self.leave_sight());
        }
    }

    pub(crate) fn is_put_away(&self) -> bool {
        !matches!(self.sight, Sight::Shown)
    }

    /// A frame that was put away reads no other place before it is shown again.
    pub(crate) fn opens_once_shown(&mut self, next: Opens) {
        self.leave_sight();
        self.sight = Sight::Hidden(Some(next));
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
