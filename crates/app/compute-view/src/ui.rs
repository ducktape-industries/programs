//! How compute reads on screen: totals across offers, a row per offer with its slots, how busy it has
//! been and its counts, the selected offer's runs laid out on its slots, and every run, filtered.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Bounds, Div, FontWeight, Pixels, Point, Stateful, canvas};

use crate::{
    Board, Compute, Filter, Kind, Lane, Node, Offer, Run, Totals, failed, lanes, running, series,
    since, stretch, took, totals,
};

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

fn at(x: f32, y: f32) -> Point<Pixels> {
    Point { x: px(x), y: px(y) }
}

fn block(x: f32, y: f32, wide: f32, tall: f32) -> Bounds<Pixels> {
    Bounds::from_corners(at(x, y), at(x + wide, y + tall))
}

fn spark(offer: &Offer, from: u64, to: u64, theme: &Theme) -> impl IntoElement {
    let width = 120.;
    let tall = 24.;
    let points = series(&offer.runs, from, to);
    let slots = u128::from(offer.slots);
    let top = slots.max(points.iter().copied().max().unwrap_or(0)).max(1) as f32;
    let step = width / (points.len().max(2) - 1) as f32;
    let y = |busy: u128| tall - busy as f32 / top * tall;
    let mut drawn = canvas().w(px(width)).h(px(tall)).flex_none().line(
        at(0., y(slots)),
        at(width, y(slots)),
        px(1.),
        theme.danger_soft,
    );
    for (index, pair) in points.windows(2).enumerate() {
        let x = index as f32 * step;
        drawn = drawn.line(
            at(x, y(pair[0])),
            at(x + step, y(pair[1])),
            px(1.5),
            theme.accent,
        );
    }
    drawn
}

fn meter(busy: u64, slots: u64, theme: &Theme) -> impl IntoElement {
    let wide = 96.;
    let share = match slots {
        0 => 0.,
        slots => (busy.min(slots) as f32 / slots as f32).clamp(0., 1.),
    };
    let fill = match busy > slots {
        true => theme.danger,
        false => theme.accent,
    };
    canvas()
        .w(px(wide))
        .h(px(6.))
        .flex_none()
        .rect(block(0., 0., wide, 6.), theme.border)
        .rect(block(0., 0., wide * share, 6.), fill)
}

fn node_load(node: &Node, theme: &Theme) -> Div {
    let cores = |millis: u64| format!("{:.1}", millis as f64 / 1000.);
    let gib = |bytes: u64| format!("{:.1}", bytes as f64 / (1u64 << 30) as f64);
    let cpu = format!(
        "CPU {} of {} cores",
        cores(node.cpu_used_m),
        cores(node.cpu_m)
    );
    let memory = format!(
        "memory {} of {} GiB",
        gib(node.memory_used),
        gib(node.memory)
    );
    fn measure(said: String, meter: impl IntoElement) -> Div {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(design::mono(said))
            .child(meter)
    }
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .pt(design::space::XXS)
        .child(design::mono(node.name.clone()))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(design::space::LG)
                .gap_y(design::space::XXS)
                .child(measure(cpu, meter(node.cpu_used_m, node.cpu_m, theme)))
                .child(measure(memory, meter(node.memory_used, node.memory, theme))),
        )
}

fn stat(label: &str, value: String, note: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_w(px(140.))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .p(design::space::MD)
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(design::eyebrow(label.to_owned(), ladder, theme))
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(value),
        )
        .child(div().text_sm().text_color(theme.muted).child(note))
}

fn stats(board: &Board, totals: &Totals, ladder: &Ladder, theme: &Theme) -> Div {
    let window = blocks(board.height.saturating_sub(since(board)));
    let median = totals.median.map_or("no run has ended".to_owned(), blocks);
    div()
        .flex_none()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(stat(
            "BUSY NOW",
            format!("{} / {}", count(totals.busy), count(totals.slots)),
            format!("{} running", count(totals.running.into())),
            ladder,
            theme,
        ))
        .child(stat(
            "PEAK",
            format!("{} / {}", count(totals.peak), count(totals.slots)),
            format!("over the last {window}"),
            ladder,
            theme,
        ))
        .child(stat(
            "RUNS",
            count(totals.runs.into()),
            format!(
                "{} failed, over the last {window}",
                count(totals.failed.into())
            ),
            ladder,
            theme,
        ))
        .child(stat(
            "MEDIAN RUN",
            median,
            "from start to end".to_owned(),
            ladder,
            theme,
        ))
}

fn offer_row(
    offer: &Offer,
    board: &Board,
    picked: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let height = board.height;
    let key = format!("offer-{}-{}", offer.provider, offer.name);
    let beat = offer.beat.map_or("never beat".to_owned(), |beat| {
        format!("beat {} ago", blocks(height.saturating_sub(beat)))
    });
    let said_free = offer.free.map_or(String::new(), |free| {
        format!(" · says {} free", count(free.into()))
    });
    let reached = format!(
        "account {} · via {} · {beat}{said_free}",
        offer.provider, offer.reach
    );
    let counts = format!(
        "{} assigned · {} ended · {} declined, missed or lost",
        count(offer.assigned.into()),
        count(offer.ended.into()),
        count(offer.unrun.into())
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
    let row = design::row(key.clone(), ladder, theme).min_h(ladder.row_tall);
    let row = match picked {
        true => row.bg(theme.accent_soft),
        false => row,
    };
    let load = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::MD)
        .pt(design::space::XXS)
        .child(design::mono(busy(offer.busy.into(), offer.slots.into())))
        .child(meter(offer.busy, offer.slots, theme))
        .child(spark(offer, stretch(&offer.runs, height), height, theme));
    let nodes = offer.nodes.iter().map(|node| node_load(node, theme));
    row.flex_none()
        .items_start()
        .child(design::lead(
            design::icon("server", ladder.icon_row).text_color(theme.muted),
        ))
        .child(
            design::row_words(design::row_title(offer.name.clone(), ladder, theme))
                .min_w(px(0.))
                .child(design::row_caption(reached, ladder, theme))
                .child(design::row_caption(counts, ladder, theme))
                .child(load)
                .children(nodes),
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

fn run_tone_of(run: &Run, theme: &Theme) -> Hsla {
    match (running(run), failed(run)) {
        (true, _) => theme.accent,
        (false, true) => theme.danger,
        (false, false) => theme.success,
    }
}

fn grown(element: Div, weight: f32) -> Div {
    let mut element = element.min_w(px(0.)).h_full();
    element.style().flex_grow = Some(weight);
    element.style().flex_shrink = Some(1.);
    element.style().flex_basis = Some(px(0.).into());
    element
}

fn track(lane: &Lane, from: u64, height: u64, theme: &Theme) -> Div {
    let mut drawn = div()
        .flex_1()
        .min_w(px(0.))
        .h(px(14.))
        .flex()
        .rounded_sm()
        .bg(theme.surface_raised);
    let mut at = from;
    for run in &lane.runs {
        if run.ended.is_some_and(|ended| ended <= from) {
            continue;
        }
        let start = run.since.max(at);
        let end = run.ended.unwrap_or(height).max(start + 1);
        if start > at {
            drawn = drawn.child(grown(div(), (start - at) as f32));
        }
        drawn = drawn.child(grown(
            div().rounded_sm().bg(run_tone_of(run, theme)),
            (end - start) as f32,
        ));
        at = end;
    }
    if height > at {
        drawn = drawn.child(grown(div(), (height - at) as f32));
    }
    drawn
}

fn timeline(offer: &Offer, board: &Board, theme: &Theme) -> Div {
    let from = stretch(&offer.runs, board.height);
    let laid = lanes(&offer.runs, board.height);
    let mut lanes_shown = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .px(design::space::BLOCK)
        .py(design::space::SM);
    let mut first: u128 = 1;
    for lane in &laid {
        let last = first + u128::from(lane.slots) - 1;
        let over = last > u128::from(offer.slots);
        let named = match lane.slots {
            1 => format!("slot {first}"),
            _ => format!("slots {first}–{last}"),
        };
        let label = match over {
            true => format!("{named}, over"),
            false => named,
        };
        first = last + 1;
        lanes_shown = lanes_shown.child(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(
                    div()
                        .w(px(72.))
                        .flex_none()
                        .text_sm()
                        .text_color(match over {
                            true => theme.danger,
                            false => theme.muted,
                        })
                        .child(label),
                )
                .child(track(lane, from, board.height, theme)),
        );
    }
    if laid.is_empty() {
        lanes_shown = lanes_shown.child(design::quiet("No runs yet.", theme));
    }
    lanes_shown
}

fn run_row(offer: &Offer, run: &Run, height: u64, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let key = format!(
        "offer-{}-{}-run-{}-{}",
        offer.provider, offer.name, run.request, run.attempt
    );
    let lasted = match running(run) {
        true => format!("running for {}", blocks(took(run, height))),
        false => format!("took {}", blocks(took(run, height))),
    };
    let caption = format!(
        "account {} · {} · attempt {} · {lasted}",
        run.by, offer.name, run.attempt
    );
    let (fg, bg) = run_tone(&run.state, theme);
    design::row(key.clone(), ladder, theme)
        .flex_none()
        .min_h(ladder.row_tall)
        .child(design::lead(
            design::icon("play", ladder.icon_row).text_color(theme.faint),
        ))
        .child(
            design::row_words(design::row_title(
                format!("Request {}", run.request),
                ladder,
                theme,
            ))
            .min_w(px(0.))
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

fn shown(run: &Run, filter: Filter) -> bool {
    match filter {
        Filter::Running => running(run),
        Filter::Failed => failed(run),
        Filter::All => true,
    }
}

impl Compute {
    fn picked<'a>(&self, board: &'a Board) -> Option<&'a Offer> {
        let offers = || board.kinds.iter().flat_map(|kind| &kind.offers);
        let chosen = self.selected.as_ref().and_then(|(provider, name)| {
            offers().find(|offer| offer.provider == *provider && offer.name == *name)
        });
        chosen.or_else(|| offers().next())
    }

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
            return list.child(design::empty_state(
                "compute-empty",
                "server",
                "No compute offered",
                "A provider shows here once it offers compute through resources.",
                ladder,
                theme,
            ));
        }
        list = list.child(stats(board, &totals(board), ladder, theme));
        let picked = self.picked(board);
        for kind in &board.kinds {
            let (taken, slots) = load(kind);
            list = list.child(
                design::section_head(
                    format!("kind-{}", kind.name),
                    kind.name.clone(),
                    ladder,
                    theme,
                )
                .flex_none()
                .child(busy(taken, slots)),
            );
            for offer in &kind.offers {
                let is_picked = picked.is_some_and(|picked| std::ptr::eq(picked, offer));
                let chosen = (offer.provider, offer.name.clone());
                let pressed = cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| {
                    view.select(chosen.clone(), cx)
                });
                let label = format!("Show {}'s runs on its slots", offer.name);
                list = list.child(
                    design::pressed(offer_row(offer, board, is_picked, ladder, theme), ladder)
                        .role(Role::Button)
                        .aria_label(label)
                        .aria_toggled(if is_picked {
                            view::Toggled::True
                        } else {
                            view::Toggled::False
                        })
                        .focusable()
                        .on_click(pressed),
                );
            }
        }
        if let Some(offer) = picked {
            list = list
                .child(
                    design::section_head(
                        "slots",
                        format!("{} · runs on its slots", offer.name),
                        ladder,
                        theme,
                    )
                    .flex_none(),
                )
                .child(timeline(offer, board, theme));
        }
        let choices = [
            (
                ElementId::from("runs-running"),
                SharedString::from("Running"),
            ),
            (ElementId::from("runs-failed"), SharedString::from("Failed")),
            (ElementId::from("runs-all"), SharedString::from("All")),
        ];
        let picked_filter = match self.filter {
            Filter::Running => 0,
            Filter::Failed => 1,
            Filter::All => 2,
        };
        let entity = cx.entity().downgrade();
        let filters = design::segmented(
            "runs-filter",
            "Runs shown",
            ladder,
            theme,
            Some(picked_filter),
            choices,
            move |index, _, cx| {
                let filter = match index {
                    0 => Filter::Running,
                    1 => Filter::Failed,
                    _ => Filter::All,
                };
                let _ = entity.update(cx, |view, cx| view.filter(filter, cx));
            },
        );
        list = list.child(
            design::section_head("runs", "Runs", ladder, theme)
                .flex_none()
                .child(filters),
        );
        let mut runs: Vec<(&Offer, &Run)> = board
            .kinds
            .iter()
            .flat_map(|kind| &kind.offers)
            .flat_map(|offer| offer.runs.iter().map(move |run| (offer, run)))
            .filter(|(_, run)| shown(run, self.filter))
            .collect();
        runs.sort_by_key(|(_, run)| std::cmp::Reverse((run.since, run.request)));
        if runs.is_empty() {
            list = list.child(
                div()
                    .flex_none()
                    .px(design::space::BLOCK)
                    .py(design::space::SM)
                    .child(design::quiet("No runs to show.", theme)),
            );
        }
        for (offer, run) in runs {
            list = list.child(run_row(offer, run, height, ladder, theme));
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
