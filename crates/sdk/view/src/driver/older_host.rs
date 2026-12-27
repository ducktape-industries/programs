//! The line a view draws above its root while its host lacks what the view asks for. Closed by
//! the person, it stays closed for this host's level and this view's, kept in the view's store
//! where the view declares `store`, and shows again once either level differs.
use std::cell::RefCell;
use std::rc::Rc;

use borsh::{BorshDeserialize, BorshSerialize};

use crate::prelude::*;
use crate::{host, store, wire};

const OLDER_HOST: Words = Words::new(
    "This app is older than this view. Update the app to see everything.",
    "앱이 이 화면보다 오래됐습니다. 모두 보려면 앱을 업데이트하세요.",
);
const CLOSED_FOR: &str = "view-sdk/older-host-closed-for";

/// Where the line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// The host answers everything the view asked.
    Unneeded,
    /// The host lacks a kind, and the view's store has yet to say whether it was closed.
    Reading,
    /// Drawn above the view's root.
    Shown,
    /// Closed by the person for these levels.
    Closed,
}

/// The levels a closed line stays closed for: the host's, `None` from a host that says nothing
/// of what it answers, and the view's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Levels {
    host: Option<u32>,
    view: u32,
}

impl Levels {
    fn host_floats_its_controls(&self) -> bool {
        self.host.is_none_or(|level| level < wire::TITLE_ROW_LEVEL)
    }
}

struct State {
    line: Line,
    levels: Levels,
    keeps_closed: bool,
    drawn: bool,
}

/// The line's one owner: the driver tells it what the host lacks, the store answers it and the
/// person closes it.
#[derive(Clone)]
pub(super) struct OlderHost(Rc<RefCell<State>>);

impl OlderHost {
    pub(super) fn new(keeps_closed: bool) -> Self {
        Self(Rc::new(RefCell::new(State {
            line: Line::Unneeded,
            levels: Levels {
                host: None,
                view: wire::WIRE_LEVEL,
            },
            keeps_closed,
            drawn: false,
        })))
    }

    pub(super) fn heard(&self, app: &App, lacked: &[String]) {
        let lacking = !lacked.is_empty();
        let was_lacking = self.0.borrow().line != Line::Unneeded;
        if lacking == was_lacking {
            return;
        }
        if !lacking {
            self.0.borrow_mut().line = Line::Unneeded;
            return;
        }
        let host = app.host();
        host.log(format!("{OLDER_HOST} This app answers none of {lacked:?}."));
        let keeps_closed = {
            let mut state = self.0.borrow_mut();
            state.levels = Levels {
                host: host.hosted_level(),
                view: wire::WIRE_LEVEL,
            };
            state.line = match state.keeps_closed {
                true => Line::Reading,
                false => Line::Shown,
            };
            state.keeps_closed
        };
        if keeps_closed {
            let closed_for = store::get::<Levels>(&host, CLOSED_FOR);
            let owner = self.clone();
            app.spawn(async move |_| owner.read(closed_for.await))
                .detach();
        }
    }

    fn read(&self, closed_for: Result<Option<Levels>, host::Error>) {
        let mut state = self.0.borrow_mut();
        if state.line != Line::Reading {
            return;
        }
        let closed_for_these = closed_for.ok().flatten() == Some(state.levels);
        state.line = match closed_for_these {
            true => Line::Closed,
            false => Line::Shown,
        };
    }

    fn close(&self, host: &Host) {
        let mut state = self.0.borrow_mut();
        state.line = Line::Closed;
        if state.keeps_closed {
            store::set(host, CLOSED_FOR, Some(&state.levels));
        }
    }

    pub(super) fn draws(&self) -> bool {
        self.0.borrow().line == Line::Shown
    }

    pub(super) fn draws_anew(&self) -> bool {
        let mut state = self.0.borrow_mut();
        let draws = state.line == Line::Shown;
        let anew = draws != state.drawn;
        state.drawn = draws;
        anew
    }

    pub(super) fn above(&self, view: AnyElement, theme: &Theme, touch: bool) -> AnyElement {
        let ladder = design::ladder(touch);
        let owner = self.clone();
        let covered = touch && self.0.borrow().levels.host_floats_its_controls();
        let dismiss = design::icon_button(
            "older-host-dismiss",
            design::icon("x", ladder.icon),
            design::DISMISS,
            &ladder,
            theme,
            move |_, _, app| owner.close(&app.host()),
        );
        let line = div()
            .id("older-host")
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .when(covered, |line| line.pr(design::FLOATED_CONTROLS))
            .bg(theme.warning_soft)
            .text_color(theme.foreground)
            .text_size(design::text::SECONDARY)
            .role(Role::Status)
            .aria_live(crate::accesskit::Live::Polite)
            .aria_label(OLDER_HOST)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .py(design::space::SM)
                    .child(OLDER_HOST),
            )
            .child(dismiss);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(line)
            .child(div().flex_1().min_h_0().flex().flex_col().child(view))
            .into_any_element()
    }
}
