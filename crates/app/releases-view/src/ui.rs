//! How releases read on screen: the figures, a chart of releases and one of tokens per day, the
//! picked day's releases as a table and the picked release beside it (desktop); on a phone the same
//! parts stacked, a release opening as its own page.
use view::design::{Ladder, Nav, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Hsla, Stateful};

use crate::model::{self, Day, Kind, Release, Took};
use crate::{Board, Range, Releases};

const PLOT: f32 = 120.;

fn grown(element: Div, weight: f32) -> Div {
    let mut element = element.min_w(px(0.)).h_full();
    element.style().flex_grow = Some(weight);
    element.style().flex_shrink = Some(1.);
    element.style().flex_basis = Some(px(0.).into());
    element
}

fn shares(parts: impl IntoIterator<Item = (Hsla, f32)>, height: f32, empty: Hsla) -> Div {
    let mut bar = div().flex().w_full().h(px(height)).bg(empty);
    let mut rest = 1.;
    for (colour, share) in parts {
        let share = share.clamp(0., rest);
        rest -= share;
        bar = bar.child(grown(div(), share).bg(colour));
    }
    bar.child(grown(div(), rest))
}

fn kind_colour(kind: Kind, theme: &Theme) -> Hsla {
    match kind {
        Kind::Program => theme.foreground,
        Kind::App => theme.agent,
        Kind::CommandLine => theme.success,
    }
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
    let mut row = div()
        .flex()
        .flex_wrap()
        .gap(design::space::LG)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border);
    for part in parts {
        let cell = div().flex_1().min_w(design::rem(140.)).child(part);
        row = row.child(match ladder.touch {
            true => cell,
            false => cell
                .pl(design::space::LG)
                .border_l_1()
                .border_color(theme.border),
        });
    }
    row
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

type Column = (u64, Vec<(Hsla, f64)>, String);

struct Plot {
    id: &'static str,
    title: &'static str,
    now: String,
    legend: Vec<(Hsla, &'static str)>,
    columns: Vec<Column>,
}

fn chart(
    plot: Plot,
    picked: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Div {
    let most = plot
        .columns
        .iter()
        .map(|(_, parts, _)| parts.iter().map(|(_, value)| value).sum::<f64>())
        .fold(0., f64::max);
    let scale = match most > 0. {
        true => PLOT as f64 / most,
        false => 0.,
    };
    let mut columns = div()
        .flex()
        .items_end()
        .gap(px(2.))
        .h(px(PLOT))
        .border_b_1()
        .border_color(theme.border_strong);
    for (day, parts, words) in &plot.columns {
        let day = *day;
        let mut column = div()
            .id(SharedString::from(format!("{}-{day}", plot.id)))
            .flex()
            .flex_col()
            .justify_end()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(format!("{}: {words}", day_words(day)))
            .focusable()
            .on_click(
                cx.listener(move |view: &mut Releases, _: &ClickEvent, _, cx| {
                    view.pick_day(day, cx)
                }),
            );
        if day != picked {
            column = column.opacity(0.45);
        }
        for (colour, value) in parts.iter().rev() {
            let height = (value * scale) as f32;
            if height > 0. {
                column = column.child(div().h(px(height)).bg(*colour));
            }
        }
        columns = columns.child(column);
    }
    let first = plot.columns.first().map_or(0, |(day, _, _)| *day);
    let last = plot.columns.last().map_or(0, |(day, _, _)| *day);
    let axis = div()
        .flex()
        .justify_between()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(day_words(first))
        .child(day_words(last));
    let mut legend = div().flex().flex_wrap().gap(design::space::MD);
    for (colour, label) in &plot.legend {
        legend = legend.child(
            div()
                .flex()
                .items_center()
                .gap(design::space::XS)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(div().size(px(8.)).bg(*colour))
                .child(*label),
        );
    }
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(design::rem(240.))
        .gap(design::space::SM)
        .child(
            div()
                .flex()
                .justify_between()
                .items_baseline()
                .child(design::row_title(plot.title, ladder, theme))
                .child(design::quiet(
                    format!("{} · {}", day_words(picked), plot.now),
                    theme,
                )),
        )
        .child(columns)
        .child(axis)
        .child(legend)
}

fn charts(
    days: &[Day],
    picked: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Div {
    let on = days
        .iter()
        .find(|day| day.day == picked)
        .cloned()
        .unwrap_or_default();
    let releases = Plot {
        id: "releases-day",
        title: "Releases per day",
        now: design::grouped(on.count()),
        legend: Kind::ALL
            .iter()
            .map(|kind| (kind_colour(*kind, theme), kind.word()))
            .chain([(theme.danger, "Rolled back")])
            .collect(),
        columns: days
            .iter()
            .map(|day| {
                let mut parts: Vec<(Hsla, f64)> = Kind::ALL
                    .iter()
                    .zip(day.kinds)
                    .map(|(kind, count)| (kind_colour(*kind, theme), count as f64))
                    .collect();
                if let Some(program) = parts.first_mut() {
                    program.1 -= day.rolled_back as f64;
                }
                parts.push((theme.danger, day.rolled_back as f64));
                (
                    day.day,
                    parts,
                    design::plural(day.count(), "release", "releases"),
                )
            })
            .collect(),
    };
    let tokens = Plot {
        id: "tokens-day",
        title: "Tokens per day",
        now: model::tokens(on.tokens()),
        legend: vec![
            (theme.foreground, "New (in, out, cache writes)"),
            (theme.border_strong, "Read from cache"),
        ],
        columns: days
            .iter()
            .map(|day| {
                let parts = vec![
                    (theme.foreground, day.new as f64),
                    (theme.border_strong, day.cache as f64),
                ];
                (
                    day.day,
                    parts,
                    format!("{} tokens", model::tokens(day.tokens())),
                )
            })
            .collect(),
    };
    div()
        .flex()
        .flex_wrap()
        .gap(design::space::XL)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(chart(releases, picked, ladder, theme, cx))
        .child(chart(tokens, picked, ladder, theme, cx))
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
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .items_end()
        .child(match board.took(release) {
            Some(_) => model::tokens(total),
            None => "—".to_owned(),
        })
        .child(shares([(theme.foreground, share)], 3., theme.border))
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
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(design::space::MD)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(
            div()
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
                )),
        )
        .child(kind_filter(view, board, ladder, theme, cx));
    let mut list = div().flex().flex_col().child(head);
    if !ladder.touch {
        list = list.child(
            div()
                .flex()
                .gap(design::space::MD)
                .px(design::space::BLOCK)
                .py(design::space::XS)
                .border_b_1()
                .border_color(theme.border_strong)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(div().w(design::rem(56.)).child("Time"))
                .child(div().flex_1().child("What went live"))
                .child(div().w(design::rem(96.)).child("Kind"))
                .child(div().w(design::rem(160.)).child("Live at"))
                .child(
                    div()
                        .w(design::rem(80.))
                        .flex()
                        .justify_end()
                        .child("Tokens"),
                )
                .child(div().w(design::rem(96.)).child("State")),
        );
    }
    if shown.is_empty() {
        return list.child(
            div()
                .px(design::space::BLOCK)
                .py(design::space::LG)
                .child(design::quiet("Nothing went live this day.", theme)),
        );
    }
    for release in shown {
        let key = release.key.clone();
        let picked = chosen.as_ref() == Some(&release.key);
        let pressed = cx
            .listener(move |view: &mut Releases, _: &ClickEvent, _, cx| view.pick(key.clone(), cx));
        let mut row = design::row(format!("row-{}", release.key), ladder, theme)
            .flex_none()
            .gap(design::space::MD);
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
                .child(
                    div()
                        .w(design::rem(64.))
                        .child(tokens_cell(board, release, most, theme)),
                ),
            false => row
                .child(
                    div()
                        .w(design::rem(56.))
                        .text_color(theme.muted)
                        .child(design::mono(design::clock(release.time))),
                )
                .child(div().flex_1().min_w(px(0.)).child(design::row_title(
                    release.title().to_owned(),
                    ladder,
                    theme,
                )))
                .child(
                    div()
                        .w(design::rem(96.))
                        .child(badge(release, ladder, theme)),
                )
                .child(
                    div()
                        .w(design::rem(160.))
                        .child(design::mono(release.live.clone())),
                )
                .child(
                    div()
                        .w(design::rem(80.))
                        .child(tokens_cell(board, release, most, theme)),
                )
                .child(div().w(design::rem(96.)).child(state(release, theme))),
        };
        list = list.child(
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
    list
}

fn section(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
}

fn detail(
    view: &mut Releases,
    board: &Board,
    release: &Release,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Releases>,
) -> Div {
    let mut head = section(theme)
        .child(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(badge(release, ladder, theme))
                .child(state(release, theme)),
        )
        .child(
            div()
                .text_type(ladder.title)
                .font_weight(FontWeight::MEDIUM)
                .child(release.title().to_owned()),
        );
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
        steps = steps.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(design::space::SM)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(design::space::SM)
                        .child(div().size(px(8.)).bg(theme.success))
                        .child(step.label.clone()),
                )
                .child(
                    div()
                        .text_color(theme.muted)
                        .child(design::mono(step.at.clone())),
                ),
        );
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
            took = took
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(design::row_title("What it took", ladder, theme))
                        .child(design::quiet(caption, theme)),
                )
                .child(
                    div()
                        .flex()
                        .gap(design::space::XL)
                        .child(design::figure(
                            "took-total",
                            "Tokens",
                            model::tokens(spent.total()),
                            ladder,
                            theme,
                        ))
                        .child(
                            design::figure(
                                "took-new",
                                "New",
                                model::tokens(spent.new),
                                ladder,
                                theme,
                            )
                            .note(format!("{} from cache", model::tokens(spent.cache))),
                        ),
                );
            let shades = [
                theme.foreground,
                theme.agent,
                theme.success,
                theme.warning,
                theme.muted,
            ];
            let total = spent.total().max(1) as f32;
            let mut parts = Vec::new();
            let mut legend = div().flex().flex_wrap().gap(design::space::MD);
            for (at, (agent, tokens)) in spent.agents.iter().enumerate() {
                let colour = shades[at.min(shades.len() - 1)];
                parts.push((colour, *tokens as f32 / total));
                let name = view.who(*agent, cx);
                legend = legend.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(design::space::XS)
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                        .child(div().size(px(8.)).bg(colour))
                        .child(format!("{name} · {}", model::tokens(*tokens))),
                );
            }
            took = took.child(shares(parts, 8., theme.border)).child(legend);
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
        facts = facts.child(
            div()
                .flex()
                .justify_between()
                .gap(design::space::MD)
                .child(div().text_color(theme.muted).child(label.clone()))
                .child(design::mono(value.clone())),
        );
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
        .child(charts(&days, picked, ladder, theme, cx))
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
                    .w(design::rem(380.))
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
