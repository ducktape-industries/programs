//! How many readable requests the notifications role holds for this reader. The line opens Now.
//! Desk keeps the line's place until the first count, and never moves under a hand.
use notifications_trait::ask::Asks;
use notifier_trait::PanelsFor;
use view::design::placeholder::{self, TITLE};
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::render::pressable;
use crate::{Sidebar, shape};

#[derive(Default)]
pub(crate) struct Waits {
    read: Reread<usize>,
    drawn: Option<usize>,
}

impl Waits {
    pub(crate) fn wait_to_move(&self) -> bool {
        self.read
            .ready()
            .is_some_and(|count| Some(*count) != self.drawn)
    }
}

impl Sidebar {
    pub(crate) fn follow_waits(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        let of = PanelsFor {
            account,
            rows: u8::MAX,
        };
        cx.stand(
            self,
            |view| &mut view.waits.read,
            Asks { of },
            |asks| asks.into_iter().filter_map(|(_, row)| row.read()).count(),
            |view, cx| {
                let read = &view.waits.read;
                if let Some(why) = read.failed().or(read.refused()) {
                    cx.log_refused("what waits on the reader", why);
                }
                cx.notify();
            },
        );
    }

    pub(crate) fn settle_waits(&mut self, cx: &mut Context<Self>) {
        let Some(&count) = self.waits.read.ready() else {
            return;
        };
        let held = self.waits.drawn.map_or(self.waited, |n| n > 0);
        let waits = count > 0;
        if held != waits && !self.is_left_alone() {
            return;
        }
        if self.waits.drawn != Some(count) {
            self.waits.drawn = Some(count);
            cx.notify();
        }
        if self.shape_is_read && self.waited != waits {
            self.waited = waits;
            shape::keep_waited(&cx.store(), waits);
            cx.notify();
        }
    }

    pub(crate) fn waits_line(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let line = self.shape_is_read.then(|| {
            let head = match self.waits.drawn {
                Some(0) => None,
                Some(n) => Some(self.waits_head(n, ladder, theme, cx)),
                None => (self.waited && self.waits.read.failed().is_none())
                    .then(|| line_to_come(ladder, theme)),
            };
            design::unfolded("waits-line", head)
        });
        div().id("waits").flex_none().children(line)
    }

    fn waits_head(
        &self,
        n: usize,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let said: SharedString = match n {
            1 => say!(n1_thing_waits_on_you).into(),
            many => say!(many_things_wait_on_you, many).into(),
        };
        let words = design::one_line(design::beside(div()), ladder)
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.warning)
            .child(said.clone());
        let link = self
            .now_screen()
            .and_then(|program| self.link(program, &subscriptions_contract::link::waits()));
        let Some(link) = link else {
            return design::sidebar_line("waits-head", ladder, theme).child(words);
        };
        let address = link.clone();
        let opens =
            cx.listener(move |view, _: &ClickEvent, _, cx| view.open(Some(link.clone()), cx));
        let head = design::sidebar_row("waits-head", false, ladder, theme)
            .resource(address)
            .on_click(opens)
            .child(words)
            .child(design::icon("chevron-right", ladder.icon_row).text_color(theme.sidebar_muted));
        design::pressed(pressable(head, said), ladder)
    }
}

fn line_to_come(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let words = placeholder::line(ladder.body, TITLE, theme.sidebar_raised);
    let line = design::sidebar_line("waits-to-come", ladder, theme).child(words);
    let said = say!(reading_what_waits_on_you);
    placeholder::region("waits-reading", said, div().child(line))
}
