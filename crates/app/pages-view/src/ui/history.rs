//! A page's history beside it: Freeze with its note, each version with its note and a toggle that
//! marks the blocks changed since it, and between them the runs, each opened to its blocks.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Textarea};

use pages::{Run, RunState, Version};

use crate::history::{Line, difference, lines, version_lines};
use crate::{Cx, Kit, Pages, words};

enum Item<'a> {
    Version(&'a Version),
    Run(&'a Run),
}

fn ordered<'a>(versions: &'a [Version], runs: &'a [Run]) -> Vec<Item<'a>> {
    let mut items: Vec<((u64, u8, u64), Item<'a>)> = versions
        .iter()
        .map(|version| ((version.seq, 1, version.n), Item::Version(version)))
        .chain(
            runs.iter()
                .map(|run| ((run.to_seq, 0, run.run), Item::Run(run))),
        )
        .collect();
    items.sort_by_key(|(key, _)| std::cmp::Reverse(*key));
    items.into_iter().map(|(_, item)| item).collect()
}

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_history(cx));
    let head = div()
        .px(space::BLOCK)
        .py(space::MD)
        .flex()
        .items_center()
        .gap(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .child(words::HISTORY),
        )
        .when(!k.ladder.touch, |head| {
            head.child(design::icon_button(
                "pages-history-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &theme,
                close,
            ))
        });
    if let Some(n) = view.history.viewing {
        return div()
            .id("pages-history")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(version_page(view, n, cx, k));
    }
    if view.history.section.is_some() {
        return div()
            .id("pages-history")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(section_changes(view, cx, k));
    }
    let versions = view.history.versions.ready().cloned().unwrap_or_default();
    let runs = view.history.runs.ready().cloned().unwrap_or_default();
    let next = versions.first().map_or(1, |version| version.n + 1);
    let items = ordered(&versions, &runs);
    let empty = items.is_empty();
    let more = view.history.more.is_some().then(|| {
        let more = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.more_runs(cx));
        design::button("pages-history-more", words::MORE, &k.ladder, &theme, more).small()
    });
    div()
        .id("pages-history")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .child(freeze(view, next, cx, k))
        .child(
            div()
                .id("pages-history-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(space::MD)
                .flex()
                .flex_col()
                .gap(space::SM)
                .children(items.into_iter().map(|item| match item {
                    Item::Version(version) => version_row(view, version, cx, k),
                    Item::Run(run) => run_row(view, run, cx, k),
                }))
                .when(empty, |list| {
                    list.child(
                        div()
                            .text_color(theme.muted)
                            .text_size(design::text::SECONDARY)
                            .child(words::NO_HISTORY),
                    )
                })
                .children(more),
        )
}

fn section_changes(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let whole = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.whole_history(cx));
    let runs = view.history.listed();
    let none = view
        .history
        .changes
        .ready()
        .is_some_and(|runs| runs.is_empty());
    let muted = |said: &'static str| {
        div()
            .text_color(theme.muted)
            .text_size(design::text::SECONDARY)
            .child(said)
    };
    div()
        .id("pages-section-changes")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(space::MD)
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(muted(words::CHANGED_HERE).flex_1().min_w_0())
                .child(
                    design::button(
                        "pages-section-all",
                        words::ALL_HISTORY,
                        &k.ladder,
                        &theme,
                        whole,
                    )
                    .small(),
                ),
        )
        .children(runs.iter().map(|run| run_row(view, run, cx, k)))
        .when(none, |list| list.child(muted(words::NOTHING_CHANGED_HERE)))
}

fn freeze(view: &Pages, next: u64, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let send = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.freeze(cx));
    let field = Textarea::new("pages-freeze-note", &view.history.note, words::FREEZE_NOTE)
        .placeholder(words::FREEZE_NOTE);
    div()
        .p(space::MD)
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
                    .busy(view.history.freezing),
            ),
        )
}

fn name(view: &Pages, account: u64) -> String {
    view.names
        .get(&account)
        .cloned()
        .unwrap_or_else(|| account.to_string())
}

fn version_row(view: &Pages, version: &Version, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let n = version.n;
    let on = view.history.since == Some(n);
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
                        .truncate()
                        .child(name(view, version.by)),
                )
                .child(
                    design::button(
                        ElementId::Name(format!("pages-version-{n}-view").into()),
                        words::VIEW,
                        &k.ladder,
                        &theme,
                        shows,
                    )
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
                    .small()
                    .selected(on),
                ),
        )
        .when(!version.note.is_empty(), |row| {
            row.child(div().whitespace_normal().child(version.note.clone()))
        })
        .into_any_element()
}

fn version_page(view: &Pages, n: u64, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.view_version(None, cx));
    let (title, lines) = match view.history.viewed.ready() {
        Some(blocks) => version_lines(blocks, &view.history.shapes),
        None => (String::new(), Vec::new()),
    };
    div()
        .id("pages-version-page")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(space::MD)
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
        .children(lines.into_iter().enumerate().map(|(at, (depth, text))| {
            div()
                .id(ElementId::Name(format!("pages-version-line-{at}").into()))
                .pl(design::rem(16. * depth as f64))
                .whitespace_normal()
                .child(text)
        }))
}

fn block_label(view: &Pages, run: &Run) -> String {
    let first = run.blocks.first().map(|(block, ..)| *block);
    let text = first
        .and_then(|block| {
            view.doc
                .as_ref()?
                .sync
                .heard
                .nodes
                .get(&block)
                .map(|node| node.text.clone())
        })
        .filter(|text| !text.trim().is_empty());
    match (text, run.blocks.len()) {
        (Some(text), 1) => text,
        (Some(text), count) => format!("{text} · {}", words::blocks(count)),
        (None, count) => words::blocks(count),
    }
}

fn run_row(view: &Pages, run: &Run, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let number = run.run;
    let open = view.history.expanded == Some(number);
    let unseen = view.history.unseen.contains(&number);
    let expand =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.expand(number, cx));
    let who = name(view, run.by);
    let editing = run.state == RunState::Open;
    let shown = match (open, &view.doc) {
        (true, Some(doc)) => lines(run, &view.history.shapes, &doc.sync.heard),
        _ => Vec::new(),
    };
    div()
        .id(ElementId::Name(format!("pages-run-{number}").into()))
        .p(space::SM)
        .flex()
        .flex_col()
        .gap(space::XS)
        .rounded_md()
        .when(open, |row| row.bg(theme.surface))
        .child(
            div()
                .id(ElementId::Name(format!("pages-run-{number}-open").into()))
                .flex()
                .items_center()
                .gap(space::SM)
                .cursor_pointer()
                .on_click(expand)
                .aria_label(words::OPEN_RUN)
                .child(design::avatar(&who, k.ladder.avatar, &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(FontWeight::MEDIUM).child(who))
                        .child(
                            div()
                                .text_color(theme.muted)
                                .text_size(design::text::SECONDARY)
                                .truncate()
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
        .children(shown.iter().map(|line| line_of(line, k)))
        .into_any_element()
}

fn line_of(line: &Line, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let before = line.before.clone().unwrap_or_default();
    let after = line.after.clone().unwrap_or_default();
    let (kept, cut, added, rest) = difference(&before, &after);
    let gone = line.after.is_none();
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
