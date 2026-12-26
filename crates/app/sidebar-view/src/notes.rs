//! What Desk says of itself above its rows: that it started again, until the person puts that away,
//! and what keeps it from being the same on their devices, while something does. A note names other
//! devices only where the account has some. It comes in while no pointer is over the sidebar and
//! nothing is open there, since it pushes what stands under it down.
use std::borrow::Cow;

use files_sealed::settings::{Abreast, Refusal, Shared};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Sidebar;
use crate::menu::Over;
use crate::render::{pressable, widely};

const STARTED_AGAIN: Note = Note {
    id: "desk-started-again",
    says: "Your Desk started again",
    more: Some(Cow::Borrowed(
        "No device of yours could open the old one, so what only it held is gone.",
    )),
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
const SYNCING: Note = Note {
    id: "desk-coming",
    says: "Syncing your Desk…",
    more: None,
    act: None,
};
const ELSEWHERE: Note = Note {
    id: "desk-elsewhere",
    says: "Your Desk is on your other devices",
    more: Some(Cow::Borrowed(
        "Open Ducktape on one of them once, and it comes here in place of this one.",
    )),
    act: None,
};
const WAITS_FOR_THEM: Note = Note {
    id: "desk-elsewhere",
    says: "This Desk may be behind your other devices",
    more: Some(Cow::Borrowed(
        "Open Ducktape on one of them once, and this one catches up.",
    )),
    act: None,
};
const STAYS_HERE: Note = Note {
    id: "desk-stays-here",
    says: "Your Desk stays on this device",
    more: Some(Cow::Borrowed(
        "Files on this network is missing or too old to share it with your other devices. Get the newest one in Software.",
    )),
    act: None,
};
const TRY_AGAIN: Act = Act {
    id: "desk-refused-again",
    says: "Try again",
    does: "Try to sync your Desk again",
    run: Shared::try_again,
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
    more: Option<Cow<'static, str>>,
    act: Option<Act>,
}

impl Note {
    fn refused(refusal: &Refusal) -> Self {
        let why = design::sentence(&refusal.why);
        let more = match refusal.is_kept {
            true => format!("What you change is kept on this device. The reason: {why}"),
            false => format!("The reason: {why}"),
        };
        Self {
            id: "desk-refused",
            says: "Your Desk didn't sync",
            more: Some(Cow::Owned(more)),
            act: Some(TRY_AGAIN),
        }
    }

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
        match &self.more {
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
        let has_what_it_can = matches!(self.shared.abreast(), Abreast::InStep | Abreast::OnItsOwn);
        !(self.shared.has_joined() | has_what_it_can)
    }

    pub(crate) fn notes(&self) -> impl Iterator<Item = Note> + use<> {
        let started_again = self.shared.started_again().then_some(STARTED_AGAIN);
        let behind = match (self.shared.abreast(), self.shared.has_joined()) {
            (Abreast::InStep, _) => None,
            (Abreast::OnItsOwn, _) => Some(STAYS_HERE),
            (Abreast::Receiving, _) => Some(COMING),
            (Abreast::TriesAgain, _) => Some(SYNCING),
            (Abreast::WaitsForAKey, false) => Some(ELSEWHERE),
            (Abreast::WaitsForAKey, true) => Some(WAITS_FOR_THEM),
            (Abreast::Refused, _) => self.shared.refusal().map(Note::refused),
        };
        let is_this_readers = self.desk_ready();
        (started_again.into_iter().chain(behind)).filter(move |_| is_this_readers)
    }

    pub(crate) fn settle_notes(&mut self) {
        let is_left_alone = !self.attended.pointed_at & matches!(self.over, Over::Nothing);
        let has_one = self.notes().next().is_some();
        self.notes_in_sight = has_one & (self.notes_in_sight | is_left_alone);
    }

    pub(crate) fn has_a_note_to_show(&self) -> bool {
        !self.notes_in_sight & self.notes().next().is_some()
    }

    /// The notes in sight, each as `drawn` draws it, in a fold that opens and shuts by its height,
    /// so what stands under it goes along.
    pub(crate) fn notes_drawn(
        &self,
        mut drawn: impl FnMut(Note) -> Stateful<Div>,
    ) -> Stateful<Div> {
        let notes = (self.notes_in_sight)
            .then(|| (div().flex().flex_col()).children(self.notes().map(&mut drawn)));
        design::unfolded("sidebar-notes-held", notes).flex_none()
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
            .children(note.more.clone().map(Cow::into_owned));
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
                (note.more.clone())
                    .map(|more| div().text_color(theme.muted).child(more.into_owned())),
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
