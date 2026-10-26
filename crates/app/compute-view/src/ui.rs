//! How compute reads on screen: one column of offers, each with the runs it holds.
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Board, Compute, Offer, Run};

fn run_line(run: &Run, height: u64) -> String {
    let owner = run
        .by
        .map_or("owner unread".to_owned(), |by| format!("account {by}"));
    let age = format!("{} blocks", height.saturating_sub(run.since));
    format!(
        "request {} · {} · {owner} · attempt {} · {age}",
        run.request, run.state, run.attempt
    )
}

fn offer_line(offer: &Offer, height: u64) -> String {
    let busy = format!("{} of {} busy", offer.busy, offer.slots);
    let beat = offer.beat.map_or("never beat".to_owned(), |beat| {
        format!("beat {} blocks ago", height.saturating_sub(beat))
    });
    let admitted = if offer.admitted {
        ""
    } else {
        " · not admitted"
    };
    format!(
        "{} · {} · tag {} · account {} · {busy} · {} · {beat} · via {}{admitted}",
        offer.name, offer.kind, offer.tag, offer.provider, offer.state, offer.reach
    )
}

fn heading(text: String) -> Div {
    div()
        .pt(design::space::MD)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn runs(id: String, runs: &[Run], height: u64, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .pl(design::space::MD)
        .children(
            runs.iter()
                .map(|run| design::quiet(run_line(run, height), theme).into_any_element()),
        )
}

impl Compute {
    fn more(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let pressed = cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.show_more(cx));
        div()
            .id("more")
            .h(design::size::CONTROL)
            .flex()
            .items_center()
            .role(Role::Button)
            .focusable()
            .on_click(pressed)
            .child("More")
    }

    fn board(&self, board: &Board, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let height = board.height;
        let mut column = div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(design::quiet(format!("at block {height}"), theme))
            .child(heading(format!("Compute ({})", board.offers.len())));
        if board.offers.is_empty() {
            column = column.child(design::quiet("No compute is offered.", theme));
        }
        for offer in &board.offers {
            let key = format!("offer-{}-{}", offer.provider, offer.name);
            column = column
                .child(div().id(key.clone()).child(offer_line(offer, height)))
                .child(runs(format!("{key}-runs"), &offer.runs, height, theme));
        }
        let more = board.more || board.offers.iter().any(|offer| offer.more_runs);
        if more {
            column = column.child(self.more(cx));
        }
        column
    }
}

impl Render for Compute {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let shown = match &*self.board {
            Loadable::Idle | Loadable::Loading(_) => {
                design::quiet("Reading…", &theme).into_any_element()
            }
            Loadable::Failed(refusal) => {
                let retry =
                    cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused("compute", design::sentence(refusal), ladder, &theme, retry)
                    .into_any_element()
            }
            Loadable::Ready(board) | Loadable::Reloading(board, _) => {
                let board = board.clone();
                self.board(&board, &theme, cx).into_any_element()
            }
        };
        div()
            .id("compute")
            .size_full()
            .overflow_y_scroll()
            .p(design::space::LG)
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .child(shown)
    }
}
