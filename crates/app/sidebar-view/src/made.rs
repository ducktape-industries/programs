//! What was made or filed from here last. Its row comes last in the level it went into, most often far
//! out of sight, so Workspace reads that level to its end, and the first time the row is drawn before
//! the person the list goes to it and it is lit as it stands there.
use view::design;
use view::methods::SlotShowing;
use view::prelude::*;
use view::wire::Timing;
use view::{Div, Stateful};

use crate::menu::Over;
use crate::resources::Line;
use crate::workspace::{self, Holder};
use crate::{Mode, Sidebar, Spot};

/// Long enough for the list to have come to the row.
const CLEARS: Timing = Timing {
    delay_ms: 650,
    ..design::LIT
};

#[derive(Debug)]
pub(crate) struct Made {
    address: String,
    /// The folder it is on its way into. Without one hierarchy puts it where such things go.
    into: Option<u64>,
    is_shown: bool,
}

impl Sidebar {
    /// On a computer Workspace comes up beside what was made. On a phone that covers the sidebar, which
    /// stays at its place for whoever goes back.
    pub(crate) fn follow_made(
        &mut self,
        address: String,
        into: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if !self.phone.held {
            self.set_mode(Mode::Workspace, cx);
        }
        if let Some(folder) = into {
            self.fold_held(Holder::Folder(folder), true, cx);
        }
        *self.made = Some(Made {
            address,
            into,
            is_shown: false,
        });
        cx.notify();
    }

    pub(crate) fn settle_made(&mut self, cx: &mut Context<Self>) {
        let Some(made) = self.made.take() else {
            return;
        };
        let is_there = self.is_in_its_place(&made);
        let is_drawn = is_there & self.paints_workspace();
        if made.is_shown {
            match is_drawn {
                true => *self.made = Some(made),
                false => cx.notify(),
            }
            return;
        }
        let is_shown = is_drawn & self.is_uncovered();
        if is_shown {
            self.picked = Some(Spot::Filed(made.address.clone()));
            cx.notify();
        }
        if !is_there {
            let level = made.into.map_or(Holder::Top, Holder::Folder);
            self.read_on(&level, cx);
        }
        *self.made = Some(Made { is_shown, ..made });
    }

    fn is_in_its_place(&self, made: &Made) -> bool {
        match self.level_over(&Holder::Entry(made.address.clone())) {
            Some(Holder::Ungrouped(_)) | None => false,
            Some(level) => (made.into).is_none_or(|folder| level == Holder::Folder(folder)),
        }
    }

    /// Whether no menu is over the lines and none of them is carried.
    pub(crate) fn is_uncovered(&self) -> bool {
        matches!(self.over, Over::Nothing) & self.carrying.carried().is_none()
    }

    pub(crate) fn paints_workspace(&self) -> bool {
        let is_covered = self.attended.is_undrawn | self.phone.find.is_some();
        (self.mode == Mode::Workspace) & self.draws_the_list() & !is_covered
    }

    /// Whoever opens another thing has gone on from what they made.
    pub(crate) fn opened_past_what_was_made(&mut self, opened: &SlotShowing) {
        let address = workspace::address(&opened.program, &opened.item);
        let stays = |made: &Made| opened.retitled | (address.as_ref() == Some(&made.address));
        if self.made.as_ref().is_some_and(|made| !stays(made)) {
            *self.made = None;
        }
    }

    /// Whether this is the row of what was made, which the list has come to.
    pub(crate) fn is_newly_made(&self, line: &Line) -> bool {
        let Line::Filed { address, .. } = line else {
            return false;
        };
        let shown = self.made.as_ref().filter(|made| made.is_shown);
        shown.is_some_and(|made| made.address == *address)
    }
}

pub(crate) fn light(theme: &Theme) -> Stateful<Div> {
    let ground = div().absolute().inset_0();
    let words = theme.sidebar_foreground;
    design::lit(ground, "newly-made", theme.highlight, words, CLEARS)
}
