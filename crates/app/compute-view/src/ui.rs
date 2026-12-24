//! How compute reads on screen: on a desktop the offers beside the chosen one (what it offers, the
//! runs its node runs, the runs queued) and an opened run beside them; on a phone one page at a time.
use view::design::{Column, Ladder, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Board, Compute, Offer, Placed, Run};

const NUMBER: Column = Column::Fixed(design::widths::NUMBER);
const STATE: Column = Column::Share(1.);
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

fn queued_title(board: &Board) -> String {
    let count = design::grouped(board.queued.len() as u64);
    match board.queued_more {
        true => format!("Queued, the oldest {count}"),
        false => format!("Queued {count}"),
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

fn running_title(offer: &Offer) -> String {
    let held = counted(offer.running.len(), offer.running_more);
    format!("Running {held}")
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

fn offer_row(offer: &Offer, picked: bool, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let key = format!("offer-{}", offer.short());
    let row = design::row(key.clone(), ladder, theme)
        .flex_none()
        .items_start()
        .min_h(ladder.row_tall);
    let row = match picked {
        true => row.bg(theme.accent_soft),
        false => row,
    };
    let (word, tone) = reach(offer);
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(design::space::SM)
        .child(design::row_title(
            format!("node {}", offer.short()),
            ladder,
            theme,
        ))
        .child(design::status(format!("{key}-reach"), word, tone, theme));
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(design::row_caption(offer_caption(offer), ladder, theme));
    row.child(design::lead(
        design::icon("server", ladder.icon_row).text_color(theme.muted),
    ))
    .child(words)
}

fn offers_pane(
    board: &Board,
    picked: Option<&Offer>,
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
            div()
                .flex()
                .justify_between()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child("Offers")
                .child(design::grouped(board.offers.len() as u64)),
        );
    for offer in &board.offers {
        let is_picked = picked.is_some_and(|picked| picked.node == offer.node);
        let chosen = offer.node.clone();
        let pressed = cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| {
            view.select(chosen.clone(), cx)
        });
        pane = pane.child(
            design::pressed(offer_row(offer, is_picked, ladder, theme), ladder)
                .role(Role::Button)
                .aria_label(format!("Show node {}", offer.short()))
                .aria_toggled(match is_picked {
                    true => view::Toggled::True,
                    false => view::Toggled::False,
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

fn picked<'a>(view: &Compute, board: &'a Board) -> Option<&'a Offer> {
    let chosen = (view.selected.as_ref())
        .and_then(|node| board.offers.iter().find(|offer| &offer.node == node));
    chosen.or_else(|| board.offers.first())
}

fn picked_run<'a>(view: &Compute, board: &'a Board) -> Option<&'a Run> {
    let id = view.run?;
    (board.offers.iter().flat_map(|offer| &offer.running))
        .chain(&board.queued)
        .find(|run| run.id == id)
}

fn fact(label: &str, value: impl IntoElement, ladder: &Ladder, theme: &Theme) -> Div {
    design::fact(label.to_owned(), value, ladder, theme)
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
            design::mono(offer.node.clone()).whitespace_normal(),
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

fn opens(
    id: u64,
    cx: &mut Context<Compute>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |view: &mut Compute, _: &ClickEvent, _, cx| view.pick_run(Some(id), cx))
}

fn table_row(
    view: &mut Compute,
    run: &Run,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let id = format!("run-{}", run.id);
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
    let line = match view.run == Some(run.id) {
        true => line.bg(theme.accent_soft),
        false => line,
    };
    design::pressed(line, ladder)
        .role(Role::Button)
        .aria_label(format!("Open run {}", run.id))
        .focusable()
        .on_click(opens(run.id, cx))
}

fn phone_row(
    view: &mut Compute,
    run: &Run,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let id = format!("run-{}", run.id);
    let (word, tone) = placed_word(run);
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(design::space::SM)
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
    design::pressed(
        design::row(id, ladder, theme).flex_none().child(words),
        ladder,
    )
    .role(Role::Button)
    .aria_label(format!("Open run {}", run.id))
    .focusable()
    .on_click(opens(run.id, cx))
}

fn runs_section(
    view: &mut Compute,
    (title, empty): (&str, &str),
    runs: &[Run],
    touch: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let mut shown = div().flex().flex_col().child(
        div()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .child(design::row_title(title.to_owned(), ladder, theme)),
    );
    if runs.is_empty() {
        return shown.child(
            div()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .child(design::quiet(empty.to_owned(), theme)),
        );
    }
    if !touch {
        shown = shown.child(table_head(ladder, theme));
    }
    for run in runs {
        shown = match touch {
            true => shown.child(phone_row(view, run, ladder, theme, cx)),
            false => shown.child(table_row(view, run, ladder, theme, cx)),
        };
    }
    shown
}

fn run_panel(view: &mut Compute, run: &Run, ladder: &Ladder, theme: &Theme) -> Div {
    let what = &run.what;
    let (word, _) = placed_word(run);
    let mut panel = design::section(theme)
        .gap(design::space::XXS)
        .child(fact("State", word, ladder, theme))
        .child(fact("Who asked", view.who(run.account), ladder, theme))
        .child(fact("Through", run.requester.clone(), ladder, theme))
        .child(fact("Since", since(run), ladder, theme));
    if let Some(node) = &run.node {
        panel = panel.child(fact(
            "Node",
            design::mono(node.clone()).whitespace_normal(),
            ladder,
            theme,
        ));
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
    view: &mut Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let chosen = picked(view, board).cloned();
    let left = offers_pane(board, chosen.as_ref(), ladder, theme, cx)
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
    if let Some(offer) = &chosen {
        let title = running_title(offer);
        right = right
            .child(offer_head(offer, ladder, theme))
            .child(runs_section(
                view,
                (&title, "This node runs nothing now."),
                &offer.running,
                false,
                ladder,
                theme,
                cx,
            ));
    }
    right = right.child(runs_section(
        view,
        (&queued_title(board), "No run waits for a node."),
        &board.queued,
        false,
        ladder,
        theme,
        cx,
    ));
    let mut body = div().flex().flex_1().min_h(px(0.)).child(left).child(right);
    if let Some(run) = picked_run(view, board).cloned() {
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
            .child(design::row_title(format!("Run {}", run.id), ladder, theme))
            .child(design::button("run-close", "Close", ladder, theme, close).small());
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
                .child(run_panel(view, &run, ladder, theme)),
        );
    }
    body
}

fn phone_home(
    view: &mut Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let queued = runs_section(
        view,
        (&queued_title(board), "No run waits for a node."),
        &board.queued,
        true,
        ladder,
        theme,
        cx,
    );
    offers_pane(board, None, ladder, theme, cx).child(queued)
}

fn phone_offer(
    view: &mut Compute,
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
            (&running_title(offer), "This node runs nothing now."),
            &offer.running,
            true,
            ladder,
            theme,
            cx,
        ))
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

fn phone(
    view: &mut Compute,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Page {
    if let Some(run) = picked_run(view, board).cloned() {
        return design::page(
            "compute-run-page",
            format!("Run {}", run.id),
            Nav::back(2, back(cx, |view, cx| view.pick_run(None, cx))),
            ladder,
            theme,
        )
        .caption(since(&run))
        .child(
            div()
                .id("compute-run")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(run_panel(view, &run, ladder, theme)),
        );
    }
    let chosen = picked(view, board).cloned().filter(|_| view.opened);
    match chosen {
        Some(offer) => design::page(
            "compute-offer-page",
            format!("node {}", offer.short()),
            Nav::back(1, back(cx, Compute::close_offer)),
            ladder,
            theme,
        )
        .caption(offer_caption(&offer))
        .child(phone_offer(view, &offer, ladder, theme, cx)),
        None => design::page("compute-page", "Compute", Nav::Child, ladder, theme)
            .caption(caption(board))
            .child(phone_home(view, board, ladder, theme, cx)),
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
            Some(board) if board.offers.is_empty() && board.queued.is_empty() => {
                design::page("compute-page", "Compute", Nav::Child, ladder, &theme)
                    .caption(caption(board))
                    .child(
                        design::empty_state(
                            "compute-empty",
                            "server",
                            "No compute offered",
                            format!("{RUNS_ON} One shows here once its owner offers it."),
                            ladder,
                            &theme,
                        )
                        .child(add_computer(ladder, &theme)),
                    )
            }
            Some(board) if touch => phone(self, board, ladder, &theme, cx),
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
        let deeper = touch && board.is_some() && (self.opened || self.run.is_some());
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
