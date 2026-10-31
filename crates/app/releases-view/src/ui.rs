//! How releases read on screen: the figures, a chart of releases and one of tokens per day, the
//! picked day's releases as a table and the picked release beside it (desktop); on a phone the same
//! parts stacked, a release opening as its own page.
use view::design::{Column, Ladder, Nav, Series, Span, Stacks, Tone, section};
use view::prelude::*;
use view::{Div, Hsla, Stateful};

use crate::model::{self, Day, Kind, Release, Took};
use crate::{Board, Range, Releases};

const TIME: Column = Column::Fixed(design::widths::NUMBER);
const WHAT: Column = Column::Share(1.);
const KIND: Column = Column::Fixed(design::widths::LABEL);
const TOKENS: Column = Column::Fixed(design::widths::NUMBER);
const STATE: Column = Column::Fixed(design::widths::LABEL);

fn day_start(day: u64) -> u64 {
    let midnight = day * model::DAY_MS;
    let ahead = design::local(midnight) as i64 - midnight as i64;
    (midnight as i64 - ahead) as u64
}

fn day_tick(time: u64) -> String {
    design::day(time)
}

fn change_note(today: u64, yesterday: u64) -> String {
    match today.cmp(&yesterday) {
        std::cmp::Ordering::Greater => format!("+{} on yesterday", today - yesterday),
        std::cmp::Ordering::Less => format!("−{} on yesterday", yesterday - today),
        std::cmp::Ordering::Equal => "same as yesterday".into(),
    }
}

fn figures(view: &Releases, board: &Board, days: &[Day], ladder: &Ladder, theme: &Theme) -> Div {
    let today = days.last().cloned().unwrap_or_default();
    let yesterday = days.iter().rev().nth(1).cloned().unwrap_or_default();
    let total: u64 = days.iter().map(Day::count).sum();
    let best = days.iter().map(Day::count).max().unwrap_or(0);
    let rolled: u64 = days.iter().map(|day| day.rolled_back).sum();
    let tokens: u64 = days.iter().map(Day::tokens).sum();
    let with_job = board
        .releases
        .iter()
        .filter(|release| board.took(release).is_some())
        .count() as u64;
    let per_release = tokens.checked_div(with_job).unwrap_or(0);
    let today_number = board.today();
    let biggest = board
        .releases
        .iter()
        .filter(|release| model::day_of(release.time) == today_number)
        .filter_map(|release| board.took(release).map(|took| (took.total(), release)))
        .max_by_key(|(total, _)| *total);
    let span = view.range.days();
    let average = total as f64 / span as f64;
    let share = match total {
        0 => "none rolled back".to_owned(),
        _ => format!("{:.1}% of releases", rolled as f64 * 100. / total as f64),
    };
    let parts = [
        design::figure(
            "figure-today",
            "Today",
            design::plural(today.count(), "release", "releases"),
            ladder,
            theme,
        )
        .note(change_note(today.count(), yesterday.count())),
        design::figure(
            "figure-window",
            format!("{span} days"),
            design::grouped(total),
            ladder,
            theme,
        )
        .note(format!("{average:.1} a day · best {best}")),
        design::figure(
            "figure-rolled",
            "Rolled back",
            design::grouped(rolled),
            ladder,
            theme,
        )
        .note(share),
        design::figure(
            "figure-tokens",
            "Tokens today",
            model::tokens(today.tokens()),
            ladder,
            theme,
        )
        .note(format!("{} new · rest cache", model::tokens(today.new))),
        design::figure(
            "figure-per-release",
            "Per release",
            model::tokens(per_release),
            ladder,
            theme,
        )
        .note(format!("over {span} days")),
        design::figure(
            "figure-biggest",
            "Biggest today",
            biggest.map_or("—".to_owned(), |(total, _)| model::tokens(total)),
            ladder,
            theme,
        )
        .note(
            biggest.map_or("no release today".to_owned(), |(_, release)| {
                release.title().to_owned()
            }),
        ),
    ];
    let cells = parts
        .into_iter()
        .map(IntoElement::into_any_element)
        .collect();
    section(theme).child(design::figures(cells, ladder))
}

fn range_switch(
    view: &Releases,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Stateful<Div> {
    let choices = Range::ALL.map(|range| {
        (
            ElementId::from(SharedString::from(format!("range-{}", range.days()))),
            SharedString::from(range.label()),
        )
    });
    let picked = Range::ALL.iter().position(|range| *range == view.range);
    let entity = cx.entity().downgrade();
    design::segmented(
        "range",
        "Days shown",
        ladder,
        theme,
        picked,
        choices,
        move |index, _, cx| {
            let range = Range::ALL[index.min(Range::ALL.len() - 1)];
            let _ = entity.update(cx, |view, cx| view.set_range(range, cx));
        },
    )
}

fn day_words(day: u64) -> String {
    let noon = day * model::DAY_MS + model::DAY_MS / 2;
    design::day(noon.saturating_sub(design::local(noon) - noon))
}

struct Plot {
    id: &'static str,
    title: &'static str,
    now: String,
    legend: Vec<(Hsla, &'static str)>,
    columns: Vec<(u64, Vec<f64>)>,
}

fn chart(
    view: &Releases,
    plot: Plot,
    span: Span,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Stateful<Div> {
    let top = (plot.columns.iter())
        .map(|(_, layers)| layers.iter().sum::<f64>())
        .fold(1., f64::max);
    let key = format!("releases-{}", plot.id);
    let plotted = view.plots.get(&key).copied();
    let shown = design::day(span.picked.unwrap_or(span.from));
    let stacks = Stacks {
        columns: plot.columns,
        width: model::DAY_MS,
        top,
    };
    let chart = design::chart(
        key.clone(),
        plot.title,
        Series::default(),
        span,
        ladder,
        theme,
    )
    .stacked(stacks)
    .ticks(day_tick)
    .reading(plot.now, shown)
    .plotted(plotted)
    .on_bounds(
        cx.listener(move |view: &mut Releases, bounds: &Bounds<Pixels>, _, cx| {
            view.plotted(key.clone(), *bounds, cx)
        }),
    )
    .on_pick(
        cx.listener(|view: &mut Releases, picked: &Option<u64>, _, cx| view.hover(*picked, cx)),
    )
    .on_press(
        cx.listener(|view: &mut Releases, picked: &Option<u64>, _, cx| view.pressed(*picked, cx)),
    );
    div()
        .id(plot.id)
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .flex_1()
        .min_w(design::widths::SIDE)
        .cursor_pointer()
        .child(chart)
        .child(design::legend(&plot.legend, ladder, theme))
}

fn charts(
    view: &Releases,
    days: &[Day],
    picked: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Div {
    let shown = view.hovered.map_or(picked, model::day_of);
    let on = (days.iter())
        .find(|day| day.day == shown)
        .cloned()
        .unwrap_or_default();
    let first = days.first().map_or(shown, |day| day.day);
    let last = days.last().map_or(shown, |day| day.day);
    let span = Span {
        from: day_start(first),
        to: day_start(last) + model::DAY_MS,
        picked: Some(day_start(shown)),
    };
    let releases = Plot {
        id: "releases-day",
        title: "Releases per day",
        now: design::plural(on.count(), "release", "releases"),
        legend: vec![
            (design::shade(theme, 0), "Programs"),
            (design::shade(theme, 1), "App"),
            (design::shade(theme, 2), "Command line"),
            (design::shade(theme, 3), "Rolled back"),
        ],
        columns: (days.iter())
            .map(|day| {
                let programs = day.kinds[0].saturating_sub(day.rolled_back);
                let layers = vec![
                    programs as f64,
                    day.kinds[1] as f64,
                    day.kinds[2] as f64,
                    day.rolled_back as f64,
                ];
                (day_start(day.day), layers)
            })
            .collect(),
    };
    let tokens = Plot {
        id: "tokens-day",
        title: "Tokens per day",
        now: format!("{} tokens", model::tokens(on.tokens())),
        legend: vec![
            (design::shade(theme, 0), "New (in, out, cache writes)"),
            (design::shade(theme, 1), "Read from cache"),
        ],
        columns: (days.iter())
            .map(|day| (day_start(day.day), vec![day.new as f64, day.cache as f64]))
            .collect(),
    };
    section(theme).child(
        div()
            .flex()
            .flex_wrap()
            .gap(design::space::XL)
            .child(chart(view, releases, span, ladder, theme, cx))
            .child(chart(view, tokens, span, ladder, theme, cx)),
    )
}

fn kind_filter(
    view: &Releases,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Stateful<Div> {
    let day = view.day(board);
    let on_day: Vec<&Release> = board
        .releases
        .iter()
        .filter(|release| model::day_of(release.time) == day)
        .collect();
    let count = |kind: Option<Kind>| {
        on_day
            .iter()
            .filter(|release| kind.is_none_or(|kind| release.kind == kind))
            .count()
    };
    let kinds: Vec<Option<Kind>> = std::iter::once(None).chain(Kind::ALL.map(Some)).collect();
    let choices: Vec<(ElementId, SharedString)> = kinds
        .iter()
        .map(|kind| {
            let (key, word) = match kind {
                Some(kind) => (kind.key(), kind.plural()),
                None => ("all", "All"),
            };
            (
                ElementId::from(SharedString::from(format!("kind-{key}"))),
                SharedString::from(format!("{word} {}", count(*kind))),
            )
        })
        .collect();
    let picked = kinds.iter().position(|kind| *kind == view.kind);
    let entity = cx.entity().downgrade();
    design::segmented(
        "kinds",
        "Releases shown",
        ladder,
        theme,
        picked,
        choices,
        move |index, _, cx| {
            let kind = kinds.get(index).copied().flatten();
            let _ = entity.update(cx, |view, cx| view.pick_kind(kind, cx));
        },
    )
}

fn badge(release: &Release, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let id = format!("{}-kind", release.key);
    match release.kind {
        Kind::App => design::badge(
            id,
            release.kind.word(),
            ladder,
            theme.agent,
            theme.agent_soft,
        ),
        _ => design::badge(
            id,
            release.kind.word(),
            ladder,
            theme.foreground,
            theme.accent_soft,
        ),
    }
}

fn state(release: &Release, theme: &Theme) -> Stateful<Div> {
    let id = format!("{}-state", release.key);
    match release.rolled_back {
        true => design::status(id, "Rolled back", Tone::Danger, theme),
        false => design::status(id, "Live", Tone::Good, theme),
    }
}

fn tokens_cell(board: &Board, release: &Release, most: u64, theme: &Theme) -> Div {
    let total = board.took(release).map_or(0, Took::total);
    let share = match most {
        0 => 0.,
        _ => total as f32 / most as f32,
    };
    let track = design::share_track(format!("{}-tokens", release.key), theme)
        .h(design::space::XXS)
        .child(design::share_part(share).bg(theme.foreground))
        .child(design::share_part(1. - share));
    let cell = div().flex().flex_col().gap(design::space::HAIR).items_end();
    match board.took(release) {
        Some(_) => cell
            .child(model::tokens(total))
            .child(div().flex().w_full().child(track)),
        None => cell.text_color(theme.muted).child("—"),
    }
}

fn table(
    view: &Releases,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Div {
    let shown = view.shown(board);
    let chosen = view.chosen(board).map(|release| release.key.clone());
    let most = shown
        .iter()
        .filter_map(|release| board.took(release).map(Took::total))
        .sum::<u64>();
    let day = view.day(board);
    let tokens: u64 = board
        .days()
        .iter()
        .find(|it| it.day == day)
        .map_or(0, Day::tokens);
    let named = div()
        .flex()
        .flex_col()
        .child(design::row_title(day_words(day), ladder, theme))
        .child(design::row_caption(
            format!(
                "{} · {} tokens",
                design::plural(shown.len() as u64, "release", "releases"),
                model::tokens(tokens)
            ),
            ladder,
            theme,
        ));
    let (first, today) = (board.first_day, board.today());
    let earlier = cx.listener(move |view: &mut Releases, _: &ClickEvent, _, cx| {
        view.pick_day(day.saturating_sub(1).max(first), cx)
    });
    let later = cx.listener(move |view: &mut Releases, _: &ClickEvent, _, cx| {
        view.pick_day((day + 1).min(today), cx)
    });
    let named = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            design::icon_button(
                "day-earlier",
                design::icon("chevron-left", ladder.icon),
                "The day before",
                ladder,
                theme,
                earlier,
            )
            .enabled(day > first),
        )
        .child(named)
        .child(
            design::icon_button(
                "day-later",
                design::icon("chevron-right", ladder.icon),
                "The day after",
                ladder,
                theme,
                later,
            )
            .enabled(day < today),
        );
    let head = design::section_bar(named, kind_filter(view, board, ladder, theme, cx));
    let list = section(theme).child(head);
    let mut rows = div().flex().flex_col();
    if !ladder.touch {
        rows = rows.child(
            design::table_head(ladder, theme)
                .child(design::cell(TIME, "Time"))
                .child(design::cell(WHAT, "What went live"))
                .child(design::cell(KIND, "Kind"))
                .child(design::cell(TOKENS, "Tokens"))
                .child(design::cell(STATE, "State")),
        );
    }
    if shown.is_empty() {
        return list.child(design::quiet("Nothing went live this day.", theme));
    }
    for release in shown {
        let key = release.key.clone();
        let picked = chosen.as_ref() == Some(&release.key);
        let pressed = cx
            .listener(move |view: &mut Releases, _: &ClickEvent, _, cx| view.pick(key.clone(), cx));
        let mut row = design::table_row(format!("row-{}", release.key), ladder, theme);
        if picked {
            row = row.bg(theme.accent_soft);
        }
        let row = match ladder.touch {
            true => row
                .child(
                    design::row_words(design::row_title(release.title().to_owned(), ladder, theme))
                        .flex_1()
                        .min_w(px(0.))
                        .child(design::row_caption(
                            format!(
                                "{} · {} · {}",
                                design::clock(release.time),
                                release.kind.word(),
                                release.live
                            ),
                            ladder,
                            theme,
                        )),
                )
                .child(design::cell(
                    TOKENS,
                    tokens_cell(board, release, most, theme),
                )),
            false => row
                .child(design::cell(
                    TIME,
                    design::mono(design::clock(release.time)),
                ))
                .child(design::cell(
                    WHAT,
                    design::row_words(design::row_title(release.title().to_owned(), ladder, theme))
                        .child(design::row_caption(release.live.clone(), ladder, theme)),
                ))
                .child(design::cell(
                    KIND,
                    div().flex().child(badge(release, ladder, theme)),
                ))
                .child(design::cell(
                    TOKENS,
                    tokens_cell(board, release, most, theme),
                ))
                .child(design::cell(STATE, state(release, theme))),
        };
        rows = rows.child(
            design::pressed(row, ladder)
                .role(Role::Button)
                .aria_label(format!("Show {}", release.title()))
                .aria_toggled(match picked {
                    true => view::Toggled::True,
                    false => view::Toggled::False,
                })
                .focusable()
                .on_click(pressed),
        );
    }
    list.child(rows)
}

fn detail(
    view: &mut Releases,
    board: &Board,
    release: &Release,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Div {
    let marks = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(badge(release, ladder, theme))
        .child(state(release, theme));
    let mut head = section(theme).child(design::status_line(
        design::row_title(release.title().to_owned(), ladder, theme),
        Some(marks.into_any_element()),
        None,
        None,
        ladder,
        theme,
    ));
    match &release.post {
        Some(post) => {
            if !post.words.is_empty() {
                head = head.child(design::quiet(post.words.clone(), theme));
            }
            if let Some(link) = view.post_link(post) {
                head = head.child(design::link(
                    "open-post",
                    "Open the post in #release",
                    link,
                    ladder,
                    theme,
                ));
            }
        }
        None => {
            head = head.child(design::quiet("No #release post names it.", theme));
        }
    }
    let mut steps = section(theme).child(design::row_title("How it went live", ladder, theme));
    for step in &release.steps {
        steps = steps.child(design::fact(
            step.label.clone(),
            design::mono(step.at.clone()),
            ladder,
            theme,
        ));
    }
    let mut took = section(theme);
    match board.took(release) {
        Some(spent) => {
            let shared = model::shared_with(&board.releases, release);
            let caption = match (&release.job, shared) {
                (Some(job), 0) => format!(
                    "{job} · {}",
                    design::plural(spent.conversations, "conversation", "conversations")
                ),
                (Some(job), shared) => format!(
                    "{job} · shared with {}",
                    design::plural(shared, "other release", "other releases")
                ),
                (None, _) => String::new(),
            };
            let figures = vec![
                design::figure(
                    "took-total",
                    "Tokens",
                    model::tokens(spent.total()),
                    ladder,
                    theme,
                )
                .into_any_element(),
                design::figure("took-new", "New", model::tokens(spent.new), ladder, theme)
                    .note(format!("{} from cache", model::tokens(spent.cache)))
                    .into_any_element(),
            ];
            let total = spent.total().max(1) as f32;
            let mut track = design::share_track("took-agents", theme);
            let mut named = Vec::new();
            for (at, (agent, tokens)) in spent.agents.iter().enumerate() {
                let colour = design::shade(theme, at);
                track = track.child(design::share_part(*tokens as f32 / total).bg(colour));
                let name = view.who(*agent, cx);
                named.push((colour, format!("{name} · {}", model::tokens(*tokens))));
            }
            took = took
                .child(design::section_bar(
                    design::row_title("What it took", ladder, theme),
                    design::quiet(caption, theme),
                ))
                .child(design::figures(figures, ladder))
                .child(div().flex().child(track))
                .child(design::legend(&named, ladder, theme));
        }
        None => {
            took = took
                .child(design::row_title("What it took", ladder, theme))
                .child(design::quiet(
                    "No job room is known for it, so no tokens are counted.",
                    theme,
                ));
        }
    }
    let mut facts = section(theme).child(design::row_title("Details", ladder, theme));
    for (label, value) in &release.facts {
        facts = facts.child(design::fact(
            label.clone(),
            design::mono(value.clone()),
            ladder,
            theme,
        ));
    }
    div()
        .flex()
        .flex_col()
        .child(head)
        .child(steps)
        .child(took)
        .child(facts)
}

fn body(
    view: &mut Releases,
    board: &Board,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> AnyElement {
    let days = board.days();
    let picked = view.day(board);
    let main = div()
        .flex()
        .flex_col()
        .child(figures(view, board, &days, ladder, theme))
        .child(charts(view, &days, picked, ladder, theme, cx))
        .child(table(view, board, ladder, theme, cx))
        .child(
            div()
                .px(design::space::BLOCK)
                .py(design::space::LG)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child("Counted from what went live: program changes the network took in, app releases forge tagged and command line releases whose mirror passed. Each row's words are its #release post; its tokens are those of the job room that posted it and its reviews."),
        );
    let chosen = view.chosen(board).cloned();
    match ladder.touch {
        true => div()
            .id("releases-body")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(main)
            .into_any_element(),
        false => {
            let side = chosen.map(|release| {
                div()
                    .id("release-detail")
                    .w(design::widths::DETAIL)
                    .flex_none()
                    .h_full()
                    .overflow_y_scroll()
                    .border_l_1()
                    .border_color(theme.border)
                    .bg(theme.surface)
                    .child(detail(view, board, &release, ladder, theme, cx))
            });
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(
                    div()
                        .id("releases-body")
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_y_scroll()
                        .child(main),
                )
                .children(side)
                .into_any_element()
        }
    }
}

impl Render for Releases {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        let board = match &*self.board {
            Loadable::Ready(board) | Loadable::Reloading(board, _) => Some(board.clone()),
            _ => None,
        };
        let caption = |board: &Board| match board.releases.first() {
            Some(last) => format!("Last release {} ago", design::ago(board.now, last.time)),
            None => "Nothing went live in these days".to_owned(),
        };
        let opened = match (&board, touch && self.opened) {
            (Some(board), true) => self.chosen(board).cloned(),
            _ => None,
        };
        let page = match (&board, opened) {
            (Some(board), Some(release)) => design::page(
                "release-page",
                release.title().to_owned(),
                Nav::back(
                    1,
                    cx.listener(|view: &mut Releases, _: &ClickEvent, _, cx| view.back(cx)),
                ),
                ladder,
                &theme,
            )
            .caption(format!("{} · {}", release.kind.word(), release.live))
            .child(
                div()
                    .id("release-detail")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(detail(self, board, &release, ladder, &theme, cx)),
            ),
            (Some(board), None) => {
                design::page("releases-page", "Releases", Nav::Child, ladder, &theme)
                    .caption(caption(board))
                    .trailing(range_switch(self, ladder, &theme, cx))
                    .child(body(self, board, ladder, &theme, cx))
            }
            (None, _) => {
                let page = design::page("releases-page", "Releases", Nav::Child, ladder, &theme);
                match &*self.board {
                    Loadable::Failed(refusal) => {
                        let retry = cx
                            .listener(|view: &mut Releases, _: &ClickEvent, _, cx| view.reread(cx));
                        page.child(design::refused(
                            "releases",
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
            .id("releases")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(cx.listener(|view: &mut Releases, _: &BackEvent, _, cx| view.back(cx)))
            })
            .child(page)
    }
}
