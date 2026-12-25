//! What Desk says of itself above its rows: that it started again, until the person puts that away,
//! and how it is behind their other devices, while it is.
use files_sealed::settings::{Abreast, Shared};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Sidebar;
use crate::render::{pressable, widely};

const STARTED_AGAIN: Note = Note {
    id: "desk-started-again",
    says: "Your Desk started again",
    more: Some("No device of yours could open the old one, so what only it held is gone."),
    act: Some(Act {
        id: "desk-started-again-heard",
        says: "Dismiss",
        does: "Dismiss this note about Desk",
        run: Shared::heard_started_again,
    }),
};
const COMING: Note = Note {
    id: "desk-coming",
    says: "Bringing your Desk here…",
    more: None,
    act: None,
};
const CATCHING_UP: Note = Note {
    says: "Catching up with your other devices…",
    ..COMING
};
const ELSEWHERE: Note = Note {
    id: "desk-elsewhere",
    says: "Your Desk is on your other devices",
    more: Some("Open Ducktape on one of them once, and it comes here in place of this one."),
    act: None,
};
const BEHIND: &str = "This Desk may be behind your other devices";
const WAITS_FOR_THEM: Note = Note {
    says: BEHIND,
    more: Some("Open Ducktape on one of them once, and this one catches up."),
    ..ELSEWHERE
};
const REFUSED: Note = Note {
    id: "desk-behind",
    says: BEHIND,
    more: Some("Its last update didn't go through. What you change here is kept until one does."),
    act: Some(Act {
        id: "desk-behind-again",
        says: "Try again",
        does: "Try again to catch up with your other devices",
        run: Shared::try_again,
    }),
};

struct Act {
    id: &'static str,
    says: &'static str,
    does: &'static str,
    run: fn(&mut Sidebar, &mut Context<Sidebar>),
}

pub(crate) struct Note {
    id: &'static str,
    says: &'static str,
    more: Option<&'static str>,
    act: Option<Act>,
}

impl Note {
    fn block(&self) -> Stateful<Div> {
        div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.says)
            .flex()
            .flex_none()
            .gap(space::SM)
    }

    pub(crate) fn words(&self) -> String {
        match self.more {
            Some(more) => format!("{}. {more}", self.says),
            None => self.says.to_owned(),
        }
    }

    fn turns(&self) -> bool {
        self.id == COMING.id
    }
}

impl Sidebar {
    pub(crate) fn waits_for_its_desk(&self) -> bool {
        !self.shared.has_joined() && self.shared.abreast() != Abreast::InStep
    }

    pub(crate) fn notes(&self) -> impl Iterator<Item = Note> + use<> {
        let started_again = self.shared.started_again().then_some(STARTED_AGAIN);
        let behind = match (self.shared.abreast(), self.shared.has_joined()) {
            (Abreast::InStep, _) => None,
            (Abreast::Receiving, false) => Some(COMING),
            (Abreast::Receiving, true) => Some(CATCHING_UP),
            (Abreast::WaitsForAKey, false) => Some(ELSEWHERE),
            (Abreast::WaitsForAKey, true) => Some(WAITS_FOR_THEM),
            (Abreast::Refused, _) => Some(REFUSED),
        };
        let is_this_readers = self.desk_ready();
        (started_again.into_iter().chain(behind)).filter(move |_| is_this_readers)
    }

    pub(crate) fn note(
        &self,
        note: Note,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let turning = note
            .turns()
            .then(|| design::spinner_toned("desk-coming-turns", note.says, theme.sidebar_muted));
        let words = design::beside(div())
            .flex()
            .flex_col()
            .text_size(design::text::CAPTION)
            .text_color(theme.sidebar_muted)
            .child(div().text_color(theme.sidebar_foreground).child(note.says))
            .children(note.more);
        let block = design::wraps(note.block(), ladder)
            .when(ladder.narrow, |block| block.justify_end())
            .items_start()
            .px(space::SM)
            .py(space::XS)
            .children(turning)
            .child(words);
        let Some(act) = note.act else {
            return block;
        };
        let pressed = div()
            .id(act.id)
            .flex_none()
            .cursor_pointer()
            .text_size(design::text::CAPTION)
            .text_color(theme.sidebar_foreground)
            .child(act.says)
            .on_click(cx.listener(move |view, _, window, cx| {
                (act.run)(view, cx);
                view.focus_desk(window);
            }));
        block.child(pressable(widely(pressed), act.does))
    }

    pub(crate) fn phone_note(
        &self,
        note: Note,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let turning = note
            .turns()
            .then(|| design::spinner("desk-coming-turns", note.says, theme));
        let words = design::beside(div())
            .text_type(ladder.secondary)
            .child(note.says)
            .children(
                note.more
                    .map(|more| div().text_color(theme.muted).child(more)),
            );
        let block = note
            .block()
            .flex_wrap()
            .justify_end()
            .items_center()
            .px(space::BLOCK)
            .py(space::SM)
            .children(turning)
            .child(words);
        let Some(act) = note.act else {
            return block;
        };
        let pressed = cx.listener(move |view, _: &ClickEvent, _, cx| (act.run)(view, cx));
        block.child(design::button(act.id, act.says, ladder, theme, pressed).small())
    }
}
