//! What stands above everything else in the sidebar: that one computer alone keeps the network, for its
//! owners, and what Desk says of itself, that it started again and what keeps it from being the same on
//! the person's devices. Each goes once it is over, and the first two as soon as the person puts them
//! away. A note names other devices only where the account has some. It comes in while no pointer is
//! over the sidebar and nothing is open there, since it pushes what stands under it down.
use files_sealed::settings::{Abreast, Refusal, Shared};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Sidebar;
use crate::render::{pressable, widely};

const STARTED_AGAIN: Note = Note {
    id: "desk-started-again",
    says: crate::sentences::your_desk_started_again,
    more: Some(crate::sentences::no_device_of_yours_could),
    why: None,
    act: Some(Act {
        id: "desk-started-again-heard",
        says: design::DISMISS,
        does: crate::sentences::dismiss_this_note_about_desk,
        run: Shared::heard_started_again,
    }),
    guide: None,
};
const COMING: Note = Note {
    id: "desk-coming",
    says: crate::sentences::bringing_your_desk_here,
    more: None,
    why: None,
    act: None,
    guide: None,
};
const SYNCING: Note = Note {
    id: "desk-coming",
    says: crate::sentences::syncing_your_desk,
    more: None,
    why: None,
    act: None,
    guide: None,
};
const ELSEWHERE: Note = Note {
    id: "desk-elsewhere",
    says: crate::sentences::your_desk_is_on_your,
    more: Some(crate::sentences::open_ducktape_on_one_of),
    why: None,
    act: None,
    guide: None,
};
const WAITS_FOR_THEM: Note = Note {
    id: "desk-elsewhere",
    says: crate::sentences::this_desk_may_be_behind,
    more: Some(crate::sentences::open_ducktape_on_one_of_them),
    why: None,
    act: None,
    guide: None,
};
const WAITS_FOR_A_COPY: Note = Note {
    id: "desk-copied",
    says: crate::sentences::your_desk_may_be_newer,
    more: Some(crate::sentences::if_there_is_one_open),
    why: None,
    act: None,
    guide: None,
};
const STAYS_HERE: Note = Note {
    id: "desk-stays-here",
    says: crate::sentences::your_desk_stays_on_this,
    more: Some(crate::sentences::files_on_this_network_is),
    why: None,
    act: None,
    guide: None,
};
const TRY_AGAIN: Act = Act {
    id: "desk-refused-again",
    says: design::TRY_AGAIN,
    does: crate::sentences::try_to_sync_your_desk,
    run: Shared::try_again,
};

struct Act {
    id: &'static str,
    says: Words,
    does: Words,
    run: fn(&mut Sidebar, &mut Context<Sidebar>),
}

pub(crate) struct Note {
    id: &'static str,
    says: Words,
    more: Option<Words>,
    why: Option<String>,
    act: Option<Act>,
    /// Where a web page says what to do about it.
    guide: Option<String>,
}

impl Note {
    fn refused(refusal: &Refusal) -> Self {
        const KEPT: Words = crate::sentences::what_you_change_is_kept;
        Self {
            id: "desk-refused",
            says: crate::sentences::your_desk_didnt_sync,
            more: refusal.is_kept.then_some(KEPT),
            why: Some(design::sentence(&refusal.why)),
            act: Some(TRY_AGAIN),
            guide: None,
        }
    }

    fn of_one_computer(guide: String) -> Self {
        Self {
            id: "one-computer",
            says: crate::sentences::this_network_lives_on_one,
            more: Some(crate::sentences::if_it_breaks_everything_written),
            why: None,
            act: Some(Act {
                id: "one-computer-heard",
                says: design::DISMISS,
                does: crate::sentences::dismiss_this_note_about_one,
                run: Sidebar::heard_of_one_computer,
            }),
            guide: Some(guide),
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

    fn more(&self) -> Option<String> {
        let why = (self.why.as_ref()).map(|why| say!(reason_why, why));
        match (self.more, why) {
            (Some(more), Some(why)) => Some(format!("{more} {why}")),
            (more, why) => more.map(Words::to_owned).or(why),
        }
    }

    pub(crate) fn words(&self) -> String {
        match self.more() {
            Some(more) => format!("{}. {more}", self.says),
            None => self.says.to_owned(),
        }
    }

    fn turns(&self) -> bool {
        self.id == COMING.id
    }

    /// What it says takes the whole line where a guide and a press share the one under it.
    fn beside(&self, says: Div) -> Div {
        match self.guide {
            Some(_) => says.w_full(),
            None => design::beside(says),
        }
    }

    fn guide(&self, ladder: &Ladder, theme: &Theme, tone: Hsla) -> Option<Stateful<Div>> {
        let guide = self.guide.as_ref()?;
        let says = crate::sentences::how_to_keep_a_second_copy;
        let link = design::link("one-computer-guide", says, guide, ladder, theme);
        Some(link.flex_auto().whitespace_normal().text_color(tone))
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
            (Abreast::WaitsForACopy, _) => Some(WAITS_FOR_A_COPY),
            (Abreast::Refused, _) => self.shared.refusal().map(Note::refused),
        };
        let one_computer = self.guide_to_a_second_copy().map(Note::of_one_computer);
        let is_this_readers = self.desk_ready();
        let notes = one_computer.into_iter().chain(started_again).chain(behind);
        notes.filter(move |_| is_this_readers)
    }

    pub(crate) fn settle_notes(&mut self) {
        let is_left_alone = self.is_left_alone();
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
        let words = note
            .beside(div())
            .flex()
            .flex_col()
            .text_type(design::text::SECONDARY)
            .text_color(theme.sidebar_muted)
            .child(div().text_color(theme.sidebar_foreground).child(note.says))
            .children(note.more());
        let guide = note.guide(ladder, theme, theme.sidebar_foreground);
        let guide = guide.map(widely);
        let block = design::wraps(note.block(), ladder)
            .when(ladder.narrow, |block| block.justify_end())
            .when(guide.is_some(), |block| {
                block.flex_wrap().gap_y(space::XS).justify_end()
            })
            .items_start()
            .px(space::SM)
            .py(space::XS)
            .children(turning)
            .child(words)
            .children(guide);
        let Some(act) = note.act else {
            return block;
        };
        let pressed = div()
            .id(act.id)
            .flex_none()
            .text_type(design::text::SECONDARY)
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
        let words = note
            .beside(div())
            .text_type(ladder.secondary)
            .child(note.says)
            .children(
                note.more()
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
            .child(words)
            .children(note.guide(ladder, theme, theme.foreground));
        let Some(act) = note.act else {
            return block;
        };
        let pressed = cx.listener(move |view, _: &ClickEvent, _, cx| (act.run)(view, cx));
        block.child(design::button(act.id, act.says, ladder, theme, pressed).small())
    }
}
