//! How compute reads on screen: on a desktop the providers beside the chosen one (its load, its
//! nodes split by run, its runs and an opened run beside them); on a phone the same parts one page
//! at a time.
use view::design::{Ladder, Nav};
use view::prelude::*;
use view::{Div, Stateful};

mod charts;
mod detail;
mod nodes;
mod parts;
mod runs;

use crate::{Board, Compute, Filter, Offer, Run, running};
use parts::{level, measures, percent, provider_row, share, use_of};

fn offers(board: &Board) -> impl Iterator<Item = &Offer> {
    board.kinds.iter().flat_map(|kind| &kind.offers)
}

fn running_count(board: &Board) -> u64 {
    offers(board).map(|offer| offer.running).sum()
}

fn figures(offer: &Offer, ladder: &Ladder, theme: &Theme) -> Div {
    let used = use_of(&offer.nodes);
    let mut row = div()
        .flex()
        .flex_wrap()
        .gap(design::space::XL)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border);
    for (id, label, part, whole, value, of) in measures(&used) {
        let fraction = share(part, whole);
        let note = match level(fraction) {
            Some(word) => format!("{} in use · {word}", percent(part, whole)),
            None => format!("{} in use", percent(part, whole)),
        };
        let figure = design::figure(
            format!("figure-{id}"),
            label,
            format!("{value} {of}"),
            ladder,
            theme,
        );
        let meter = design::meter(
            format!("figure-{id}-meter"),
            "",
            "",
            fraction,
            ladder,
            theme,
        )
        .note(note);
        row = row.child(
            div()
                .flex_1()
                .min_w(design::rem(140.))
                .child(figure)
                .child(meter),
        );
    }
    let runs = design::figure(
        "figure-runs",
        "Runs",
        format!("{} running", design::grouped(offer.running)),
        ladder,
        theme,
    )
    .note(format!(
        "{} placed · {} lost, declined or missed",
        design::grouped(offer.assigned),
        design::grouped(offer.unrun)
    ));
    row.child(div().flex_1().min_w(design::rem(140.)).child(runs))
}

fn offer_head(offer: &Offer, height: u64, ladder: &Ladder, theme: &Theme) -> Div {
    let names: Vec<&str> = offer.nodes.iter().map(|node| node.name.as_str()).collect();
    let beat = offer.beat.map_or("never beat".to_owned(), |beat| {
        format!("beat {} ago", parts::blocks(height.saturating_sub(beat)))
    });
    let mut caption = vec![offer.reach.clone()];
    if !names.is_empty() {
        caption.push(names.join(", "));
    }
    caption.push(beat);
    div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(design::row_title(offer.name.clone(), ladder, theme))
        .child(design::status(
            "offer-state",
            parts::said(&offer.state),
            parts::offer_tone(&offer.state),
            theme,
        ))
        .child(design::row_caption(caption.join(" · "), ladder, theme))
}

fn node_section(
    view: &mut Compute,
    offer: &Offer,
    height: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let mut shown = div()
        .flex()
        .flex_col()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border);
    let asked: Vec<((u64, u32), nodes::Asked)> = offer
        .held
        .iter()
        .map(|run| {
            let key = (run.request, run.attempt);
            let carded = view.card(key, cx);
            let from = runs::asked_from(carded.as_ref());
            (
                key,
                (from, view.who(crate::asker(run, carded.as_ref()), cx)),
            )
        })
        .collect();
    let asked_of = |run: &Run| {
        asked
            .iter()
            .find(|(key, _)| *key == (run.request, run.attempt))
            .map_or((None, format!("account {}", run.by)), |(_, asked)| {
                asked.clone()
            })
    };
    let hint = match ladder.touch {
        true => "Tap a run in a bar to open it.",
        false => "Each run's share of the node. Hover a run to see it, click to open it.",
    };
    shown = shown.child(
        div()
            .flex()
            .justify_between()
            .gap(design::space::MD)
            .child(design::row_title("Nodes", ladder, theme).flex_none())
            .child(
                design::row_caption(hint, ladder, theme)
                    .min_w(px(0.))
                    .truncate(),
            ),
    );
    if offer.nodes.is_empty() {
        return shown.child(design::quiet(
            "No load readings: its beat sends none yet.",
            theme,
        ));
    }
    for node in &offer.nodes {
        shown = shown.child(nodes::node(
            offer, node, height, &asked_of, ladder, theme, cx,
        ));
    }
    shown.child(nodes::legend(ladder, theme))
}

fn listed<'a>(view: &Compute, offer: &'a Offer) -> Vec<&'a Run> {
    let mut runs: Vec<&Run> = match view.filter {
        Filter::Running => offer.held.iter().collect(),
        Filter::Ended => offer.runs.iter().filter(|run| !running(run)).collect(),
        Filter::All => offer.runs.iter().collect(),
    };
    runs.sort_by_key(|run| std::cmp::Reverse((run.since, run.request)));
    runs
}

fn runs_section(
    view: &mut Compute,
    offer: &Offer,
    narrow: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let listed = listed(view, offer);
    let mut head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(design::space::MD)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(
            div()
                .flex()
                .items_center()
                .gap(design::space::MD)
                .child(design::row_title("Runs", ladder, theme))
                .child(runs::filters(offer, view.filter, ladder, theme, cx)),
        );
    if view.filter != Filter::Running {
        let page = view.page(offer);
        head = head.child(runs::pager(offer, page, ladder, theme, cx));
    }
    let mut shown = div()
        .flex()
        .flex_col()
        .child(head)
        .child(runs::head(narrow, ladder, theme));
    if listed.is_empty() {
        return shown.child(
            div()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .child(design::quiet("No runs to show.", theme)),
        );
    }
    for run in listed {
        shown = shown.child(runs::row(view, run, narrow, ladder, theme, cx));
    }
    shown
}

fn picked_run<'a>(view: &Compute, offer: &'a Offer) -> Option<&'a Run> {
    let key = view.run?;
    offer
        .held
        .iter()
        .chain(&offer.runs)
        .find(|run| (run.request, run.attempt) == key)
}

fn providers(
    board: &Board,
    picked: Option<&Offer>,
    lead: Option<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let count = offers(board).count() as u64;
    let mut pane = div()
        .id("compute-providers")
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .children(lead)
        .child(
            div()
                .flex()
                .justify_between()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child("Providers")
                .child(design::grouped(count)),
        );
    for offer in offers(board) {
        let is_picked = picked
            .is_some_and(|picked| picked.provider == offer.provider && picked.name == offer.name);
        let chosen = (offer.provider, offer.name.clone());
        let pressed = cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| {
            view.select(chosen.clone(), cx)
        });
        pane = pane.child(
            design::pressed(provider_row(offer, is_picked, ladder, theme), ladder)
                .role(Role::Button)
                .aria_label(format!("Show {}", offer.name))
                .aria_toggled(if is_picked {
                    view::Toggled::True
                } else {
                    view::Toggled::False
                })
                .focusable()
                .on_click(pressed),
        );
    }
    if board.more {
        let more = cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.show_more(cx));
        pane = pane.child(
            div()
                .p(design::space::BLOCK)
                .child(design::button("more", "Show more", ladder, theme, more).small()),
        );
    }
    pane
}

fn picked<'a>(view: &Compute, board: &'a Board) -> Option<&'a Offer> {
    let chosen = view.selected.as_ref().and_then(|(provider, name)| {
        offers(board).find(|offer| offer.provider == *provider && &offer.name == name)
    });
    chosen.or_else(|| offers(board).next())
}

fn desktop(
    view: &mut Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let height = board.height;
    let chosen = picked(view, board).cloned();
    let left = providers(board, chosen.as_ref(), None, ladder, theme, cx)
        .w(design::rem(300.))
        .flex_none()
        .border_r_1()
        .border_color(theme.border);
    let Some(offer) = chosen else {
        return div().flex().flex_1().min_h(px(0.)).child(left);
    };
    let run = picked_run(view, &offer)
        .cloned()
        .map(|run| view.with_used(run, cx));
    let mut right = div()
        .id("compute-offer")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(offer_head(&offer, height, ladder, theme));
    right = match &run {
        None => right
            .child(figures(&offer, ladder, theme))
            .child(charts::section(view, &offer, ladder, theme, cx))
            .child(node_section(view, &offer, height, ladder, theme, cx))
            .child(runs_section(view, &offer, false, ladder, theme, cx)),
        Some(_) => right.child(runs_section(view, &offer, true, ladder, theme, cx)),
    };
    let mut body = div().flex().flex_1().min_h(px(0.)).child(left).child(right);
    if let Some(run) = run {
        let key = (run.request, run.attempt);
        let carded = view.card(key, cx);
        let who = view.who(crate::asker(&run, carded.as_ref()), cx);
        let close =
            cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.pick_run(None, cx));
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::MD)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::MD)
                    .child(design::row_title(
                        format!("Request {}", run.request),
                        ladder,
                        theme,
                    ))
                    .child(detail::header(&run, theme)),
            )
            .child(design::button("run-close", "Close", ladder, theme, close).small());
        body = body.child(
            div()
                .id("compute-run")
                .w(design::rem(460.))
                .flex_none()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .border_l_1()
                .border_color(theme.border)
                .child(head)
                .child(detail::panel(
                    &offer,
                    &run,
                    carded.as_ref(),
                    who,
                    height,
                    ladder,
                    theme,
                )),
        );
    }
    body
}

fn phone_home(
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let used = use_of(offers(board).flat_map(|offer| &offer.nodes));
    let mut load = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(design::row_caption("Load, all providers", ladder, theme));
    for (id, label, part, whole, value, of) in measures(&used) {
        let fraction = share(part, whole);
        let reading = match level(fraction) {
            Some(word) => format!("{value} {of} · {word}"),
            None => format!("{value} {of}"),
        };
        load = load.child(design::meter(
            format!("all-{id}"),
            label,
            reading,
            fraction,
            ladder,
            theme,
        ));
    }
    providers(board, None, Some(load), ladder, theme, cx)
}

fn phone_offer(
    view: &mut Compute,
    offer: &Offer,
    height: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let mut list = div()
        .id("compute-offer")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll();
    list = list.child(charts::section(view, offer, ladder, theme, cx));
    list = list.child(node_section(view, offer, height, ladder, theme, cx));
    list = list.child(
        div()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .child(runs::filters(offer, view.filter, ladder, theme, cx)),
    );
    for run in listed(view, offer) {
        let carded = view.card((run.request, run.attempt), cx);
        let asked = runs::asked_from(carded.as_ref());
        let age = parts::age(run, carded.as_ref());
        let who = view.who(crate::asker(run, carded.as_ref()), cx);
        let run = &view.with_used(run.clone(), cx);
        list = list.child(runs::phone_row(run, asked, who, age, ladder, theme, cx));
    }
    if view.filter != Filter::Running {
        let page = view.page(offer);
        list = list.child(
            div()
                .p(design::space::BLOCK)
                .child(runs::pager(offer, page, ladder, theme, cx)),
        );
    }
    list
}

fn back(
    cx: &mut Context<Compute>,
    close: fn(&mut Compute, &mut Context<Compute>),
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let entity = cx.entity().downgrade();
    move |_, _, cx| {
        let _ = entity.update(cx, close);
    }
}

impl Render for Compute {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        let board = match &*self.board {
            Loadable::Ready(board) | Loadable::Reloading(board, _) => Some(board.clone()),
            _ => None,
        };
        let page = match &board {
            Some(board) if touch => {
                let chosen = picked(self, board).cloned();
                match (chosen, self.opened) {
                    (Some(offer), true) => match picked_run(self, &offer)
                        .cloned()
                        .map(|run| self.with_used(run, cx))
                    {
                        Some(run) => {
                            let carded = self.card((run.request, run.attempt), cx);
                            let who = self.who(crate::asker(&run, carded.as_ref()), cx);
                            let on = run
                                .node
                                .as_ref()
                                .map_or(String::new(), |node| format!(" · {node}"));
                            design::page(
                                "compute-run-page",
                                format!("Request {}", run.request),
                                Nav::back(2, back(cx, |view, cx| view.pick_run(None, cx))),
                                ladder,
                                &theme,
                            )
                            .caption(format!(
                                "attempt {} · {}{on} · {}",
                                run.attempt,
                                offer.name,
                                parts::run_word(&run)
                            ))
                            .child(
                                div()
                                    .id("compute-run")
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .child(detail::panel(
                                        &offer,
                                        &run,
                                        carded.as_ref(),
                                        who,
                                        board.height,
                                        ladder,
                                        &theme,
                                    )),
                            )
                        }
                        None => design::page(
                            "compute-offer-page",
                            offer.name.clone(),
                            Nav::back(1, back(cx, Compute::close_offer)),
                            ladder,
                            &theme,
                        )
                        .caption(format!(
                            "{} · {} running",
                            parts::said(&offer.state),
                            design::grouped(offer.running)
                        ))
                        .child(phone_offer(
                            self,
                            &offer,
                            board.height,
                            ladder,
                            &theme,
                            cx,
                        )),
                    },
                    _ => design::page("compute-page", "Compute", Nav::Child, ladder, &theme)
                        .caption(format!(
                            "{} running · block {}",
                            design::grouped(running_count(board)),
                            design::grouped(board.height)
                        ))
                        .child(phone_home(board, ladder, &theme, cx)),
                }
            }
            Some(board) => design::page("compute-page", "Compute", Nav::Child, ladder, &theme)
                .caption(format!(
                    "{} running · block {}",
                    design::grouped(running_count(board)),
                    design::grouped(board.height)
                ))
                .child(match board.kinds.is_empty() {
                    true => design::empty_state(
                        "compute-empty",
                        "server",
                        "No compute offered",
                        "A provider shows here once it offers compute through resources.",
                        ladder,
                        &theme,
                    )
                    .into_any_element(),
                    false => desktop(self, board, ladder, &theme, cx).into_any_element(),
                }),
            None => {
                let page = design::page("compute-page", "Compute", Nav::Child, ladder, &theme);
                match &*self.board {
                    Loadable::Failed(refusal) => {
                        let retry = cx
                            .listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.reread(cx));
                        page.child(design::refused(
                            "compute",
                            design::sentence(refusal),
                            ladder,
                            &theme,
                            retry,
                        ))
                    }
                    _ => page.child(
                        div()
                            .p(design::space::BLOCK)
                            .child(design::quiet("Reading…", &theme)),
                    ),
                }
            }
        };
        let deeper = touch && board.is_some() && self.opened;
        div()
            .id("compute")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Compute, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
    }
}
