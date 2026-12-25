//! How compute reads on screen: the offers beside the chosen one (what it offers, the runs its node
//! runs, the runs queued) and an opened run beside them; on a phone, and where they do not fit, one
//! page at a time.
use view::design::{Column, Ladder, Nav, Page, Tone, WidthClass};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Board, Compute, Offer, Place, Placed, Run};

const NUMBER: Column = Column::Fixed(design::widths::NUMBER);
const STATE: Column = Column::Fixed(design::widths::LABEL);
const WHO: Column = Column::Share(1.3);
const WHAT: Column = Column::Share(2.);
const SINCE: Column = Column::Share(0.8);

const GUIDE: &str = "https://ducktape.industries/start.html#compute";
const RUNS_ON: &str = "Builds and checks run on a Linux computer or a Mac.";

fn add_computer(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::link(
        "add-computer",
        "How to add a computer",
        GUIDE,
        ladder,
        theme,
    )
}

fn queued_runs(board: &Board) -> Runs<'_> {
    let count = design::grouped(board.queued.len() as u64);
    Runs {
        title: "Queued",
        count: match board.queued_more {
            true => format!("the oldest {count}"),
            false => count,
        },
        empty: "No run waits for a node.",
        listed: &board.queued,
    }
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

struct Runs<'a> {
    title: &'static str,
    count: String,
    empty: &'static str,
    listed: &'a [Run],
}

fn running_runs(offer: &Offer) -> Runs<'_> {
    Runs {
        title: "Running",
        count: counted(offer.running.len(), offer.running_more),
        empty: "This node runs nothing now.",
        listed: &offer.running,
    }
}

fn caption(board: &Board) -> String {
    format!(
        "{} running · {} queued · block {}",
        running_count(board),
        counted(board.queued.len(), board.queued_more),
        design::grouped(board.height)
    )
}

fn placed_word(run: &Run) -> (&'static str, Tone) {
    match run.placed {
        Placed::Running => ("Running", Tone::Good),
        Placed::Queued => ("Queued", Tone::Quiet),
    }
}

fn what_runs(run: &Run) -> String {
    let what = &run.what;
    what.label
        .clone()
        .or_else(|| what.kept.clone())
        .or_else(|| what.unread.as_ref().map(|why| format!("unread: {why}")))
        .unwrap_or_else(|| "no label".to_owned())
}

fn since(run: &Run) -> String {
    match run.placed {
        Placed::Running => format!("claimed at {}", design::grouped(run.since)),
        Placed::Queued => format!("asked at {}", design::grouped(run.since)),
    }
}

fn offer_caption(offer: &Offer) -> String {
    let labels = match offer.labels.is_empty() {
        true => "no labels".to_owned(),
        false => offer.labels.join(", "),
    };
    format!(
        "{labels} · {} running",
        counted(offer.running.len(), offer.running_more)
    )
}

fn reach(offer: &Offer) -> (&'static str, Tone) {
    match offer.reserved {
        true => ("Reserved", Tone::Warning),
        false => ("Open", Tone::Good),
    }
}

fn offer_key(offer: &Offer) -> String {
    format!("offer-{}", offer.short())
}

fn one_page(view: &Compute, cx: &App) -> bool {
    if view.place.run().is_none() {
        return design::one_page(design::widths::SIDE, cx);
    }
    let rem = cx.rem_size();
    let holds_the_run =
        cx.measure(move |size| design::width_class(size.width, rem) == WidthClass::Wide);
    cx.touch() | !holds_the_run
}

fn offer_row(offer: &Offer, picked: bool, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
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
    let head = design::wraps(div(), ladder)
        .flex()
        .items_center()
        .justify_between()
        .gap_x(design::space::SM)
        .child(design::row_title(
            format!("node {}", offer.short()),
            ladder,
            theme,
        ))
        .child(design::status(format!("{key}-reach"), word, tone, theme));
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(design::row_caption(offer_caption(offer), ladder, theme));
    row.aria_description(format!("{word}, {}", offer_caption(offer)))
        .child(design::lead(
            design::icon("server", ladder.icon_row).text_color(theme.muted),
        ))
        .child(words)
}

fn offers_pane(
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
            design::section_head("compute-offers", "Offers", ladder, theme)
                .child(design::grouped(board.offers.len() as u64)),
        );
    for offer in &board.offers {
        let is_picked = picked.is_some_and(|picked| picked.node == offer.node);
        let chosen = offer.node.clone();
        let pressed = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
            view.go(Place::Node(chosen.clone()), cx);
            if one_page & !window.touch() {
                window.focus("compute-offer-page-back");
            }
        });
        pane = pane.child(
            design::pressed(offer_row(offer, is_picked, ladder, theme), ladder)
                .role(Role::Button)
                .aria_label(format!("Show node {}", offer.short()))
                .when(!one_page, |row| row.aria_toggled(is_picked.into()))
                .focusable()
                .on_click(pressed),
        );
    }
    if board.more {
        let more = cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.show_more(cx));
        pane = pane.child(
            div().p(design::space::BLOCK).child(
                design::button("more", "Show more", ladder, theme, more)
                    .named("Show more nodes")
                    .small(),
            ),
        );
    }
    pane.child(
        div()
            .flex()
            .flex_col()
            .items_start()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .child(design::quiet(RUNS_ON, theme))
            .child(add_computer(ladder, theme)),
    )
}

fn fact(label: &str, value: impl IntoElement, ladder: &Ladder, theme: &Theme) -> Div {
    design::fact(label.to_owned(), value, ladder, theme)
}

fn key(id: &'static str, node: &str) -> Stateful<Div> {
    let drawn = design::mono(node.to_owned()).whitespace_normal().id(id);
    design::read_as(drawn, design::spelled(node))
}

fn listed(words: &[String], none: &str) -> String {
    match words.is_empty() {
        true => none.to_owned(),
        false => words.join(", "),
    }
}

fn offer_head(offer: &Offer, ladder: &Ladder, theme: &Theme) -> Div {
    let (word, tone) = reach(offer);
    let state = design::status("offer-reach", word, tone, theme);
    let connect = match &offer.connect {
        None => "any port".to_owned(),
        Some(ports) if ports.is_empty() => "no network".to_owned(),
        Some(ports) => (ports.iter().map(u16::to_string))
            .collect::<Vec<_>>()
            .join(", "),
    };
    design::section(theme)
        .gap(design::space::XXS)
        .child(design::status_line(
            design::row_title(format!("node {}", offer.short()), ladder, theme),
            Some(state.into_any_element()),
            Some(offer_caption(offer).into()),
            None,
            ladder,
            theme,
        ))
        .child(fact(
            "Node key",
            key("offer-key", &offer.node),
            ladder,
            theme,
        ))
        .child(fact(
            "Toolchains",
            listed(&offer.toolchains, "none"),
            ladder,
            theme,
        ))
        .child(fact(
            "Reads",
            listed(&offer.read, "nothing outside its run"),
            ladder,
            theme,
        ))
        .child(fact("Connects to", connect, ladder, theme))
}

fn cell(column: Column, child: impl IntoElement) -> Div {
    design::cell(column, child)
}

fn table_head(ladder: &Ladder, theme: &Theme) -> Div {
    design::table_head(ladder, theme)
        .px(design::space::BLOCK)
        .child(cell(NUMBER, "Run"))
        .child(cell(STATE, "State"))
        .child(cell(WHO, "Who asked"))
        .child(cell(WHAT, "What it runs"))
        .child(cell(SINCE, "Since"))
}

fn run_key(id: u64) -> String {
    format!("run-{id}")
}

fn run_row(
    view: &Compute,
    run: &Run,
    row: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let id = run.id;
    let is_open = view.place.run() == Some(id);
    let opens = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
        view.open_run(id, cx);
        let way_out = match one_page(view, cx) {
            true => "compute-run-page-back",
            false => "run-close",
        };
        if !window.touch() {
            window.focus(way_out);
        }
    });
    let is_beside = !one_page(view, cx);
    let (word, _) = placed_word(run);
    let who = view.who(run.account);
    let says = format!("{word}, asked by {who}, {}, {}", what_runs(run), since(run));
    design::pressed(row.when(is_open, |row| row.bg(theme.accent_soft)), ladder)
        .role(Role::Button)
        .aria_label(format!("Open run {id}"))
        .aria_description(says)
        .when(is_beside, |row| row.aria_toggled(is_open.into()))
        .focusable()
        .on_click(opens)
}

fn table_row(
    view: &Compute,
    run: &Run,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let id = run_key(run.id);
    let (word, tone) = placed_word(run);
    let line = design::table_row(SharedString::from(id.clone()), ladder, theme)
        .px(design::space::BLOCK)
        .child(cell(NUMBER, format!("#{}", run.id)))
        .child(cell(
            STATE,
            design::status(format!("{id}-state"), word, tone, theme),
        ))
        .child(cell(WHO, view.who(run.account)))
        .child(cell(WHAT, design::mono(what_runs(run))))
        .child(cell(SINCE, design::grouped(run.since)));
    run_row(view, run, line, ladder, theme, cx)
}

fn phone_row(
    view: &Compute,
    run: &Run,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let id = run_key(run.id);
    let (word, tone) = placed_word(run);
    let head = design::wraps(div(), ladder)
        .flex()
        .items_center()
        .justify_between()
        .gap_x(design::space::SM)
        .child(design::row_title(
            format!("#{} · {}", run.id, view.who(run.account)),
            ladder,
            theme,
        ))
        .child(design::status(format!("{id}-state"), word, tone, theme));
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(design::row_caption(
            format!("{} · {}", what_runs(run), since(run)),
            ladder,
            theme,
        ));
    let row = design::row(id, ladder, theme).flex_none().child(words);
    run_row(view, run, row, ladder, theme, cx)
}

fn runs_section(
    view: &Compute,
    runs: Runs,
    narrow: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let head = design::section_head(
        ElementId::Name(format!("runs-{}", runs.title).into()),
        runs.title,
        ladder,
        theme,
    )
    .child(runs.count);
    let mut shown = div().flex().flex_col().child(head);
    if runs.listed.is_empty() {
        return shown.child(
            div()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .child(design::quiet(runs.empty, theme)),
        );
    }
    if !narrow {
        shown = shown.child(table_head(ladder, theme));
    }
    for run in runs.listed {
        shown = match narrow {
            true => shown.child(phone_row(view, run, ladder, theme, cx)),
            false => shown.child(table_row(view, run, ladder, theme, cx)),
        };
    }
    shown
}

fn run_panel(view: &Compute, run: &Run, ladder: &Ladder, theme: &Theme) -> Div {
    let what = &run.what;
    let (word, _) = placed_word(run);
    let mut panel = design::section(theme)
        .gap(design::space::XXS)
        .child(fact("State", word, ladder, theme))
        .child(fact("Who asked", view.who(run.account), ladder, theme))
        .child(fact("Through", run.requester.clone(), ladder, theme))
        .child(fact("Since", since(run), ladder, theme));
    if let Some(node) = &run.node {
        panel = panel.child(fact("Node", key("run-node", node), ladder, theme));
    }
    if let Some(why) = &what.unread {
        return panel.child(fact(
            "What it runs",
            format!("unread: {why}"),
            ladder,
            theme,
        ));
    }
    let mono = |text: String| design::mono(text).whitespace_normal();
    panel
        .child(fact(
            "Label",
            what.label.clone().unwrap_or_else(|| "none".to_owned()),
            ladder,
            theme,
        ))
        .child(fact(
            "Toolchain",
            what.toolchain.clone().unwrap_or_else(|| "none".to_owned()),
            ladder,
            theme,
        ))
        .child(fact("Command", mono(what.command.join(" ")), ladder, theme))
        .child(fact(
            "Inputs",
            mono(listed(&what.inputs, "none")),
            ladder,
            theme,
        ))
        .child(fact(
            "Environment",
            mono(listed(&what.env, "none")),
            ladder,
            theme,
        ))
        .child(fact(
            "Kept to",
            mono(what.kept.clone().unwrap_or_else(|| "nowhere".to_owned())),
            ladder,
            theme,
        ))
}

fn desktop(
    view: &Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let chosen = (view.place.node()).and_then(|node| board.offer(node));
    let chosen = chosen.or_else(|| board.offers.first());
    let narrow = view.place.run().is_some();
    let left = offers_pane(board, chosen, false, ladder, theme, cx)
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
    if let Some(offer) = chosen {
        right = right
            .child(offer_head(offer, ladder, theme))
            .child(runs_section(
                view,
                running_runs(offer),
                narrow,
                ladder,
                theme,
                cx,
            ));
    }
    right = right.child(runs_section(
        view,
        queued_runs(board),
        narrow,
        ladder,
        theme,
        cx,
    ));
    let mut body = div().flex().flex_1().min_h(px(0.)).child(left).child(right);
    if let Some(run) = view.place.run().and_then(|id| board.run(id)) {
        let opener = run_key(run.id);
        let close = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
            view.back(cx);
            window.focus(opener.clone());
        });
        let named = design::row_title(format!("Run {}", run.id), ladder, theme)
            .id("run-title")
            .role(Role::Heading)
            .aria_level(2);
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::MD)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(named)
            .child(
                design::button("run-close", "Close", ladder, theme, close)
                    .named(format!("Close run {}", run.id))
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
                .child(run_panel(view, run, ladder, theme)),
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
    let queued = runs_section(view, queued_runs(board), true, ladder, theme, cx);
    offers_pane(board, None, true, ladder, theme, cx).child(queued)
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
        .child(offer_head(offer, ladder, theme))
        .child(runs_section(
            view,
            running_runs(offer),
            true,
            ladder,
            theme,
            cx,
        ))
}

fn paged(
    view: &Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Page {
    let opened_by = match view.place.run() {
        Some(id) => Some(run_key(id)),
        None => (view.place.node())
            .and_then(|node| board.offer(node))
            .map(offer_key),
    };
    let back = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
        view.back(cx);
        let row = opened_by.clone().filter(|_| !window.touch());
        if let Some(row) = row {
            window.focus(row);
        }
    });
    if let Some(run) = view.place.run().and_then(|id| board.run(id)) {
        return design::page(
            "compute-run-page",
            format!("Run {}", run.id),
            Nav::back(2, back),
            ladder,
            theme,
        )
        .caption(since(run))
        .child(
            div()
                .id("compute-run")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(run_panel(view, run, ladder, theme)),
        );
    }
    match view.place.node().and_then(|node| board.offer(node)) {
        Some(offer) => design::page(
            "compute-offer-page",
            format!("node {}", offer.short()),
            Nav::back(1, back),
            ladder,
            theme,
        )
        .caption(offer_caption(offer))
        .child(paged_offer(view, offer, ladder, theme, cx)),
        None => design::page("compute-page", "Compute", Nav::Child, ladder, theme)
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
        let page = match board {
            Some(board) if board.offers.is_empty() && board.queued.is_empty() => {
                design::page("compute-page", "Compute", Nav::Child, ladder, &theme)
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
                                    "No compute offered",
                                    format!("{RUNS_ON} One shows here once its owner offers it."),
                                    ladder,
                                    &theme,
                                )
                                .flex_none()
                                .child(add_computer(ladder, &theme)),
                            ),
                    )
            }
            Some(board) if one_page => paged(self, board, ladder, &theme, cx),
            Some(board) => design::page("compute-page", "Compute", Nav::Child, ladder, &theme)
                .caption(caption(board))
                .child(desktop(self, board, ladder, &theme, cx)),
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
                    _ => page.child(div().p(design::space::BLOCK).child(design::waiting(
                        "compute-reading",
                        "Reading",
                        &theme,
                    ))),
                }
            }
        };
        let gone =
            (self.gone()).map(|id| design::Said::polite(format!("Run {id} has left the list.")));
        let told = self.told.tells("compute-gone", gone, cx);
        let is_away = board.is_some() & (self.place() != Place::Home);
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
