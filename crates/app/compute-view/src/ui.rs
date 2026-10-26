//! How compute reads on screen: a page with a section per kind, each offer a row with its state,
//! slots busy and beat, and under it a row for each run it holds.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Board, Compute, Kind, Offer, Run};

fn said(state: &str) -> String {
    let mut letters = state.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn offer_tone(state: &str, theme: &Theme) -> (Hsla, Hsla) {
    match state {
        "ready" => (theme.success, theme.success_soft),
        "missed" | "lapsed" => (theme.warning, theme.warning_soft),
        _ => (theme.muted, theme.surface),
    }
}

fn run_tone(state: &str, theme: &Theme) -> (Hsla, Hsla) {
    match state {
        "claimed" | "passed" => (theme.success, theme.success_soft),
        "stopping" => (theme.warning, theme.warning_soft),
        "failed" | "errored" | "declined" | "missed" | "lost" => (theme.danger, theme.danger_soft),
        _ => (theme.muted, theme.surface),
    }
}

fn count(number: u128) -> String {
    match u64::try_from(number) {
        Ok(number) => design::grouped(number),
        Err(_) => number.to_string(),
    }
}

fn busy(busy: u128, slots: u128) -> String {
    format!("{} of {} busy", count(busy), count(slots))
}

fn blocks(count: u64) -> String {
    design::plural(count, "block", "blocks")
}

fn load(kind: &Kind) -> (u128, u128) {
    kind.offers.iter().fold((0, 0), |(busy, slots), offer| {
        (
            busy + u128::from(offer.busy),
            slots + u128::from(offer.slots),
        )
    })
}

fn offer_row(offer: &Offer, height: u64, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let key = format!("offer-{}-{}", offer.provider, offer.name);
    let beat = offer.beat.map_or("never beat".to_owned(), |beat| {
        format!("beat {} ago", blocks(height.saturating_sub(beat)))
    });
    let load = format!("{} · {beat}", busy(offer.busy.into(), offer.slots.into()));
    let reached = format!(
        "account {} · tag {} · via {}",
        offer.provider, offer.tag, offer.reach
    );
    let (fg, bg) = offer_tone(&offer.state, theme);
    let admitted = (!offer.admitted).then(|| {
        design::badge(
            format!("{key}-admitted"),
            "Not admitted",
            ladder,
            theme.warning,
            theme.warning_soft,
        )
    });
    design::row(key.clone(), ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(
            design::icon("server", ladder.icon_row).text_color(theme.muted),
        ))
        .child(
            design::row_words(design::row_title(offer.name.clone(), ladder, theme))
                .child(design::row_caption(load, ladder, theme))
                .child(design::row_caption(reached, ladder, theme)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(design::space::XS)
                .children(admitted)
                .child(design::badge(
                    format!("{key}-state"),
                    said(&offer.state),
                    ladder,
                    fg,
                    bg,
                )),
        )
}

fn run_row(offer: &Offer, run: &Run, height: u64, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let key = format!(
        "offer-{}-{}-run-{}-{}",
        offer.provider, offer.name, run.request, run.attempt
    );
    let owner = run
        .by
        .map_or("owner unread".to_owned(), |by| format!("account {by}"));
    let caption = format!(
        "{owner} · attempt {} · {}",
        run.attempt,
        blocks(height.saturating_sub(run.since))
    );
    let (fg, bg) = run_tone(&run.state, theme);
    design::row(key.clone(), ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(div()))
        .child(design::lead(
            design::icon("corner-down-right", ladder.icon_row).text_color(theme.faint),
        ))
        .child(
            design::row_words(design::row_title(
                format!("Request {}", run.request),
                ladder,
                theme,
            ))
            .child(design::row_caption(caption, ladder, theme)),
        )
        .child(design::badge(
            format!("{key}-state"),
            said(&run.state),
            ladder,
            fg,
            bg,
        ))
}

impl Compute {
    fn list(
        &self,
        board: &Board,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let height = board.height;
        let mut list = div()
            .id("compute-list")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .flex()
            .flex_col();
        if board.kinds.is_empty() {
            list = list.child(design::empty_state(
                "compute-empty",
                "server",
                "No compute offered",
                "A provider shows here once it offers compute through resources.",
                ladder,
                theme,
            ));
        }
        for kind in &board.kinds {
            let (taken, slots) = load(kind);
            list = list.child(
                design::section_head(
                    format!("kind-{}", kind.name),
                    kind.name.clone(),
                    ladder,
                    theme,
                )
                .child(busy(taken, slots)),
            );
            for offer in &kind.offers {
                list = list.child(offer_row(offer, height, ladder, theme));
                for run in &offer.runs {
                    list = list.child(run_row(offer, run, height, ladder, theme));
                }
            }
        }
        let more = board.more
            || board
                .kinds
                .iter()
                .flat_map(|kind| &kind.offers)
                .any(|offer| offer.more_runs);
        if more {
            let pressed =
                cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.show_more(cx));
            list = list.child(
                div()
                    .p(design::space::BLOCK)
                    .child(design::button("more", "Show more", ladder, theme, pressed).small()),
            );
        }
        list
    }
}

impl Render for Compute {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let page = design::page("compute-page", "Compute", Nav::Child, ladder, &theme);
        let page = match &*self.board {
            Loadable::Idle | Loadable::Loading(_) => page.child(
                div()
                    .p(design::space::BLOCK)
                    .child(design::quiet("Reading…", &theme)),
            ),
            Loadable::Failed(refusal) => {
                let retry =
                    cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.reread(cx));
                page.child(design::refused(
                    "compute",
                    design::sentence(refusal),
                    ladder,
                    &theme,
                    retry,
                ))
            }
            Loadable::Ready(board) | Loadable::Reloading(board, _) => {
                let board = board.clone();
                let (taken, slots) = board
                    .kinds
                    .iter()
                    .map(load)
                    .fold((0, 0), |(busy, all), (taken, slots)| {
                        (busy + taken, all + slots)
                    });
                page.caption(format!(
                    "{} · block {}",
                    busy(taken, slots),
                    design::grouped(board.height)
                ))
                .child(self.list(&board, ladder, &theme, cx))
            }
        };
        div()
            .id("compute")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(page)
    }
}
