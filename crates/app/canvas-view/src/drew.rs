//! What an agent drew on the canvas since it was opened here: the last of it is said in the bar
//! until somebody shuts it, and one press there takes it back.
use canvas_contract::{Contract, Edit, Op, PROGRAM, ask};
use view::accesskit::Live;
use view::accounts::Accounts;
use view::methods::Submit;

use super::*;

#[derive(Default)]
pub struct Drew {
    accounts: Accounts,
    newest: Option<Edit>,
    /// The newest there was when the canvas was opened, or when what is said was shut last; none until
    /// that is read.
    seen: Option<u64>,
    refused: Option<String>,
    taking: Option<Task<()>>,
    reading: Option<Task<()>>,
}

impl Drew {
    pub fn follow(cx: &mut Context<Canvas>) -> Drew {
        Drew {
            accounts: Accounts::follow(cx, |view: &mut Canvas| &mut view.drew.accounts),
            ..Drew::default()
        }
    }

    pub fn accounts(&self) -> &Accounts {
        &self.accounts
    }

    /// The edit that is said.
    fn told(&self) -> Option<&Edit> {
        let is_new = |edit: &&Edit| self.seen.is_some_and(|seen| edit.edit > seen);
        let newest = self.newest.as_ref().filter(is_new);
        newest.filter(|edit| edit.taken_back.is_none())
    }

    fn reads(&mut self, newest: Option<Edit>) {
        let number = newest.as_ref().map_or(0, |edit| edit.edit);
        self.seen.get_or_insert(number);
        if self.newest.as_ref().map(|edit| edit.edit) != Some(number) {
            self.refused = None;
            self.taking = None;
        }
        self.newest = newest;
    }
}

impl Canvas {
    /// Follows what is drawn on the canvas that is opened.
    pub fn follows_what_is_drawn(&mut self, cx: &mut Context<Self>) {
        let canvas = self.path.clone();
        self.drew.newest = None;
        self.drew.seen = None;
        self.drew.taking = None;
        self.drew.refused = None;
        self.drew.reading = Some(cx.keep(
            move |_: &mut Canvas, reading| {
                let page = PageRequest::first(1);
                let canvas = canvas.clone();
                reading.host().query(ask::Edits { canvas, page })
            },
            |view: &mut Canvas, edits, cx| match edits {
                Ok(edits) => {
                    view.drew.reads(edits.items.into_iter().next());
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("what is drawn on the canvas", &refusal),
            },
        ));
    }

    fn takes_back(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.drew.told().map(|edit| edit.edit) else {
            return;
        };
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<Contract>>(Op::TakeBack { edit }).await;
            host.ended(PROGRAM, answer).await
        };
        self.drew.taking = Some(cx.hear(sent, move |view: &mut Canvas, ended, cx| {
            if view.drew.newest.as_ref().map(|draw| draw.edit) != Some(edit) {
                return;
            }
            view.drew.taking = None;
            view.drew.refused = design::ended(&ended);
            cx.notify();
        }));
        cx.notify();
    }

    pub fn caption(
        &self,
        name: String,
        ladder: &design::Ladder,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, Option<Stateful<Div>>) {
        let theme = *cx.global::<Theme>();
        let caption = |id: &'static str, words: Div| {
            div()
                .id(id)
                .min_w_0()
                .max_h(ladder.control)
                .overflow_y_scroll()
                .child(words)
        };
        let called = design::one_line(design::quiet(name, &theme), ladder);
        let Some(edit) = self.drew.told() else {
            return (caption("canvas/name", called), None);
        };
        let Some(name) = self.drew.accounts.names().called_or_number(edit.by) else {
            return (caption("canvas/name", called), None);
        };
        let id = match self.drew.refused {
            Some(_) => "canvas/refusal",
            None => "canvas/change",
        };
        let said = match (&self.drew.refused, &edit.said) {
            (Some(refused), _) => refused.clone(),
            (None, Some(what)) => say!(someone_drew_what, name, what),
            (None, None) => say!(someone_drew_here, name),
        };
        let undo = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.takes_back(cx));
        let undo = design::button("canvas/take-back", say!(undo), ladder, &theme, undo);
        let shut = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.drew.seen = view.drew.newest.as_ref().map(|edit| edit.edit);
            cx.notify();
        });
        let glyph = design::icon("x", ladder.icon);
        let shut = design::icon_button("canvas/shut", glyph, say!(close), ladder, &theme, shut);
        let take = div()
            .id("canvas/drew")
            .role(Role::Status)
            .aria_live(Live::Polite)
            .aria_label(said.clone())
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::XS)
            .child(undo.enabled(self.drew.taking.is_none()))
            .child(shut);
        let said = design::quiet(said, &theme).whitespace_normal();
        (caption(id, said), Some(take))
    }
}
