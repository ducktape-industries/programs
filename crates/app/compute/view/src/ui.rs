//! How compute reads on screen: the computers beside the chosen one (what the network uses of it, the runs
//! there and what it offers) and an opened run beside them; on a phone, and where they do not fit, one page
//! at a time.
use view::design::{Ladder, Nav, Page, Tone, WidthClass};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Board, Compute, Offer, Placed, Run};

mod in_use;
mod run;
mod runs;

use runs::Runs;

fn add_computer(view: &Compute, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let publisher = view.published.publisher()?;
    Some(design::link(
        "add-computer",
        say!(how_to_add_computer),
        publisher.compute_guide(),
        ladder,
        theme,
    ))
}

fn counted(held: usize, more: bool) -> String {
    let held = design::grouped(held as u64);
    match more {
        true => format!("{held}+"),
        false => held,
    }
}

fn running_count(board: &Board) -> String {
    let held = board.offers.iter().map(|offer| offer.running.len()).sum();
    let more = board.offers.iter().any(|offer| offer.running_more);
    counted(held, more | board.more)
}

fn caption(board: &Board) -> String {
    say!(
        board_running_queued_more_queued,
        board = running_count(board),
        queued_more = counted(board.queued.len(), board.queued_more)
    )
}

fn what_runs(run: &Run) -> String {
    let what = &run.what;
    what.label
        .clone()
        .or_else(|| what.kept.clone())
        .or_else(|| what.unread.as_ref().map(|why| say!(unread_why, why)))
        .unwrap_or_else(|| say!(no_label).to_owned())
}

fn since(run: &Run) -> String {
    match run.placed {
        Placed::Running => say!(claimed_at_since, since = run.since),
        Placed::Queued => say!(asked_at_since, since = run.since),
        Placed::Ended if run.since.is_empty() => say!(ended_in_text).to_owned(),
        Placed::Ended => say!(ended_at_since, since = run.since),
    }
}

fn run_key(id: u64) -> String {
    format!("run-{id}")
}

fn heading(id: &'static str, title: &'static str, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(title)
}

/// How many runs a computer has, and how many CPUs all of the network keeps at work there.
fn busy(offer: &Offer) -> String {
    let running = counted(offer.running.len(), offer.running_more);
    let cpus = offer.uses.as_ref().and_then(|uses| uses.cpus);
    match (offer.running.is_empty(), cpus, offer.limits.cpus) {
        (true, ..) => say!(nothing_running).to_owned(),
        (false, None, _) => say!(running_more_running, running_more = running),
        (false, Some(cpus), Some(most)) => say!(
            running_on_cpus_of_most,
            running,
            cpus = design::measured(cpus),
            most = design::chosen(most)
        ),
        (false, Some(cpus), None) => {
            say!(running_on_cpus, running, cpus = design::measured(cpus))
        }
    }
}

fn reach(offer: &Offer) -> (&'static str, Tone) {
    match offer.reserved {
        true => (say!(reserved), Tone::Warning),
        false => (say!(open), Tone::Good),
    }
}

fn offer_key(offer: &Offer) -> String {
    format!("offer-{}", offer.short())
}

fn one_page(view: &Compute, cx: &App) -> bool {
    if view.run.ready().is_none() {
        return design::one_page(design::widths::SIDE, cx);
    }
    let rem = cx.rem_size();
    let holds_the_run =
        cx.measure(move |size| design::width_class(size.width, rem) == WidthClass::Wide);
    cx.touch() | !holds_the_run
}

fn offer_row(
    view: &Compute,
    offer: &Offer,
    picked: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let key = offer_key(offer);
    let row = design::row(key.clone(), ladder, theme)
        .flex_none()
        .items_start()
        .min_h(ladder.row_tall);
    let row = match picked {
        true => row.bg(theme.accent_soft),
        false => row,
    };
    let (word, tone) = reach(offer);
    let name = view.called(&offer.node);
    let title = design::row_title(name.clone(), ladder, theme);
    let head = design::wraps(div(), ladder)
        .flex()
        .items_center()
        .justify_between()
        .gap_x(design::space::SM)
        .child(view.accounts.once_named(title, [&*name]))
        .child(design::status(format!("{key}-reach"), word, tone, theme));
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(design::row_caption(busy(offer), ladder, theme));
    row.aria_description(format!("{word}, {}", busy(offer)))
        .child(design::lead(
            design::icon("server", ladder.icon_row).text_color(theme.muted),
        ))
        .child(words)
}

fn offers_pane(
    view: &Compute,
    board: &Board,
    picked: Option<&Offer>,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let mut pane = div()
        .id("compute-offers")
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(
            design::section_head("compute-offers", say!(computers), ladder, theme)
                .child(design::grouped(board.offers.len() as u64)),
        );
    for offer in &board.offers {
        let is_picked = picked.is_some_and(|picked| picked.node == offer.node);
        let chosen = offer.node.clone();
        let pressed = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
            view.open_node(chosen.clone(), cx);
            if one_page & !window.touch() {
                window.focus("compute-offer-page-back");
            }
        });
        pane = pane.child(
            design::pressed(offer_row(view, offer, is_picked, ladder, theme), ladder)
                .role(Role::Button)
                .aria_label(say!(
                    show_computer,
                    computer = view.called_aloud(&offer.node)
                ))
                .when(!one_page, |row| row.aria_toggled(is_picked.into()))
                .focusable()
                .on_click(pressed),
        );
    }
    let further = design::Further::of(board.more, view.reads_more(), view.board.refused());
    let more = cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.show_more(cx));
    let more = design::show_more(
        further,
        ("more", say!(computers_in_text)),
        ladder,
        theme,
        more,
    );
    pane = pane.children(more);
    pane.child(
        div()
            .flex()
            .flex_col()
            .items_start()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .child(design::quiet(say!(builds_and_checks_run_on), theme))
            .children(add_computer(view, ladder, theme)),
    )
}

fn fact(label: &str, value: impl IntoElement, ladder: &Ladder, theme: &Theme) -> Div {
    design::fact(label.to_owned(), value, ladder, theme)
}

fn copied(
    (id, what, value): (&'static str, &'static str, &str),
    view: &Compute,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    design::value_to_copy(id, what, value, ladder, theme)
        .mono()
        .copies(&view.answers, |view: &mut Compute| &mut view.answers, cx)
}

fn listed(words: &[String], none: &str) -> String {
    match words.is_empty() {
        true => none.to_owned(),
        false => words.join(", "),
    }
}

fn computer_head(view: &Compute, offer: &Offer, ladder: &Ladder, theme: &Theme) -> Div {
    let (word, tone) = reach(offer);
    let state = design::status("offer-reach", word, tone, theme);
    let name = view.called(&offer.node);
    let title = design::row_title(name.clone(), ladder, theme);
    design::section(theme).child(design::status_line(
        view.accounts.once_named(title, [&*name]),
        Some(state.into_any_element()),
        Some(busy(offer).into()),
        None,
        ladder,
        theme,
    ))
}

/// What a computer takes and lets a run have.
fn offered(
    view: &Compute,
    offer: &Offer,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let ports = offer.connect.iter().flatten().map(u16::to_string);
    let connect = listed(&ports.collect::<Vec<_>>(), say!(its_node_only));
    let key = copied(
        ("offer-key", say!(node_key_in_text), &offer.node),
        view,
        cx,
        ladder,
        theme,
    );
    let read = listed(&offer.read, say!(nothing_outside_its_run));
    let labels = listed(&offer.labels, say!(none));
    let toolchains = listed(&offer.toolchains, say!(none));
    design::section(theme)
        .gap(design::space::XXS)
        .child(fact(say!(node_key), key, ladder, theme))
        .child(fact(say!(labels), labels, ladder, theme))
        .child(fact(say!(toolchains), toolchains, ladder, theme))
        .child(fact(say!(reads), read, ladder, theme))
        .child(fact(say!(connects_to), connect, ladder, theme))
}

/// A computer: what is in use of it, the runs there, those that `wait` for any one, and what it offers.
fn computer(
    view: &Compute,
    offer: &Offer,
    wait: Option<Runs>,
    narrow: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Vec<Div> {
    let mut parts = vec![in_use::section(view, offer, ladder, theme, cx)];
    let lists = [Some(runs::running(offer)), wait, runs::ended(offer)];
    for runs in lists.into_iter().flatten() {
        parts.push(runs::section(view, runs, narrow, ladder, theme, cx));
    }
    parts.push(offered(view, offer, cx, ladder, theme));
    parts
}

fn desktop(
    view: &Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let chosen = (view.node.as_ref()).and_then(|node| board.offer(node));
    let chosen = chosen.or_else(|| board.offers.first());
    let narrow = view.run.ready().is_some();
    let left = offers_pane(view, board, chosen, false, ladder, theme, cx)
        .w(design::widths::SIDE)
        .flex_none()
        .border_r_1()
        .border_color(theme.border);
    let mut right = div()
        .id("compute-offer")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll();
    let wait = runs::queued(board);
    right = match chosen {
        Some(offer) => right
            .child(computer_head(view, offer, ladder, theme))
            .children(computer(view, offer, wait, narrow, ladder, theme, cx)),
        None => {
            right.children(wait.map(|wait| runs::section(view, wait, narrow, ladder, theme, cx)))
        }
    };
    let mut body = div().flex().flex_1().min_h(px(0.)).child(left).child(right);
    if let Some(run) = view.run.ready() {
        let its_row = board.run(run.id).map(|run| run_key(run.id));
        let opener = its_row.or_else(|| chosen.map(offer_key));
        let close = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
            view.back(cx);
            if let Some(opener) = opener.clone() {
                window.focus(opener);
            }
        });
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::MD)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(run::title(run, ladder, theme))
            .child(
                design::button("run-close", say!(close), ladder, theme, close)
                    .named(say!(close_run_id, id = run.id))
                    .small(),
            );
        body = body.child(
            div()
                .id("compute-run")
                .w(design::widths::DETAIL)
                .flex_none()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .border_l_1()
                .border_color(theme.border)
                .child(head)
                .child(run::panel(view, board, run, cx, ladder, theme)),
        );
    }
    body
}

fn paged_home(
    view: &Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let wait = runs::queued(board);
    let wait = wait.map(|wait| runs::section(view, wait, true, ladder, theme, cx));
    offers_pane(view, board, None, true, ladder, theme, cx).children(wait)
}

fn paged_offer(
    view: &Compute,
    offer: &Offer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    div()
        .id("compute-offer")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .children(computer(view, offer, None, true, ladder, theme, cx))
}

fn paged(
    view: &Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Page {
    let offer = (view.node.as_ref()).and_then(|node| board.offer(node));
    let run = view.run.ready();
    let is_listed = |run: &Run| match offer {
        Some(offer) => offer.runs().any(|listed| listed.id == run.id),
        None => board.queued.iter().any(|listed| listed.id == run.id),
    };
    let opened_by = match (run, offer) {
        (Some(run), _) if is_listed(run) => Some(run_key(run.id)),
        (Some(_), Some(_)) => Some("compute-offer-page-back".to_owned()),
        (Some(_), None) => board.offers.first().map(offer_key),
        (None, offer) => offer.map(offer_key),
    };
    let back = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
        view.back(cx);
        let row = opened_by.clone().filter(|_| !window.touch());
        if let Some(row) = row {
            window.focus(row);
        }
    });
    if let Some(run) = run {
        return design::page(
            "compute-run-page",
            what_runs(run),
            Nav::back(2, back),
            ladder,
            theme,
        )
        .caption(say!(run_id, id = run.id))
        .child(
            div()
                .id("compute-run")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(run::panel(view, board, run, cx, ladder, theme)),
        );
    }
    match offer {
        Some(offer) => design::page(
            "compute-offer-page",
            view.called(&offer.node),
            Nav::back(1, back),
            ladder,
            theme,
        )
        .caption(format!("{} · {}", reach(offer).0, busy(offer)))
        .child(paged_offer(view, offer, ladder, theme, cx)),
        None => design::page("compute-page", say!(compute), Nav::Child, ladder, theme)
            .caption(caption(board))
            .child(paged_home(view, board, ladder, theme, cx)),
    }
}

impl Render for Compute {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let one_page = one_page(self, cx);
        let ladder = &window.ladder();
        let board = self.board.ready();
        let is_empty =
            board.is_some_and(|board| board.offers.is_empty() && board.queued.is_empty());
        let page = match board {
            Some(board) if is_empty & self.run.ready().is_none() => {
                design::page("compute-page", say!(compute), Nav::Child, ladder, &theme)
                    .caption(caption(board))
                    .child(
                        div()
                            .id("compute-empty-page")
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .child(
                                design::empty_state(
                                    "compute-empty",
                                    "server",
                                    say!(no_compute_offered),
                                    say!(builds_and_checks_run_on_linux),
                                    ladder,
                                    &theme,
                                )
                                .flex_none()
                                .children(add_computer(self, ladder, &theme)),
                            ),
                    )
            }
            Some(board) if one_page => paged(self, board, ladder, &theme, cx),
            Some(board) => design::page("compute-page", say!(compute), Nav::Child, ladder, &theme)
                .caption(caption(board))
                .child(desktop(self, board, ladder, &theme, cx)),
            None => {
                let page = design::page("compute-page", say!(compute), Nav::Child, ladder, &theme);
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
                    _ => page.caption("").child(
                        design::coming("compute-reading", say!(reading), ladder, &theme)
                            .rows(design::Lead::Icon, design::placeholder::PAGE)
                            .build(),
                    ),
                }
            }
        };
        let ended = self.ended();
        let ended = ended.map(|id| design::Said::polite(say!(run_id_ended, id)));
        let told = self.told.tells("compute-ended", ended, cx);
        let is_away = board.is_some() & (self.node.is_some() | self.run.ready().is_some());
        let deeper = one_page & is_away;
        div()
            .id("compute")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Compute, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
            .child(told)
    }
}
