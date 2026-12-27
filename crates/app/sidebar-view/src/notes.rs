//! What Desk says of itself above its rows: that it started again, until the person puts that away,
//! and what keeps it from being the same on their devices, while something does. A note names other
//! devices only where the account has some. It comes in while no pointer is over the sidebar and
//! nothing is open there, since it pushes what stands under it down.
use files_sealed::settings::{Abreast, Refusal, Shared};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Sidebar;
use crate::render::{pressable, widely};

const STARTED_AGAIN: Note = Note {
    id: "desk-started-again",
    says: Words::new("Your Desk started again", "데스크를 새로 시작했습니다"),
    more: Some(Words::new(
        "No device of yours could open the old one, so what only it held is gone.",
        "어느 기기에서도 이전 데스크를 열지 못해 거기에만 있던 내용은 사라졌습니다.",
    )),
    why: None,
    act: Some(Act {
        id: "desk-started-again-heard",
        says: design::DISMISS,
        does: Words::new("Dismiss this note about Desk", "데스크 안내 닫기"),
        run: Shared::heard_started_again,
    }),
};
const COMING: Note = Note {
    id: "desk-coming",
    says: Words::new(
        "Bringing your Desk here…",
        "데스크를 이 기기로 가져오는 중…",
    ),
    more: None,
    why: None,
    act: None,
};
const SYNCING: Note = Note {
    id: "desk-coming",
    says: Words::new("Syncing your Desk…", "데스크 동기화 중…"),
    more: None,
    why: None,
    act: None,
};
const ELSEWHERE: Note = Note {
    id: "desk-elsewhere",
    says: Words::new(
        "Your Desk is on your other devices",
        "데스크가 다른 기기에 있습니다",
    ),
    more: Some(Words::new(
        "Open Ducktape on one of them once, and it comes here in place of this one.",
        "다른 기기에서 Ducktape를 한 번 열면 이 데스크가 그 기기의 데스크로 바뀝니다.",
    )),
    why: None,
    act: None,
};
const WAITS_FOR_THEM: Note = Note {
    id: "desk-elsewhere",
    says: Words::new(
        "This Desk may be behind your other devices",
        "데스크가 최신 상태가 아닐 수 있습니다",
    ),
    more: Some(Words::new(
        "Open Ducktape on one of them once, and this one catches up.",
        "다른 기기에서 Ducktape를 한 번 열면 이 데스크도 동기화됩니다.",
    )),
    why: None,
    act: None,
};
const STAYS_HERE: Note = Note {
    id: "desk-stays-here",
    says: Words::new(
        "Your Desk stays on this device",
        "데스크는 이 기기에만 저장됩니다",
    ),
    more: Some(Words::new(
        "Files on this network is missing or too old to share it with your other devices. Get the newest one in Software.",
        "이 네트워크에 Files가 없거나 버전이 낮아 다른 기기와 동기화할 수 없습니다. Software에서 최신 버전을 받으세요.",
    )),
    why: None,
    act: None,
};
const TRY_AGAIN: Act = Act {
    id: "desk-refused-again",
    says: design::TRY_AGAIN,
    does: Words::new("Try to sync your Desk again", "데스크 다시 동기화"),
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
}

impl Note {
    fn refused(refusal: &Refusal) -> Self {
        const KEPT: Words = Words::new(
            "What you change is kept on this device.",
            "변경 사항은 이 기기에 저장됩니다.",
        );
        Self {
            id: "desk-refused",
            says: Words::new("Your Desk didn't sync", "데스크를 동기화하지 못했습니다"),
            more: refusal.is_kept.then_some(KEPT),
            why: Some(design::sentence(&refusal.why)),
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

    fn more(&self) -> Option<String> {
        let why = (self.why.as_ref())
            .map(|why| says!(format!("The reason: {why}"), format!("이유: {why}")));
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
        let words = design::beside(div())
            .flex()
            .flex_col()
            .text_size(design::text::CAPTION)
            .text_color(theme.sidebar_muted)
            .child(div().text_color(theme.sidebar_foreground).child(note.says))
            .children(note.more());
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
            .child(words);
        let Some(act) = note.act else {
            return block;
        };
        let pressed = cx.listener(move |view, _: &ClickEvent, _, cx| (act.run)(view, cx));
        block.child(design::button(act.id, act.says, ladder, theme, pressed).small())
    }
}
