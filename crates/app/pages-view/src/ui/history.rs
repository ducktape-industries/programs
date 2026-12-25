//! A page's history beside it: Freeze with its note, each version with its note and a toggle that
//! marks the blocks changed since it, and between them the runs, each opened to its blocks; only the
//! rows on screen are drawn.
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful, Textarea};

use pages_contract::{RunHead, RunState, Version};

use crate::history::{Line, Row, Viewed, difference};
use crate::{Cx, Kit, Pages, words};

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit, close: Option<AnyElement>) -> Stateful<Div> {
    let theme = k.theme;
    let head = design::title_bar(words::HISTORY, close, &k.ladder, &theme);
    let panel = div()
        .id("pages-history-panel")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head);
    if let Some(n) = view.open_page.history.viewing {
        return panel.child(version_page(view, n, cx, k));
    }
    let stays = (!k.ladder.narrow).then(|| freeze(view, cx, k));
    let kit = *k;
    let rows = view::list(
        "pages-history-rows",
        view.open_page.history.rows.list.clone(),
        cx.processor(move |view: &mut Pages, index: usize, _, cx| {
            let view = &*view;
            let rows = &view.open_page.history.rows;
            match rows.at(index) {
                Some(row) => drawn(view, row, rows.at(index + 1), cx, &kit),
                None => div().into_any_element(),
            }
        }),
    )
    .flex_1()
    .min_h(px(0.));
    panel.children(stays).child(
        div()
            .id("pages-history-list")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(rows),
    )
}

/// One row, and the room under it: a run opened and its blocks are one box, with none between.
fn drawn(view: &Pages, row: Row, next: Option<Row>, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let history = &view.open_page.history;
    let goes_on = matches!(next, Some(Row::Line(_)));
    let (key, row) = match row {
        Row::Top => {
            let freeze = k.ladder.narrow.then(|| freeze(view, cx, k));
            let top = div().id("pages-history-top").px(space::SM).pt(space::SM);
            return top
                .when(k.ladder.narrow, |top| top.pb(space::SM))
                .children(freeze)
                .into_any_element();
        }
        Row::Version(n) => {
            let version = history.versions().iter().find(|version| version.n == n);
            let row = version.map(|version| version_row(view, version, cx, k));
            (format!("pages-history-version-{n}"), row)
        }
        Row::Run(number) => {
            let run = history.runs().iter().find(|run| run.run == number);
            let row = run.map(|run| run_row(view, run, goes_on, cx, k));
            (format!("pages-history-run-{number}"), row)
        }
        Row::Line(at) => {
            let row = history.opened.as_ref().map(|opened| {
                let line = match opened.lines.rows().get(at) {
                    Some(line) => line_of(view, line, k),
                    None => line_to_come(&opened.lines, k),
                };
                opened_row(line, goes_on, k)
            });
            (format!("pages-history-line-{at}"), row)
        }
        Row::More => {
            let more = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.more_runs(cx));
            let further = view.open_page.history.further();
            let names = ("pages-history-more", "edits");
            let row = design::show_more(further, names, &k.ladder, &theme, more);
            let row = row.map(|row| row.px_0().into_any_element());
            ("pages-history-rows-more".to_owned(), row)
        }
        Row::Nothing => {
            let row = div()
                .p(space::SM)
                .text_color(theme.muted)
                .text_size(design::text::SECONDARY)
                .child(words::NO_HISTORY)
                .into_any_element();
            ("pages-history-nothing".to_owned(), Some(row))
        }
    };
    div()
        .id(ElementId::Name(key.into()))
        .px(space::SM)
        .when(!goes_on, |room| room.pb(space::SM))
        .children(row)
        .into_any_element()
}

/// A row of the run opened, in the run's box.
fn opened_row(row: AnyElement, goes_on: bool, k: &Kit) -> AnyElement {
    div()
        .bg(k.theme.surface)
        .px(space::SM)
        .pb(match goes_on {
            true => space::XS,
            false => space::SM,
        })
        .child(row)
        .into_any_element()
}

/// A line the run has and the side has not read: as tall as one read, or why it could not be.
fn line_to_come(lines: &Paged<Line, Pages>, k: &Kit) -> AnyElement {
    let read = lines.rows().len();
    lines.show(read..read + 1);
    let said = unread(lines.failed().or(lines.refused()), k);
    let blank = || div().text_size(design::text::SECONDARY).child("\u{a0}");
    said.unwrap_or_else(blank).into_any_element()
}

fn unread(refusal: Option<&Error>, k: &Kit) -> Option<Div> {
    refusal.map(|refusal| design::quiet(design::sentence(refusal), &k.theme).whitespace_normal())
}

fn freeze(view: &Pages, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let newest = view.open_page.history.versions().first();
    let next = newest.map_or(1, |version| version.n + 1);
    let send = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.freeze(cx));
    let changed = cx.listener(|view: &mut Pages, _: &view::wire::TextChange, _, cx| {
        view.open_page.focus.lets_go();
        cx.notify();
    });
    let field = Textarea::new(
        "pages-freeze-note",
        &view.open_page.history.note,
        words::FREEZE_NOTE,
    )
    .placeholder(words::FREEZE_NOTE)
    .on_change(changed);
    div()
        .p(space::BLOCK)
        .flex()
        .flex_col()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(design::field(field, &k.ladder, &theme))
        .child(
            div().flex().justify_end().child(
                design::button("pages-freeze", words::freeze(next), &k.ladder, &theme, send)
                    .small()
                    .busy(view.is_freezing()),
            ),
        )
}

fn version_row(view: &Pages, version: &Version, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let n = version.n;
    let on = view.open_page.history.since == Some(n);
    let compare =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.compare_with(n, cx));
    let shows =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.view_version(Some(n), cx));
    div()
        .id(ElementId::Name(format!("pages-version-{n}").into()))
        .p(space::SM)
        .flex()
        .flex_col()
        .gap(space::XXS)
        .border_t_1()
        .border_color(theme.accent)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(space::SM)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(words::version(n)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(theme.muted)
                        .map(|who| match k.ladder.narrow {
                            true => who.flex_basis(rem(96.)),
                            false => who.truncate(),
                        })
                        .child(view.name_of(version.by)),
                )
                .child(
                    design::button(
                        ElementId::Name(format!("pages-version-{n}-view").into()),
                        words::VIEW,
                        &k.ladder,
                        &theme,
                        shows,
                    )
                    .named(words::view_version(n))
                    .small(),
                )
                .child(
                    design::button(
                        ElementId::Name(format!("pages-version-{n}-since").into()),
                        words::SINCE,
                        &k.ladder,
                        &theme,
                        compare,
                    )
                    .named(words::since_version(n))
                    .small()
                    .selected(on),
                ),
        )
        .when(!version.note.is_empty(), |row| {
            row.child(div().whitespace_normal().child(version.note.clone()))
        })
        .children(unread(
            (view.open_page.history.compared.failed()).filter(|_| on),
            k,
        ))
        .into_any_element()
}

fn version_page(view: &Pages, n: u64, cx: Cx, k: &Kit) -> Stateful<Div> {
    let kit = *k;
    let lines = view::list(
        "pages-version-lines",
        view.open_page.history.viewed_lines.clone(),
        cx.processor(move |view: &mut Pages, index: usize, _, cx| {
            let view = &*view;
            let viewed = view.open_page.history.viewed.ready();
            match index.checked_sub(1) {
                None => version_head(view, n, viewed, cx, &kit),
                Some(at) => version_line(at, viewed),
            }
        }),
    )
    .flex_1()
    .min_h(px(0.));
    div()
        .id("pages-version-page")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(lines)
}

fn version_head(view: &Pages, n: u64, viewed: Option<&Viewed>, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.view_version(None, cx));
    let title = viewed
        .map(|viewed| viewed.title.clone())
        .unwrap_or_default();
    div()
        .id("pages-version-head")
        .p(space::BLOCK)
        .pb(space::SM)
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(words::version(n)),
                )
                .child(
                    design::button("pages-version-back", words::BACK, &k.ladder, &theme, back)
                        .small(),
                ),
        )
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .children(unread(view.open_page.history.viewed.failed(), k))
        .into_any_element()
}

fn version_line(at: usize, viewed: Option<&Viewed>) -> AnyElement {
    let line = viewed.and_then(|viewed| viewed.lines.get(at));
    let (depth, text) = line.cloned().unwrap_or_default();
    div()
        .id(ElementId::Name(format!("pages-version-line-{at}").into()))
        .px(space::BLOCK)
        .pb(space::SM)
        .child(
            div()
                .pl(rem(16. * depth as f64))
                .whitespace_normal()
                .child(text),
        )
        .into_any_element()
}

fn block_label(view: &Pages, run: &RunHead) -> String {
    let nodes = view.doc.as_ref().map(|doc| doc.sync.heard.nodes());
    let first = nodes
        .zip(run.first)
        .and_then(|(nodes, block)| nodes.get(&block));
    let text = first.map(|node| node.text.clone());
    let text = text.filter(|text| !text.trim().is_empty());
    let blocks = words::blocks(run.blocks as usize);
    match (text, run.blocks) {
        (Some(text), 1) => text,
        (Some(text), _) => format!("{text} · {blocks}"),
        (None, _) => blocks,
    }
}

fn run_row(view: &Pages, run: &RunHead, goes_on: bool, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let number = run.run;
    let open = view.open_page.history.opened_run() == Some(number);
    let unseen = view.open_page.history.unseen.contains(&number);
    let expand =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.expand(number, cx));
    let who = view.name_of(run.by);
    let wearer = view.faces().of(run.by);
    let editing = run.state == RunState::Open;
    div()
        .id(ElementId::Name(format!("pages-run-{number}").into()))
        .p(space::SM)
        .when(goes_on, |row| row.pb(space::XS))
        .when(open, |row| row.bg(theme.surface))
        .child(
            div()
                .id(ElementId::Name(format!("pages-run-{number}-open").into()))
                .flex()
                .when(k.ladder.narrow, |row| row.flex_wrap())
                .items_center()
                .gap(space::SM)
                .cursor_pointer()
                .on_click(expand)
                .role(Role::Button)
                .focusable()
                .aria_label(words::open_run(&who, &block_label(view, run)))
                .aria_expanded(open)
                .child(design::face(wearer, k.ladder.avatar, &theme))
                .child(
                    design::beside(div())
                        .flex()
                        .flex_col()
                        .child(div().font_weight(FontWeight::MEDIUM).child(who))
                        .child(
                            design::one_line(div(), &k.ladder)
                                .text_color(theme.muted)
                                .text_size(design::text::SECONDARY)
                                .child(block_label(view, run)),
                        ),
                )
                .when(unseen, |row| {
                    row.child(design::badge(
                        ElementId::Name(format!("pages-run-{number}-new").into()),
                        words::NEW,
                        &k.ladder,
                        theme.accent,
                        theme.accent_soft,
                    ))
                })
                .when(editing, |row| {
                    row.child(design::badge(
                        ElementId::Name(format!("pages-run-{number}-editing").into()),
                        words::EDITING,
                        &k.ladder,
                        theme.warning,
                        theme.warning_soft,
                    ))
                }),
        )
        .into_any_element()
}

fn line_of(view: &Pages, line: &Line, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let before = line.before.clone().unwrap_or_default();
    let stands = view.doc.as_ref().map(|doc| &doc.sync.heard);
    let after = stands.and_then(|now| line.after(now));
    let gone = after.is_none();
    let after = after.unwrap_or_default();
    let (kept, cut, added, rest) = difference(&before, &after);
    div()
        .id(ElementId::Name(
            format!("pages-run-line-{}", line.block).into(),
        ))
        .pl(space::SM)
        .border_l_2()
        .border_color(theme.border)
        .whitespace_normal()
        .flex()
        .flex_wrap()
        .text_size(design::text::SECONDARY)
        .when(line.before.is_none(), |row| {
            row.child(
                div()
                    .text_color(theme.muted)
                    .pr(space::XS)
                    .child(words::ADDED),
            )
        })
        .when(gone, |row| {
            row.child(
                div()
                    .text_color(theme.muted)
                    .pr(space::XS)
                    .child(words::REMOVED),
            )
        })
        .child(div().text_color(theme.muted).child(kept.to_owned()))
        .child(
            div()
                .line_through()
                .text_color(theme.warning)
                .child(cut.to_owned()),
        )
        .child(div().bg(theme.accent_soft).child(added.to_owned()))
        .child(div().text_color(theme.muted).child(rest.to_owned()))
        .into_any_element()
}
