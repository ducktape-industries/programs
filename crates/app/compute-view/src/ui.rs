//! How compute reads on screen: the offers beside the chosen one (what it offers, the runs its node
//! runs, the runs queued) and an opened run beside them; on a phone, and where they do not fit, one
//! page at a time.
use view::design::{Column, Ladder, Nav, Page, Tone, WidthClass};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Board, Compute, Offer, Placed, Run};

const NUMBER: Column = Column::Fixed(design::widths::NUMBER);
const STATE: Column = Column::Fixed(design::widths::NUMBER);
const WHO: Column = Column::Share(1.3);
const WHAT: Column = Column::Share(2.);
const SINCE: Column = Column::Fixed(design::widths::NUMBER);

const GUIDE: &str = "https://ducktape.industries/start.html#compute";

fn add_computer(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::link(
        "add-computer",
        say!(how_to_add_computer),
        GUIDE,
        ladder,
        theme,
    )
}

fn queued_runs(board: &Board) -> Runs<'_> {
    let count = design::grouped(board.queued.len() as u64);
    Runs {
        title: say!(queued),
        count: match board.queued_more {
            true => say!(oldest_count, count),
            false => count,
        },
        empty: say!(no_run_waits_for_node),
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
        title: say!(running),
        count: counted(offer.running.len(), offer.running_more),
        empty: say!(this_node_runs_nothing_now),
        listed: &offer.running,
    }
}

fn caption(board: &Board) -> String {
    say!(
        board_running_queued_more_queued,
        board = running_count(board),
        queued_more = counted(board.queued.len(), board.queued_more)
    )
}

fn placed_word(run: &Run) -> (&'static str, Tone) {
    match run.placed {
        Placed::Running => (say!(running), Tone::Good),
        Placed::Queued => (say!(queued), Tone::Quiet),
        Placed::Ended => (say!(ended), Tone::Quiet),
    }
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
        Placed::Ended => say!(ended_in_text).to_owned(),
    }
}

fn offer_caption(offer: &Offer) -> String {
    let labels = match offer.labels.is_empty() {
        true => say!(no_labels).to_owned(),
        false => offer.labels.join(", "),
    };
    say!(
        labels_running_more_running,
        labels,
        running_more = counted(offer.running.len(), offer.running_more)
    )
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
            say!(node_offer, offer = offer.short()),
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
            design::section_head("compute-offers", say!(offers), ladder, theme)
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
            design::pressed(offer_row(offer, is_picked, ladder, theme), ladder)
                .role(Role::Button)
                .aria_label(say!(show_node_offer, offer = offer.short()))
                .when(!one_page, |row| row.aria_toggled(is_picked.into()))
                .focusable()
                .on_click(pressed),
        );
    }
    let further = design::Further::of(board.more, view.reads_more(), view.board.refused());
    let more = cx.listener(|view: &mut Compute, _: &ClickEvent, _, cx| view.show_more(cx));
    let more = design::show_more(further, ("more", say!(nodes_in_text)), ladder, theme, more);
    pane = pane.children(more);
    pane.child(
        div()
            .flex()
            .flex_col()
            .items_start()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .child(design::quiet(say!(builds_and_checks_run_on), theme))
            .child(add_computer(ladder, theme)),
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

fn offer_head(
    view: &Compute,
    offer: &Offer,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let (word, tone) = reach(offer);
    let state = design::status("offer-reach", word, tone, theme);
    let ports = offer.connect.iter().flatten().map(u16::to_string);
    let connect = listed(&ports.collect::<Vec<_>>(), say!(its_node_only));
    design::section(theme)
        .gap(design::space::XXS)
        .child(design::status_line(
            design::row_title(say!(node_offer, offer = offer.short()), ladder, theme),
            Some(state.into_any_element()),
            Some(offer_caption(offer).into()),
            None,
            ladder,
            theme,
        ))
        .child(fact(
            say!(node_key),
            copied(
                ("offer-key", say!(node_key_in_text), &offer.node),
                view,
                cx,
                ladder,
                theme,
            ),
            ladder,
            theme,
        ))
        .child(fact(
            say!(toolchains),
            listed(&offer.toolchains, say!(none)),
            ladder,
            theme,
        ))
        .child(fact(
            say!(reads),
            listed(&offer.read, say!(nothing_outside_its_run)),
            ladder,
            theme,
        ))
        .child(fact(say!(connects_to), connect, ladder, theme))
}

fn cell(column: Column, child: impl IntoElement) -> Div {
    design::cell(column, child)
}

fn table_head(ladder: &Ladder, theme: &Theme) -> Div {
    design::table_head(ladder, theme)
        .px(design::space::BLOCK)
        .child(cell(NUMBER, say!(run)))
        .child(cell(STATE, say!(state)))
        .child(cell(WHO, say!(who_asked)))
        .child(cell(WHAT, say!(what_it_runs)))
        .child(cell(SINCE, say!(since)))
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
    let is_open = view.run.ready().is_some_and(|open| open.id == id);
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
    let says = say!(
        word_asked_by_who_run,
        word,
        who,
        run = what_runs(run),
        since = since(run)
    );
    design::pressed(row.when(is_open, |row| row.bg(theme.accent_soft)), ladder)
        .role(Role::Button)
        .aria_label(say!(open_run_id, id))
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
        .child(cell(SINCE, run.since.clone()));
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

/// Where a run keeps its log and what it made. Files holds nothing there before the run ended.
fn kept_to(
    view: &Compute,
    run: &Run,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Div> {
    let folder = run.what.kept.as_ref()?;
    let segments: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let link = ducklink::mint(&view.chain, files_contract::PROGRAM, &segments);
    let link = link.filter(|_| run.placed == Placed::Ended);
    let open = link.map(|link| {
        let open = design::link("run-kept", say!(open_in_files), link, ladder, theme);
        div().flex().child(open)
    });
    let folder = copied(
        ("run-folder", say!(folder_in_text), folder),
        view,
        cx,
        ladder,
        theme,
    );
    let kept = div().flex().flex_col().child(folder);
    Some(fact(say!(kept_to), kept.children(open), ladder, theme))
}

fn run_panel(
    view: &Compute,
    run: &Run,
    cx: &Context<Compute>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let what = &run.what;
    let (word, _) = placed_word(run);
    let mut panel = design::section(theme)
        .gap(design::space::XXS)
        .child(fact(say!(state), word, ladder, theme))
        .child(fact(say!(who_asked), view.who(run.account), ladder, theme))
        .child(fact(say!(through), run.requester.clone(), ladder, theme));
    if run.placed != Placed::Ended {
        panel = panel.child(fact(say!(since), since(run), ladder, theme));
    }
    if let Some(node) = &run.node {
        let node = copied(
            ("run-node", say!(node_key_in_text), node),
            view,
            cx,
            ladder,
            theme,
        );
        panel = panel.child(fact(say!(node), node, ladder, theme));
    }
    if let Some(why) = &what.unread {
        let unread = say!(unread_why, why);
        return panel
            .child(fact(say!(what_it_runs), unread, ladder, theme))
            .children(kept_to(view, run, cx, ladder, theme));
    }
    let mono = |text: String| design::mono(text).whitespace_normal();
    let command = what.command.join(" ");
    let command = copied(
        ("run-command", say!(command_in_text), &command),
        view,
        cx,
        ladder,
        theme,
    );
    panel
        .child(fact(
            say!(label),
            what.label.clone().unwrap_or_else(|| say!(none).to_owned()),
            ladder,
            theme,
        ))
        .child(fact(
            say!(toolchain),
            what.toolchain
                .clone()
                .unwrap_or_else(|| say!(none).to_owned()),
            ladder,
            theme,
        ))
        .child(fact(say!(command), command, ladder, theme))
        .child(fact(
            say!(inputs),
            mono(listed(&what.inputs, say!(none))),
            ladder,
            theme,
        ))
        .child(fact(
            say!(environment),
            mono(listed(&what.env, say!(none))),
            ladder,
            theme,
        ))
        .children(kept_to(view, run, cx, ladder, theme))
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
    if let Some(offer) = chosen {
        right = right
            .child(offer_head(view, offer, cx, ladder, theme))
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
    if let Some(run) = view.run.ready() {
        let opener = match run.placed {
            Placed::Ended => chosen.map(offer_key),
            Placed::Queued | Placed::Running => Some(run_key(run.id)),
        };
        let close = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
            view.back(cx);
            if let Some(opener) = opener.clone() {
                window.focus(opener);
            }
        });
        let named = design::row_title(say!(run_id, id = run.id), ladder, theme)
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
                .child(run_panel(view, run, cx, ladder, theme)),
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
    offers_pane(view, board, None, true, ladder, theme, cx).child(queued)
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
        .child(offer_head(view, offer, cx, ladder, theme))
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
    let offer = (view.node.as_ref()).and_then(|node| board.offer(node));
    let run = view.run.ready();
    let opened_by = match run {
        Some(run) if run.placed != Placed::Ended => Some(run_key(run.id)),
        Some(_) if offer.is_some() => Some("compute-offer-page-back".to_owned()),
        Some(_) => board.offers.first().map(offer_key),
        None => offer.map(offer_key),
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
            say!(run_id, id = run.id),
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
                .child(run_panel(view, run, cx, ladder, theme)),
        );
    }
    match offer {
        Some(offer) => design::page(
            "compute-offer-page",
            say!(node_offer, offer = offer.short()),
            Nav::back(1, back),
            ladder,
            theme,
        )
        .caption(offer_caption(offer))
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
                                .child(add_computer(ladder, &theme)),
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
                    _ => page.child(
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
