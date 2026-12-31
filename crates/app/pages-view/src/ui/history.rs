//! A page's history beside it: Freeze with its note, each version with its note and a toggle that
//! marks the blocks changed since it, and between them the runs, each opened to its blocks; only the
//! rows on screen are drawn.
use view::design::{self, rem, space};
use view::prelude::*;
use view::{
    Div, FontWeight, HighlightStyle, Paged, Stateful, StrikethroughStyle, StyledText, Textarea,
};

use pages_contract::{RunHead, Version};

use crate::edit::leads_to;
use crate::history::{Line, Row, difference};
use crate::{Cx, Kit, Pages, words};

const DRAWN_AS: &str = "pages-read-block";

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit, close: Option<AnyElement>) -> Stateful<Div> {
    let theme = k.theme;
    let head =
        (!view.in_a_card).then(|| design::title_bar(words::HISTORY, close, &k.ladder, &theme));
    let panel = div()
        .id("pages-history-panel")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .children(head);
    if let Some(n) = view.open_page.history.viewing_read() {
        return panel.child(version_page(view, n, cx, k));
    }
    let stays = (!k.ladder.narrow & may_freeze(view)).then(|| freeze(view, cx, k));
    let kit = *k;
    let rows = view::list(
        "pages-history-rows",
        view.open_page.history.rows.list.clone(),
        cx.processor(move |view: &mut Pages, index: usize, _, cx| {
            let view = &*view;
            let rows = &view.open_page.history.rows;
            match rows.at(index) {
                Some(row) => drawn(view, *row, rows.at(index + 1).copied(), cx, &kit),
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
            let freeze = (k.ladder.narrow & may_freeze(view)).then(|| freeze(view, cx, k));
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
                    Some(line) => line_of(view, line, cx, k),
                    None => line_to_come(&opened.lines, k),
                };
                opened_row(line, goes_on, k)
            });
            (format!("pages-history-line-{at}"), row)
        }
        Row::More => {
            let more = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.more_runs(cx));
            let further = view.open_page.history.further();
            let names = ("pages-history-more", say!(edits));
            let row = design::show_more(further, names, &k.ladder, &theme, more);
            let row = row.map(|row| row.px_0().into_any_element());
            ("pages-history-rows-more".to_owned(), row)
        }
        Row::Nothing => {
            let row = div()
                .p(space::SM)
                .text_color(theme.muted)
                .text_type(design::text::SECONDARY)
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
    let blank = || div().text_type(design::text::SECONDARY).child("\u{a0}");
    said.unwrap_or_else(blank).into_any_element()
}

fn unread(refusal: Option<&Error>, k: &Kit) -> Option<Div> {
    refusal.map(|refusal| design::quiet(design::sentence(refusal), &k.theme).whitespace_normal())
}

fn may_freeze(view: &Pages) -> bool {
    !view.in_a_card & !view.only_reads()
}

fn freeze(view: &Pages, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let next = view.open_page.history.next_version();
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
    let history = &view.open_page.history;
    let on = history.since == Some(n);
    let opens = history.viewing == Some(n);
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
                        say!(view),
                        &k.ladder,
                        &theme,
                        shows,
                    )
                    .named(words::view_version(n))
                    .small()
                    .busy(opens & history.viewed.is_loading()),
                )
                .child(
                    design::button(
                        ElementId::Name(format!("pages-version-{n}-since").into()),
                        say!(changes_since),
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
        .children(unread(history.viewed.failed().filter(|_| opens), k))
        .children(on.then(|| compared(view, version, k)).flatten())
        .into_any_element()
}

/// What comparing with `version` found, where the page's own marks may be out of sight or none.
fn compared(view: &Pages, version: &Version, k: &Kit) -> Option<AnyElement> {
    let history = &view.open_page.history;
    if let Some(refusal) = history.compared.failed() {
        return unread(Some(refusal), k).map(Div::into_any_element);
    }
    let id = ElementId::Name(format!("pages-version-{}-compared", version.n).into());
    let is_edited = history.may_be_edited_since(version);
    let Some((changed, is_edited)) = history.compared.ready().zip(is_edited) else {
        let reading = design::reading(id, words::reading_since(version.n), &k.theme);
        return Some(reading.into_any_element());
    };
    let said = words::found_since(version.n, changed.len(), is_edited);
    let said = design::quiet(said, &k.theme).id(id);
    let said = said.whitespace_normal().role(Role::Status);
    Some(
        said.aria_live(view::accesskit::Live::Polite)
            .into_any_element(),
    )
}

fn version_page(view: &Pages, n: u64, cx: Cx, k: &Kit) -> Stateful<Div> {
    let kit = *k;
    let lines = view::list(
        "pages-version-lines",
        view.open_page.history.viewed_lines.clone(),
        cx.processor(move |view: &mut Pages, index: usize, _, cx| {
            let view = &*view;
            match index.checked_sub(1) {
                None => version_head(view, n, cx, &kit),
                Some(at) => version_block(view, n, at, cx, &kit),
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

fn version_head(view: &Pages, n: u64, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.view_version(None, cx));
    let viewed = view.open_page.history.viewed.ready();
    let title = viewed.filter(|_| !view.in_a_card);
    let title = title.map(|viewed| words::shown_title(&viewed.title));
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
        .children(title.map(|title| div().font_weight(FontWeight::SEMIBOLD).child(title)))
        .into_any_element()
}

fn version_block(view: &Pages, n: u64, at: usize, cx: Cx, k: &Kit) -> AnyElement {
    let viewed = view.open_page.history.viewed.ready();
    let block = viewed.and_then(|viewed| viewed.blocks.get(at));
    let page = view.shown_page().unwrap_or_default();
    let document = format!("pages-{page}-version-{n}");
    let drawn = block.map(|block| to_read(view, (document, at), block, cx, k));
    div()
        .id(ElementId::Name(format!("pages-version-line-{at}").into()))
        .px(space::BLOCK)
        .pb(space::SM)
        .children(drawn)
        .into_any_element()
}

/// A block at `at` in a document that is read and not written in, as a version's and a card's are.
pub(crate) fn to_read(
    view: &Pages,
    (document, at): (String, usize),
    block: &markdown::Block,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let named = |link: &str| Some(view.labels.shown(link));
    let block = markdown::labels::labelled(std::slice::from_ref(block), &named);
    let on_link = opens_links(view, cx);
    let mut fence = (view.fences).in_document(document, DRAWN_AS, &k.ladder, &k.theme, cx);
    let key = format!("{DRAWN_AS}-{at}");
    let drawn = block.iter().map(|block| match k.ladder.touch {
        true => markdown::phone::block(&key, block, &on_link, &mut fence, &k.ladder, &k.theme),
        false => markdown::desktop::block(&key, block, &k.theme, &on_link, &mut fence),
    });
    let drawn: Vec<AnyElement> = drawn.collect();
    div().w_full().children(drawn).into_any_element()
}

fn opens_links(view: &Pages, cx: Cx) -> markdown::OnLink {
    let press = cx.listener(|view: &mut Pages, link: &String, _, cx| view.follow(link.clone(), cx));
    let chain = view.chain.clone();
    let files = view.files.program().map(str::to_owned);
    markdown::OnLink::new(press).leading(move |link| Some(leads_to(&chain, files.as_deref(), link)))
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
    let opener = div().id(ElementId::Name(format!("pages-run-{number}-open").into()));
    div()
        .id(ElementId::Name(format!("pages-run-{number}").into()))
        .p(space::SM)
        .when(goes_on, |row| row.pb(space::XS))
        .when(open, |row| row.bg(theme.surface))
        .child(
            design::pressed_row(opener, &k.ladder)
                .flex()
                .when(k.ladder.narrow, |row| row.flex_wrap())
                .items_center()
                .gap(space::SM)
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
                                .text_type(design::text::SECONDARY)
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
                .child(design::fold_mark(open, k.ladder.icon_row).text_color(theme.faint)),
        )
        .into_any_element()
}

fn line_of(view: &Pages, line: &Line, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let stands = view.doc.as_ref().map(|doc| &doc.sync.heard);
    let after = stands.and_then(|now| line.after(now));
    let [before, now] = words::changed(line.before.as_ref(), after.as_ref());
    let (kept, cut, added, rest) = difference(&before, &now);
    let happened = match (line.before.is_none(), after.is_none()) {
        (true, true) => words::ADDED_AND_REMOVED.said(),
        (true, false) => words::ADDED.said(),
        (false, true) => words::REMOVED.said(),
        (false, false) => "",
    };
    let gap = match happened.is_empty() | (before.is_empty() & now.is_empty()) {
        true => "",
        false => " ",
    };
    let gone = HighlightStyle {
        color: Some(theme.warning),
        strikethrough: Some(StrikethroughStyle {
            thickness: px(1.),
            color: None,
        }),
        ..HighlightStyle::default()
    };
    let new = HighlightStyle {
        color: Some(theme.foreground),
        background_color: Some(theme.accent_soft),
        ..HighlightStyle::default()
    };
    let from = happened.len() + gap.len() + kept.len();
    let between = from + cut.len();
    let looks = [(from..between, gone), (between..between + added.len(), new)];
    let said = [happened, gap, kept, cut, added, rest].concat();
    let block = line.block;
    let opens = view.is_in_page(block).then(|| {
        let go = cx
            .listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.go_to_change(block, cx));
        (go, words::go_to_change(&said))
    });
    let said = StyledText::new(said)
        .with_highlights(looks.into_iter().filter(|(part, _)| !part.is_empty()));
    div()
        .id(ElementId::Name(format!("pages-run-line-{block}").into()))
        .when_some(opens, |row, (go, label)| {
            design::pressed_row(row, &k.ladder)
                .when(k.ladder.touch, |row| {
                    row.min_h(k.ladder.hit).flex().flex_col().justify_center()
                })
                .hover(move |row| row.text_color(theme.foreground))
                .on_click(go)
                .role(Role::Button)
                .focusable()
                .aria_label(label)
        })
        .pl(space::SM)
        .border_l_2()
        .border_color(theme.border)
        .whitespace_normal()
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(said)
        .into_any_element()
}
