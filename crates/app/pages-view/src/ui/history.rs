//! A page's history beside it: Freeze with its note, each version with its note and a toggle that
//! marks the blocks changed since it, and between them the runs, each opened to its blocks.
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Textarea};

use pages_contract::{Run, RunState, Version};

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

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit, close: Option<AnyElement>) -> Stateful<Div> {
    let theme = k.theme;
    let head = design::title_bar(words::HISTORY, close, &k.ladder, &theme);
    if let Some(n) = view.open_page.history.viewing {
        return div()
            .id("pages-history-panel")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(version_page(view, n, cx, k));
    }
    let versions = view.history_versions();
    let runs = view.history_runs();
    let next = versions.first().map_or(1, |version| version.n + 1);
    let items = ordered(&versions, &runs);
    let empty = items.is_empty();
    let more = view.more_history().then(|| {
        let more = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.more_runs(cx));
        design::button("pages-history-more", words::MORE, &k.ladder, &theme, more).small()
    });
    let freeze = freeze(view, next, cx, k);
    let (stays, goes_along) = match k.ladder.narrow {
        true => (None, Some(freeze)),
        false => (Some(freeze), None),
    };
    div()
        .id("pages-history-panel")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .children(stays)
        .child(
            div()
                .id("pages-history-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(goes_along)
                .p(space::SM)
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
                            .p(space::SM)
                            .text_color(theme.muted)
                            .text_size(design::text::SECONDARY)
                            .child(words::NO_HISTORY),
                    )
                })
                .children(more),
        )
}

fn unread(refusal: Option<&Error>, k: &Kit) -> Option<Div> {
    refusal.map(|refusal| design::quiet(design::sentence(refusal), &k.theme).whitespace_normal())
}

fn freeze(view: &Pages, next: u64, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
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
            (view.open_page.history.frozen.failed()).filter(|_| on),
            k,
        ))
        .into_any_element()
}

fn version_page(view: &Pages, n: u64, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.view_version(None, cx));
    let (title, lines) = match view.open_page.history.viewed.ready() {
        Some(blocks) => version_lines(blocks, &view.open_page.history.shapes),
        None => (String::new(), Vec::new()),
    };
    div()
        .id("pages-version-page")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(space::BLOCK)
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
        .children(lines.into_iter().enumerate().map(|(at, (depth, text))| {
            div()
                .id(ElementId::Name(format!("pages-version-line-{at}").into()))
                .pl(rem(16. * depth as f64))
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
    let open = view.open_page.history.expanded == Some(number);
    let unseen = view.open_page.history.unseen.contains(&number);
    let expand =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.expand(number, cx));
    let who = view.name_of(run.by);
    let wearer = view.faces().of(run.by);
    let editing = run.state == RunState::Open;
    let refusal = (view.open_page.history.run_unread.as_ref()).filter(|_| open);
    let is_told = open & refusal.is_none();
    let shown = match (is_told, &view.doc) {
        (true, Some(doc)) => lines(run, &view.open_page.history.shapes, &doc.sync.heard),
        _ => Vec::new(),
    };
    div()
        .id(ElementId::Name(format!("pages-run-{number}").into()))
        .p(space::SM)
        .flex()
        .flex_col()
        .gap(space::XS)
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
        .children(unread(refusal, k))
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
