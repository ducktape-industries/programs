//! Pages under a pointer: the pages down the side (a search, Shared and Mine, each page under its
//! folder), the open page with its crumbs, state and actions over it, and beside it the page's
//! comments or its markdown. Blocks are `blocks.rs`, the comments `talk.rs`, the phone `phone.rs`.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::store::Found;
use crate::{Cx, Kit, Pages, Saving, Side, words};

pub(crate) mod blocks;
pub(crate) mod phone;
pub(crate) mod talk;

const NAV_W: f32 = 240.;
const SIDE_W: f32 = 340.;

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
        Some(path) => words::page_name(path),
        None => words::PICK.to_owned(),
    };
    design::empty_state("pages-empty", "file-text", title, "", &k.ladder, &k.theme)
        .into_any_element()
}

pub(crate) fn tree_rows(
    view: &Pages,
    found: &[Found],
    place: &str,
    cx: Cx,
    k: &Kit,
) -> Vec<AnyElement> {
    let theme = k.theme;
    let query = view.search.text().to_lowercase();
    let open = view.doc.as_ref().map(|doc| doc.opened.path.clone());
    let mut found: Vec<&Found> = found.iter().collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    let searching = !query.trim().is_empty();
    found
        .into_iter()
        .filter(|found| match searching {
            true => {
                !found.folder
                    & words::page_name(&found.path)
                        .to_lowercase()
                        .contains(query.trim())
            }
            false => true,
        })
        .map(|found| {
            let inside = found.path.strip_prefix(place).unwrap_or(&found.path);
            let depth = inside.matches('/').count().saturating_sub(1);
            let path = found.path.clone();
            let here = open.as_deref() == Some(path.as_str());
            let (glyph, label) = match found.folder {
                true => ("folder", words::file_name(&path).to_owned()),
                false => ("file-text", words::page_name(&path)),
            };
            let row = div()
                .id(ElementId::Name(format!("pages-tree-{path}").into()))
                .min_h(k.ladder.row)
                .flex()
                .items_center()
                .gap(space::MD)
                .pl(design::rem(
                    16. + 16. * if searching { 0. } else { depth as f64 },
                ))
                .pr(space::BLOCK)
                .when(here, |row| row.bg(theme.accent_soft))
                .child(design::icon(glyph, k.ladder.icon_row).text_color(theme.muted))
                .child(div().flex_1().min_w_0().truncate().child(label));
            match found.folder {
                true => row.text_color(theme.muted).into_any_element(),
                false => {
                    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
                        view.open(path.clone(), cx)
                    });
                    row.cursor_pointer()
                        .hover(move |style| style.bg(theme.surface))
                        .aria_selected(here)
                        .on_click(opens)
                        .into_any_element()
                }
            }
        })
        .collect()
}

fn nav(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let place = |id: &'static str,
                 label: &'static str,
                 folder: Option<String>,
                 found: &Loadable<Vec<Found>>,
                 cx: Cx| {
        let rows = match (&folder, found.ready()) {
            (Some(folder), Some(found)) => tree_rows(view, found, folder, cx, k),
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
                    Some(crate::store::SHARED.to_owned()),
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
                .child(
                    design::mono(words::place_line(crate::store::SHARED)).text_color(theme.muted),
                ),
        )
}

fn header(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let Some(doc) = &view.doc else {
        return design::page_header("pages-head", words::PAGES, &k.ladder, &theme)
            .into_any_element();
    };
    let title = doc
        .title()
        .unwrap_or_else(|| words::page_name(&doc.opened.path));
    let state = match &view.saving {
        Saving::Saved => words::SAVED.to_owned(),
        Saving::Edited => words::EDITED.to_owned(),
        Saving::Sending => words::SAVING.to_owned(),
        Saving::Merged(0) => words::MERGED.to_owned(),
        Saving::Merged(_) => words::CONFLICT.to_owned(),
        Saving::Refused(why) => why.clone(),
    };
    let comments =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Comments, cx));
    let source =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Markdown, cx));
    let sub = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.sub_page(cx));
    let copy = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        if let Some(doc) = &view.doc {
            cx.host()
                .notify::<view::methods::ClipboardWrite>(doc.markdown());
        }
    });
    design::page_header("pages-head", title, &k.ladder, &theme)
        .state(design::quiet(state, &theme))
        .action(action(
            "pages-sub-page",
            "file-plus",
            words::SUB_PAGE,
            false,
            sub,
            k,
        ))
        .action(action(
            "pages-copy",
            "copy",
            words::COPY_MARKDOWN,
            false,
            copy,
            k,
        ))
        .action(action(
            "pages-comments",
            "message-square",
            words::COMMENTS,
            view.side == Side::Comments,
            comments,
            k,
        ))
        .action(action(
            "pages-markdown",
            "code",
            words::MARKDOWN,
            view.side == Side::Markdown,
            source,
            k,
        ))
        .into_any_element()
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
    let doc = view.doc.as_ref()?;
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
        Side::Comments => Some(aside.child(talk::panel(view, cx, k)).into_any_element()),
        Side::Markdown => Some(
            aside
                .child(div().px(space::BLOCK).py(space::MD).child(design::eyebrow(
                    words::file_name(&doc.opened.path).to_owned(),
                    &k.ladder,
                    &theme,
                )))
                .child(
                    div()
                        .id("pages-source")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(space::BLOCK)
                        .pb(space::BLOCK)
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_size(design::text::MONO)
                        .whitespace_normal()
                        .child(doc.markdown()),
                )
                .into_any_element(),
        ),
    }
}
