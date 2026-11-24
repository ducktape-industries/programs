//! Pages under a pointer: the pages down the side (a search, Shared and Mine, each under its
//! folder), the open page with its state and actions, and beside it its history.
//! Blocks `blocks.rs`, history `history.rs`, a block's discussion `talk.rs`, phone `phone.rs`.
use view::design::{self, space};
use view::prelude::*;
use view::{Anchor, Div, Edges, Stateful};

use crate::store::Found;
use crate::{Cx, Kit, Pages, Saving, Side, words};

pub(crate) mod blocks;
pub(crate) mod history;
pub(crate) mod phone;
pub(crate) mod talk;

const NAV_W: f32 = 240.;
const SIDE_W: f32 = 340.;

pub(crate) fn pane_width(view: &Pages) -> f32 {
    let narrow = view.width < NAV_W + 560.;
    let nav = match !narrow | view.doc.is_none() {
        true => NAV_W,
        false => 0.,
    };
    let side = match view.side {
        Side::None => 0.,
        _ => SIDE_W,
    };
    view.width - nav - side
}

pub(crate) fn popup(slot: Div, anchor: Anchor, frame: impl IntoElement) -> AnyElement {
    slot.child(deferred(
        anchored()
            .anchor(anchor)
            .snap_to_window_with_margin(Edges::all(space::SM))
            .child(frame),
    ))
    .into_any_element()
}

pub(crate) fn render(view: &Pages, cx: Cx) -> AnyElement {
    let k = &Kit {
        theme: *cx.global::<Theme>(),
        ladder: design::POINTER,
    };
    let narrow = view.width < NAV_W + 560.;
    let main = div()
        .id("pages-main")
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(header(view, cx, k))
        .children(removing(view, cx, k))
        .children(note(view, cx, k))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(
                    div()
                        .id("pages-scroll")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scroll()
                        .child(match view.doc.is_some() {
                            true => blocks::paper(view, cx, k).into_any_element(),
                            false => empty(view, k),
                        }),
                )
                .children(side(view, cx, k)),
        );
    div()
        .id("pages")
        .size_full()
        .flex()
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .text_size(design::text::BODY)
        .when(!narrow | view.doc.is_none(), |root| {
            root.child(nav(view, cx, k))
        })
        .child(main)
        .into_any_element()
}

fn empty(view: &Pages, k: &Kit) -> AnyElement {
    let title = match &view.reading {
        Some(page) => view
            .title_of(*page)
            .unwrap_or_else(|| words::UNTITLED.to_owned()),
        None => words::PICK.to_owned(),
    };
    design::empty_state("pages-empty", "file-text", title, "", &k.ladder, &k.theme)
        .into_any_element()
}

pub(crate) fn tree_rows(view: &Pages, found: &[Found], cx: Cx, k: &Kit) -> Vec<AnyElement> {
    let theme = k.theme;
    let query = view.search.text().to_lowercase();
    let open = view.doc.as_ref().map(|doc| doc.page.id);
    let searching = !query.trim().is_empty();
    found
        .iter()
        .filter(|found| match searching {
            true => found.title.to_lowercase().contains(query.trim()),
            false => true,
        })
        .map(|found| {
            let page = found.page;
            let here = open == Some(page);
            let depth = match searching {
                true => 0.,
                false => found.depth as f64,
            };
            let label = match found.title.is_empty() {
                true => words::UNTITLED.to_owned(),
                false => found.title.clone(),
            };
            let opens =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.open(page, cx));
            div()
                .id(ElementId::Name(format!("pages-tree-{page}").into()))
                .min_h(k.ladder.row)
                .flex()
                .items_center()
                .gap(space::MD)
                .pl(design::rem(16. + 16. * depth))
                .pr(space::BLOCK)
                .when(here, |row| row.bg(theme.accent_soft))
                .child(design::icon("file-text", k.ladder.icon_row).text_color(theme.muted))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .cursor_pointer()
                .hover(move |style| style.bg(theme.surface))
                .aria_selected(here)
                .on_click(opens)
                .into_any_element()
        })
        .collect()
}

fn nav(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let place = |id: &'static str,
                 label: &'static str,
                 folder: Option<pages::Place>,
                 found: &Loadable<Vec<Found>>,
                 cx: Cx| {
        let rows = match (&folder, found.ready()) {
            (Some(_), Some(found)) => tree_rows(view, found, cx, k),
            _ => Vec::new(),
        };
        let empty = rows.is_empty();
        let new = folder.clone().map(|folder| {
            let make = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
                view.new_page(folder.clone(), cx)
            });
            design::icon_button(
                ElementId::Name(format!("{id}-new").into()),
                design::icon("plus", k.ladder.icon_row),
                words::NEW_PAGE,
                &k.ladder,
                &theme,
                make,
            )
        });
        div()
            .flex()
            .flex_col()
            .child(design::section_head(id, label, &k.ladder, &theme).children(new))
            .children(rows)
            .when(empty, |list| {
                list.child(
                    div()
                        .px(space::BLOCK)
                        .text_color(theme.muted)
                        .text_size(design::text::SECONDARY)
                        .child(words::NONE_YET),
                )
            })
    };
    let search = design::field(
        view::Input::new("pages-search", &view.search, words::SEARCH).placeholder(words::SEARCH),
        &k.ladder,
        &theme,
    )
    .lead("search");
    div()
        .id("pages-nav")
        .flex_none()
        .w(px(NAV_W))
        .h_full()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.border)
        .child(div().p(space::MD).child(search))
        .child(
            div()
                .id("pages-tree")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(place(
                    "pages-shared",
                    words::SHARED,
                    Some(pages::Place::Shared),
                    &view.shared,
                    cx,
                ))
                .child(place(
                    "pages-mine",
                    words::MINE,
                    view.home(),
                    &view.mine,
                    cx,
                )),
        )
        .child(
            div()
                .p(space::MD)
                .border_t_1()
                .border_color(theme.border)
                .child(design::mono(words::place_line(pages::PROGRAM)).text_color(theme.muted)),
        )
}

fn header(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let Some(doc) = &view.doc else {
        return design::page_header("pages-head", words::PAGES, &k.ladder, &theme)
            .into_any_element();
    };
    let title = doc.title().unwrap_or_else(|| words::UNTITLED.to_owned());
    let state = match &view.saving {
        Saving::Saved => words::SAVED.to_owned(),
        Saving::Edited => words::EDITED.to_owned(),
        Saving::Sending => words::SAVING.to_owned(),
        Saving::Refused(why) => why.clone(),
    };
    let history = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_history(cx));
    let wide = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.wide = !view.wide;
        cx.notify();
    });
    let copy = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        if let Some(doc) = &view.doc {
            cx.host()
                .notify::<view::methods::ClipboardWrite>(doc.markdown());
        }
    });
    let remove = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.removing = !view.removing;
        cx.notify();
    });
    let removable = view.may_remove().then(|| {
        action(
            "pages-remove",
            "trash",
            words::DELETE_PAGE,
            view.removing,
            remove,
            k,
        )
    });
    design::page_header("pages-head", title, &k.ladder, &theme)
        .state(design::quiet(state, &theme))
        .when_some(blocks::editors(view, k), |head, faces| head.action(faces))
        .action(action(
            "pages-copy",
            "copy",
            words::COPY_MARKDOWN,
            false,
            copy,
            k,
        ))
        .action(action(
            "pages-wide",
            "maximize",
            words::WIDE,
            view.wide,
            wide,
            k,
        ))
        .action(action(
            "pages-history",
            "rotate-ccw-clock",
            words::HISTORY,
            view.side == Side::History,
            history,
            k,
        ))
        .when_some(removable, |head, removable| head.action(removable))
        .into_any_element()
}

fn removing(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    (view.removing & view.may_remove()).then_some(())?;
    let cancel = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.removing = false;
        cx.notify();
    });
    let delete = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.remove_page(cx));
    Some(
        div()
            .id("pages-removing")
            .px(space::BLOCK)
            .py(space::SM)
            .flex()
            .items_center()
            .gap(space::MD)
            .bg(k.theme.warning_soft)
            .child(div().flex_1().child(words::DELETE_ASK))
            .child(
                design::button(
                    "pages-remove-cancel",
                    words::CANCEL,
                    &k.ladder,
                    &k.theme,
                    cancel,
                )
                .kind(design::Kind::Quiet)
                .small(),
            )
            .child(
                design::button(
                    "pages-remove-confirm",
                    words::DELETE,
                    &k.ladder,
                    &k.theme,
                    delete,
                )
                .kind(design::Kind::Primary)
                .small(),
            )
            .into_any_element(),
    )
}

fn action(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    on: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    k: &Kit,
) -> impl IntoElement {
    design::icon_button(
        id,
        design::icon(glyph, k.ladder.icon),
        label,
        &k.ladder,
        &k.theme,
        press,
    )
    .toggled(on)
}

fn note(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let note = view.note.clone()?;
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.note = None;
        cx.notify();
    });
    Some(
        div()
            .id("pages-note")
            .px(space::BLOCK)
            .py(space::SM)
            .flex()
            .items_center()
            .gap(space::MD)
            .bg(k.theme.warning_soft)
            .child(div().flex_1().child(note))
            .child(design::icon_button(
                "pages-note-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &k.theme,
                close,
            ))
            .into_any_element(),
    )
}

fn side(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let theme = k.theme;
    view.doc.as_ref()?;
    let aside = div()
        .id("pages-side")
        .flex_none()
        .w(px(SIDE_W))
        .h_full()
        .border_l_1()
        .border_color(theme.border)
        .flex()
        .flex_col();
    match view.side {
        Side::None => None,
        Side::History => Some(aside.child(history::panel(view, cx, k)).into_any_element()),
    }
}
