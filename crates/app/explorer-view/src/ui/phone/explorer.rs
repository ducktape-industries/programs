//! Expo `app/(tabs)/explorer/index.tsx`, board `09-explorer`: Explorer's
//! root. The title row says "Explorer" over the network and the reader,
//! with Search (and Add on the Programs page); Search turns the row into
//! the field. Under it the five pages on a strip, the notice, and the
//! page's list ([`pages::body`]). Reads the session, the root page and the
//! search field; writes the root page (`go`), the search (`search`) and
//! whether the field is open.
use std::ops::Range;

use view::design::{CAPSULE_CLEARANCE, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::suggest::{Kind, Suggestion};
use crate::words;
use crate::{Cx, Explorer, Note, Route};

use super::parts::{chevron, face, list_row, module_face, note, opens};
use super::{Look, pages};

const PAGES: [(&str, &str, Route); 5] = [
    ("overview", "Overview", Route::Overview),
    ("blocks", "Blocks", Route::Blocks),
    ("transactions", "Transactions", Route::Transactions(None)),
    ("accounts", "Accounts", Route::Accounts),
    ("programs", "Programs", Route::Programs),
];

pub(super) fn root(view: &Explorer, cx: Cx, k: &Look) -> AnyElement {
    let outcome = view.note.as_ref().is_some_and(Note::of_a_write);
    let note = note(view, cx, k).filter(|_| !(outcome && view.pages.first() == &Route::Programs));
    if !view.searching {
        return titled(view, cx, k)
            .child(strip(view, cx, k))
            .children(note)
            .child(pages::body(view, cx, k))
            .into_any_element();
    }
    let field = searching(view, cx, k);
    match suggested(view, cx, k) {
        Some(list) => field.children(note).child(list).into_any_element(),
        None => field
            .child(strip(view, cx, k))
            .children(note)
            .child(pages::body(view, cx, k))
            .into_any_element(),
    }
}

fn suggested(view: &Explorer, cx: Cx, k: &Look) -> Option<Stateful<Div>> {
    let count = view.suggestions().len();
    if count == 0 {
        return None;
    }
    let look = *k;
    let rows = uniform_list(
        "explorer-suggestions-rows",
        count,
        cx.processor(move |view: &mut Explorer, range: Range<usize>, _, cx| {
            let suggestions = view.suggestions();
            suggestions
                .get(range)
                .unwrap_or_default()
                .iter()
                .map(|suggestion| suggestion_line(view, suggestion, cx, &look))
                .collect::<Vec<_>>()
        }),
    )
    .flex_1()
    .min_h_0()
    .pb(space::BLOCK);
    Some(
        div()
            .id("explorer-suggestions")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(rows),
    )
}

fn suggestion_line(view: &Explorer, suggestion: &Suggestion, cx: Cx, k: &Look) -> Stateful<Div> {
    let id = format!("explorer-suggestion-{}", suggestion.route.path());
    let row = list_row(SharedString::from(id.clone()), k);
    let row = opens(
        row,
        suggestion.name.clone(),
        suggestion.route.clone(),
        cx,
        k,
    );
    let account = match suggestion.route {
        Route::Account(number) => view.account(number),
        _ => None,
    };
    let lead = match account {
        Some(account) => face(account, view.picture(account, cx), k.ladder.avatar, k),
        None => module_face(&suggestion.name, k.ladder.avatar, k),
    };
    let title = match suggestion.kind {
        Kind::Account => div().truncate().child(suggestion.name.clone()),
        Kind::Program | Kind::View => design::mono(suggestion.name.clone())
            .truncate()
            .text_type(k.ladder.secondary),
    };
    let badge = design::badge(
        SharedString::from(format!("{id}-kind")),
        words::suggested(suggestion.kind),
        &k.ladder,
        k.theme.muted,
        k.theme.surface_raised,
    );
    row.child(design::lead(lead))
        .child(design::row_words(title))
        .child(badge)
        .child(chevron(k))
}

fn me(view: &Explorer) -> Option<&str> {
    let number = view.acting.account?;
    Some(view.account(number)?.card.name.as_str())
}

fn network_and_me(view: &Explorer) -> Option<String> {
    let network = view.network_label()?;
    Some(match me(view) {
        Some(me) => format!("{network} · {me}"),
        None => network.to_owned(),
    })
}

fn titled(view: &Explorer, cx: Cx, k: &Look) -> design::Page {
    let open = cx.listener(|view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.searching = true;
        window.focus("explorer-search");
        cx.notify();
    });
    let reader = me(view).unwrap_or_default().to_owned();
    let picture = view
        .acting
        .account
        .and_then(|me| view.account(me))
        .and_then(|me| view.picture(me, cx));
    let page = design::page(
        "explorer-root",
        "Explorer",
        design::Nav::root_with(reader, picture),
        &k.ladder,
        &k.theme,
    )
    .trailing(design::icon_button(
        "explorer-search-open",
        design::icon("search", k.ladder.icon),
        "Search",
        &k.ladder,
        &k.theme,
        open,
    ));
    let page = match network_and_me(view) {
        Some(caption) => page.caption(caption),
        None => page,
    };
    match view.pages.first() {
        Route::Programs => super::programs::add(view, page, cx, k),
        _ => page,
    }
}

fn searching(view: &Explorer, cx: Cx, k: &Look) -> Stateful<Div> {
    let close = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| {
        view.searching = false;
        view.note = None;
        view.search.reset("");
        cx.notify();
    });
    let row = div()
        .id("explorer-root-title")
        .flex_none()
        .min_h(k.ladder.header)
        .flex()
        .items_center()
        .gap(space::XXS)
        .px(space::SM)
        .pr(CAPSULE_CLEARANCE)
        .bg(k.theme.background)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(space::XS)
                .child(field(view, cx, k)),
        )
        .child(design::icon_button(
            "explorer-search-close",
            design::icon("x", k.ladder.icon),
            "Close search",
            &k.ladder,
            &k.theme,
            close,
        ));
    div()
        .id("explorer-root")
        .size_full()
        .flex()
        .flex_col()
        .child(row)
}

fn field(view: &Explorer, cx: Cx, k: &Look) -> impl IntoElement {
    let submit = cx.listener(|view: &mut Explorer, _: &(), window, cx| {
        view.search(cx);
        if view.searching {
            window.focus("explorer-root");
        }
    });
    let input = Input::new("explorer-search", &view.search, words::SEARCH)
        .virtual_keyboard(VirtualKeyboard::Search)
        .input_action(TextInputAction::Search)
        .placeholder(words::SEARCH_HINT)
        .on_submit(submit);
    design::field(input, &k.ladder, &k.theme).lead("search")
}

fn strip(view: &Explorer, cx: Cx, k: &Look) -> Stateful<Div> {
    let shown = view.pages.first().tab();
    let routes = || PAGES.map(|(_, _, route)| route);
    let (moved, pressed) = (routes(), routes());
    let bar = design::composite("explorer-tabs", Role::TabList, "Pages")
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(shown, PAGES.len())
        .on_move(
            cx.processor(move |view: &mut Explorer, index: usize, _, cx| {
                view.go(moved[index].clone(), cx)
            }),
        )
        .on_press(
            cx.listener(move |view: &mut Explorer, press: &design::Press, _, cx| {
                view.go(pressed[press.index].clone(), cx)
            }),
        );
    let items = bar.items();
    let pages: Vec<Stateful<Div>> = PAGES
        .into_iter()
        .enumerate()
        .map(|(index, (key, label, route))| {
            page_tab(key, label, route, shown, items.click(index), k)
        })
        .collect();
    design::strip(bar.build(), &k.ladder, &k.theme).children(pages)
}

fn page_tab(
    key: &str,
    label: &'static str,
    route: Route,
    shown: usize,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    k: &Look,
) -> Stateful<Div> {
    let chosen = shown == route.tab();
    let id = SharedString::from(format!("explorer-tab-{key}"));
    let tab = design::tab(id, label, chosen, &k.ladder, &k.theme, click).flex_none();
    design::item(tab, Role::Tab, chosen)
}
