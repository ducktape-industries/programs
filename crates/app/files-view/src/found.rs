//! What finding by name draws, under a pointer and a finger alike: the field, and under it what was
//! found, each with the folder it is in. Reads `finding.rs`; writes what is asked and the route.
use files_contract::EntryRow;
use view::design::{Presses, Rows, Stand, space};
use view::prelude::*;
use view::{Div, HighlightStyle, Stateful};

use crate::finding::{Asked, FIELD, FOUND, Hit, Hits, asked_in};
use crate::state::{ROOT, Route, entry_glyph, name_of};
use crate::ui::{carries, mark, menued};
use crate::{Cx, Files, Kit, words};

pub(crate) fn field(view: &Files, cx: Cx, k: &Kit) -> Option<Div> {
    let from = view.finds_from()?;
    let changed =
        cx.listener(|view: &mut Files, _: &view::wire::TextChange, _, cx| view.find_changed(cx));
    let submit = cx.listener(|view: &mut Files, _: &(), _, cx| {
        view.keys_go_to_the_list();
        cx.notify();
    });
    let named = words::find_in(&from);
    let input = Input::new(FIELD, &view.finding.field, named.clone())
        .placeholder(named)
        .on_change(changed)
        .on_submit(submit);
    let field = design::field(input, &k.ladder, &k.theme).lead("search");
    let clear =
        cx.listener(|view: &mut Files, _: &ClickEvent, window, cx| view.clear_find(window, cx));
    let clear = design::icon_button(
        "files-find-clear",
        design::icon("x", k.ladder.icon),
        words::CLEAR_SEARCH,
        &k.ladder,
        &k.theme,
        clear,
    );
    let is_typed_in = !view.finding.field.text().is_empty();
    Some(
        div()
            .flex()
            .items_center()
            .gap(space::XXS)
            .child(div().flex_1().min_w_0().child(field))
            .when(is_typed_in, |line| line.child(clear)),
    )
}

pub(crate) fn found(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let Some(asked) = asked_in(view.on_screen()) else {
        return div().into_any_element();
    };
    let opened = match view.page() {
        Route::File(path) => Some(path.as_str()),
        _ => None,
    };
    let is_bounded = asked.folder() != ROOT;
    let page = div()
        .id("files-found-page")
        .min_h_full()
        .flex()
        .flex_col()
        .children(is_bounded.then(|| scope(asked, cx, k)));
    let Some(hits) = view.finding.hits() else {
        return page.into_any_element();
    };
    page.child(listed(view, (asked, hits), opened, cx, k))
        .into_any_element()
}

fn scope(asked: &Asked, cx: Cx, k: &Kit) -> Div {
    let choices = [
        ("files/find/here", words::only_in(asked.folder())),
        ("files/find/everywhere", words::FIND_EVERYWHERE.to_owned()),
    ];
    let choices =
        choices.map(|(id, label)| (ElementId::Name(id.into()), SharedString::from(label)));
    let picked = Some(usize::from(asked.everywhere));
    let pick = cx.processor(|view: &mut Files, index: usize, _, cx| {
        view.find_everywhere(index == 1, cx);
    });
    let choices = design::segmented(
        "files/find/where",
        words::FIND_WHERE,
        &k.ladder,
        &k.theme,
        picked,
        choices,
        pick,
    );
    div()
        .px(space::BLOCK)
        .py(space::SM)
        .when(!k.ladder.touch, |line| line.flex())
        .child(choices)
}

fn listed(
    view: &Files,
    (asked, hits): (&Asked, &Hits),
    opened: Option<&str>,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    if let Some(refusal) = hits.failed() {
        let retry = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.read_page(cx));
        let why = design::sentence(refusal);
        return design::refused("files-found-refused", why, &k.ladder, &k.theme, retry)
            .m(space::BLOCK)
            .into_any_element();
    }
    if hits.is_loading() {
        return design::waiting("files-found-reading", words::FINDING, &k.theme)
            .p(space::BLOCK)
            .into_any_element();
    }
    if hits.rows().is_empty() {
        let detail = match asked.under() {
            ROOT => words::NOT_NAMED_SO.to_owned(),
            folder => words::not_named_so_in(folder),
        };
        let nothing = words::nothing_named(&asked.text);
        return design::empty_state(
            "files-found-none",
            "search",
            nothing,
            detail,
            &k.ladder,
            &k.theme,
        )
        .into_any_element();
    }
    let terms = ::words::search_terms(&asked.text);
    let (list, made) = hits_list(view, hits, cx);
    let rows = view::keyed(hits.rows(), |hit| format!("files/found/{}", hit.entry.path));
    let rows = rows.enumerate().map(|(at, (id, hit))| {
        let marked = opened == Some(hit.entry.path.as_str());
        let row = hit_row(id, hit, &terms, k).when(made.is_lit(at), |row| row.bg(k.theme.surface));
        let row = made.option(at, row, marked);
        let row = match k.ladder.touch {
            true => carries(row, &hit.entry.path, view),
            false => menued(row, &hit.entry.path, view, cx),
        };
        mark(row, marked, k)
    });
    let rows: Vec<_> = rows.collect();
    let press = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.more_found(cx));
    let names = ("files-found-more", "results");
    let more = design::show_more(hits.further(), names, &k.ladder, &k.theme, press);
    div()
        .flex()
        .flex_col()
        .child(list.flex().flex_col().children(rows))
        .children(more)
        .into_any_element()
}

fn hits_list(view: &Files, hits: &Hits, cx: Cx) -> (Stateful<Div>, Rows) {
    let held = hits.rows().iter().map(|hit| {
        let route = Route::of(&hit.entry);
        let open = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
            view.open(route.clone(), cx);
        });
        Presses::of(hit.entry.path.clone()).press(open)
    });
    let held: Vec<_> = held.collect();
    let stands = cx.processor(|view: &mut Files, stand: Stand, _, cx| {
        view.finding.stand = stand;
        cx.notify();
    });
    let list = design::options(FOUND, words::FOUND, &view.finding.stand, held, stands);
    let (list, made) = design::partly(list, hits.goes_on());
    let met = (hits.rows().iter().enumerate()).find(|(at, _)| made.met(*at).is_some());
    let met = met.map(|(_, hit)| hit.entry.path.clone());
    let keys = cx.listener(move |view: &mut Files, event: &KeyDownEvent, window, cx| {
        let opens_a_menu = design::asks_for_menu(&event.keystroke) & !window.touch();
        if let (true, Some(path)) = (opens_a_menu, &met) {
            view.open_menu(crate::menu::On::Entry(path.clone()), None, window, cx);
        }
    });
    (list.on_key_down(keys), made)
}

fn hit_row(id: ElementId, hit: &Hit, terms: &[String], k: &Kit) -> Stateful<Div> {
    let EntryRow { path, node, .. } = &hit.entry;
    let name = name_of(path).to_owned();
    let caption = words::found_caption(path, node, hit.seen);
    let said = design::heard([name.clone(), caption.clone()]);
    let mark = HighlightStyle {
        background_color: Some(k.theme.warning_soft),
        ..HighlightStyle::default()
    };
    let marks: Vec<_> = (::words::found_ranges(&name, terms).into_iter())
        .map(|range| (range, mark))
        .collect();
    let title = design::one_line(div(), &k.ladder)
        .text_type(k.ladder.body)
        .text_color(k.theme.foreground)
        .child(StyledText::new(name).with_highlights(marks));
    let hover = k.theme.surface;
    let row = design::row(id, &k.ladder, &k.theme)
        .min_h(k.ladder.row_tall)
        .cursor_pointer()
        .aria_label(said)
        .child(design::lead(
            design::icon(entry_glyph(&hit.entry), k.ladder.icon_row).text_color(k.theme.muted),
        ))
        .child(design::row_words(title).child(design::row_caption(caption, &k.ladder, &k.theme)));
    match k.ladder.touch {
        true => design::pressed(row, &k.ladder),
        false => row.hover(move |style| style.bg(hover)),
    }
}
