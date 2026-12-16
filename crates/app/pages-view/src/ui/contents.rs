//! The open page's contents left of it: its headings and subheadings, each going to its heading,
//! the one being read marked; docked where that margin has room, else a thin rail that unfolds
//! them while the mouse is on it, and on a press opens them as a dialog a press outside closes.
use pages::BlockId;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, HoverListenerMode, MouseMoveEvent, Rems, Stateful};

use crate::sections::{Entry, Slot, contents, reading};
use crate::{Cx, Kit, Pages, words};

pub(crate) fn shown(view: &Pages) -> bool {
    let spare = super::pane_width(view) - super::blocks::column_w(view);
    spare / 2. >= design::width::SIDE as f32
}

pub(crate) fn sensed(view: &Pages, block: u64, drawn: AnyElement, cx: Cx) -> AnyElement {
    let Some(page) = view.doc.as_ref().map(|doc| doc.page.id) else {
        return drawn;
    };
    let heard = cx.listener(move |view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        view.contents
            .heard_head(page, block, f32::from(bounds.origin.y));
        cx.notify();
    });
    sensor(ElementId::Name(format!("pages-head-{block}").into()), drawn)
        .w_full()
        .flex()
        .flex_col()
        .on_bounds(heard)
        .into_any_element()
}

pub(crate) fn sensed_content(view: &Pages, content: AnyElement, cx: Cx) -> AnyElement {
    let Some(page) = view.doc.as_ref().map(|doc| doc.page.id) else {
        return content;
    };
    let heard = cx.listener(move |view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        view.contents
            .heard_content(page, f32::from(bounds.origin.y));
        cx.notify();
    });
    sensor("pages-content", content)
        .w_full()
        .on_bounds(heard)
        .into_any_element()
}

pub(crate) fn around(view: &Pages, scroll: AnyElement, cx: Cx, k: &Kit) -> AnyElement {
    let (beside, over) = drawn(view, cx, k);
    let page = div()
        .relative()
        .size_full()
        .flex()
        .child(scroll)
        .child(beside);
    let close = cx.listener(|view: &mut Pages, _: &(), _, cx| {
        view.contents.close();
        cx.notify();
    });
    modal_overlay("pages-page", words::CONTENTS, page, over)
        .on_dismiss(close)
        .into_any_element()
}

fn at(slot: Slot) -> &'static str {
    match slot {
        Slot::Docked => "pages-contents-docked-at",
        Slot::Rail => "pages-contents-rail-at",
        Slot::Empty => "pages-contents-empty-at",
    }
}

fn drawn(view: &Pages, cx: Cx, k: &Kit) -> (AnyElement, Option<AnyElement>) {
    let doc = view.doc.as_ref();
    let entries = doc.map(|doc| contents(&doc.rows)).unwrap_or_default();
    let read = doc.and_then(|doc| reading(&entries, &view.contents, doc.page.id));
    let slot = match (entries.is_empty(), shown(view)) {
        (true, _) => Slot::Empty,
        (false, true) => Slot::Docked,
        (false, false) => Slot::Rail,
    };
    let (beside, over) = match slot {
        Slot::Empty => (div().h_full().px(space::SM).into_any_element(), None),
        Slot::Docked => (list(entries, read, cx, k).into_any_element(), None),
        Slot::Rail => edge(view, entries, read, cx, k),
    };
    let heard = cx.listener(move |view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        let (top, height) = (f32::from(bounds.origin.y), f32::from(bounds.size.height));
        view.contents.heard_view(top, height, slot);
        cx.notify();
    });
    let beside = sensor(at(slot), beside)
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .when(slot == Slot::Docked, |at| at.w(design::widths::SIDE))
        .on_bounds(heard)
        .into_any_element();
    (beside, over)
}

fn list(entries: Vec<Entry>, read: Option<BlockId>, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let items = entries.into_iter().map(|entry| {
        let block = entry.block;
        let indent = Rems(space::SM.0 + f32::from(entry.depth) * space::LG.0);
        let here = read == Some(block);
        let words = match entry.words.is_empty() {
            true => words::UNTITLED.to_owned(),
            false => entry.words,
        };
        let go = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
            view.go_to_heading(block);
            cx.notify();
        });
        div()
            .id(ElementId::Name(format!("pages-contents-{block}").into()))
            .role(Role::Link)
            .focusable()
            .cursor_pointer()
            .truncate()
            .py(space::XXS)
            .pl(indent)
            .border_l_2()
            .border_color(match here {
                true => theme.accent,
                false => theme.border,
            })
            .text_size(design::text::SECONDARY)
            .text_color(match here {
                true => theme.foreground,
                false => theme.muted,
            })
            .aria_label(words.clone())
            .on_click(go)
            .child(words)
    });
    div()
        .id("pages-contents")
        .size_full()
        .overflow_y_scroll()
        .p(space::XL)
        .flex()
        .flex_col()
        .gap(space::XXS)
        .role(Role::Navigation)
        .aria_label(words::CONTENTS)
        .child(design::quiet(words::CONTENTS, &theme))
        .children(items)
}

fn edge(
    view: &Pages,
    entries: Vec<Entry>,
    read: Option<BlockId>,
    cx: Cx,
    k: &Kit,
) -> (AnyElement, Option<AnyElement>) {
    let ticks: Vec<(bool, u8)> = (entries.iter())
        .map(|entry| (read == Some(entry.block), entry.depth))
        .collect();
    let peeking = view.contents.peeks();
    let (shown, over) = match (peeking, view.contents.floats()) {
        (true, _) => {
            let panel = panel("pages-contents-peek", list(entries, read, cx, k), k);
            (deferred(panel).into_any_element(), None)
        }
        (false, true) => (
            rail(&ticks, cx, k),
            Some(over(list(entries, read, cx, k), cx, k)),
        ),
        (false, false) => (rail(&ticks, cx, k), None),
    };
    let moved = cx.listener(|view: &mut Pages, _: &MouseMoveEvent, _, cx| {
        if view.contents.mouse_moved_on_rail() {
            cx.notify();
        }
    });
    let hovered = cx.listener(|view: &mut Pages, hovered: &bool, _, cx| {
        if *hovered {
            return;
        }
        if view.contents.pointer_left_rail() {
            cx.notify();
        }
    });
    let edge = div()
        .id("pages-contents-edge")
        .h_full()
        .when(peeking, |edge| edge.w(design::widths::SIDE))
        .occlude()
        .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
        .on_mouse_move(moved)
        .on_hover(hovered)
        .child(shown)
        .into_any_element();
    (edge, over)
}

fn rail(ticks: &[(bool, u8)], cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let open = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.contents.open();
        cx.notify();
    });
    let ticks = ticks.iter().map(|(here, depth)| {
        div()
            .h(px(2.))
            .w(px(12. - 4. * f32::from((*depth).min(2))))
            .rounded_sm()
            .bg(match here {
                true => theme.accent,
                false => theme.border_strong,
            })
    });
    div()
        .id("pages-contents-rail")
        .role(Role::Button)
        .focusable()
        .aria_label(words::CONTENTS)
        .cursor_pointer()
        .h_full()
        .px(space::SM)
        .pt(space::XL)
        .flex()
        .flex_col()
        .items_start()
        .gap(space::XS)
        .on_click(open)
        .children(ticks)
        .into_any_element()
}

fn panel(id: &'static str, list: Stateful<Div>, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    div()
        .id(id)
        .relative()
        .h_full()
        .w(design::widths::SIDE)
        .bg(theme.surface_raised)
        .border_r_1()
        .border_color(theme.border)
        .shadow_md()
        .child(list)
}

fn over(list: Stateful<Div>, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.contents.close();
        cx.notify();
    });
    panel("pages-contents-over", list, k)
        .child(
            div()
                .absolute()
                .top(space::SM)
                .right(space::SM)
                .child(design::icon_button(
                    "pages-contents-close",
                    design::icon("x", k.ladder.icon_row),
                    words::CLOSE,
                    &k.ladder,
                    &theme,
                    close,
                )),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use view::testing::TestAppContext;
    use view::wire::Node;

    use crate::Pages;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    fn doc_of(blocks: &[(u64, pages::Kind, &str)]) -> Doc {
        let blocks = blocks
            .iter()
            .enumerate()
            .map(|(at, (id, kind, text))| pages::PageBlock {
                id: *id,
                parent: None,
                pos: vec![at as u8 + 1],
                kind: kind.clone(),
                text: (*text).into(),
                marks: Vec::new(),
                checked: false,
                rev: 1,
                by: 15,
            });
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        Doc::of(page, Sync::of(1, 0, Tree::of(blocks.collect())), 100)
    }

    fn doc() -> Doc {
        doc_of(&[
            (pages::TITLE, pages::Kind::Title, "T"),
            (2, pages::Kind::Heading(1), "Problem"),
            (3, pages::Kind::Paragraph, "words"),
            (4, pages::Kind::Heading(2), "Detail"),
            (5, pages::Kind::Heading(3), "Deeper"),
        ])
    }

    fn unheaded() -> Doc {
        doc_of(&[
            (pages::TITLE, pages::Kind::Title, "T"),
            (3, pages::Kind::Paragraph, "words"),
        ])
    }

    fn opened(cx: &mut TestAppContext, width: f32) -> view::Entity<Pages> {
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(width, 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(doc());
            cx.notify();
        });
        cx.run_until_parked();
        pages
    }

    fn words_of(view: &Pages) -> Vec<String> {
        (view.doc.iter())
            .flat_map(|doc| doc.rows.iter().map(|row| row.field.text().to_string()))
            .collect()
    }

    fn over_the_page(cx: &TestAppContext) -> bool {
        matches!(
            cx.find("pages-page"),
            Some(Node::Overlay { children, on_dismiss: Some(_), .. }) if children.len() == 2
        )
    }

    fn unfolded(cx: &TestAppContext) -> bool {
        cx.find("pages-contents-peek").is_some()
    }

    fn mouse_moves_on_the_rail(cx: &mut TestAppContext) {
        cx.simulate_mouse_move("pages-contents-edge", view::MouseMoveEvent::default());
        cx.run_until_parked();
    }

    fn pointer_on_the_rail(cx: &mut TestAppContext, on: bool) {
        cx.simulate_hover("pages-contents-edge", on);
        cx.run_until_parked();
    }

    fn the_slot_is_heard(cx: &mut TestAppContext, sensor: &str) {
        cx.simulate_bounds(sensor, (0., 0.), (300., 1000.));
        cx.run_until_parked();
    }

    fn with_doc(cx: &mut TestAppContext, pages: &view::Entity<Pages>, doc: Doc) {
        cx.update(pages, |view, _, cx| {
            view.doc = Some(doc);
            cx.notify();
        });
        cx.run_until_parked();
    }

    #[test]
    fn the_contents_dock_left_of_the_page_where_it_has_room_and_float_from_a_rail_where_not() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1800.);
        assert!(cx.find("pages-contents").is_some());
        assert!(cx.find("pages-contents-rail").is_none());
        assert!(cx.find("pages-contents-2").is_some());
        assert!(cx.find("pages-contents-4").is_some());
        assert!(cx.find("pages-contents-5").is_some());
        assert!(cx.find("pages-head-2").is_some());
        assert!(cx.find("pages-content").is_some());
        cx.simulate_click("pages-contents-4");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert_eq!(view.contents.chosen, Some(4));
            assert_eq!(view.reveal.map(|(row, _)| row), Some(4));
        });
        cx.simulate_resize(1000., 1000.);
        cx.run_until_parked();
        assert!(cx.find("pages-contents").is_none());
        assert!(cx.find("pages-contents-rail").is_some());
        assert!(cx.find("pages-head-2").is_some());
        cx.simulate_click("pages-contents-rail");
        cx.run_until_parked();
        assert!(cx.find("pages-contents-over").is_some());
        assert!(over_the_page(&cx));
        cx.simulate_click("pages-contents-2");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert_eq!(view.contents.chosen, Some(2));
            assert!(!view.contents.floats());
        });
        assert!(cx.find("pages-contents-over").is_none());
        assert!(!over_the_page(&cx));
        assert!(cx.find("pages-contents-rail").is_some());
    }

    #[test]
    fn a_press_outside_the_floating_contents_closes_them_and_reaches_no_block() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1000.);
        assert!(!over_the_page(&cx));
        cx.simulate_click("pages-contents-rail");
        cx.run_until_parked();
        assert!(over_the_page(&cx));
        let before = cx.update(&pages, |view, _, _| (view.focus, words_of(view)));
        cx.simulate_dismiss("pages-page");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert!(!view.contents.floats());
            assert_eq!(view.contents.chosen, None);
            assert_eq!(view.focus, None);
            assert!(view.selected.is_empty());
            assert_eq!((view.focus, words_of(view)), before);
        });
        assert!(!over_the_page(&cx));
        assert!(cx.find("pages-contents-over").is_none());
        assert!(cx.find("pages-contents-rail").is_some());
    }

    #[test]
    fn on_a_wide_page_the_docked_contents_never_float_over_it() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1800.);
        cx.update(&pages, |view, _, cx| {
            view.contents.open();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-contents").is_some());
        assert!(cx.find("pages-contents-over").is_none());
        assert!(cx.find("pages-contents-rail").is_none());
        assert!(cx.find("pages-contents-edge").is_none());
        assert!(!over_the_page(&cx));
        cx.simulate_click("pages-contents-5");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert_eq!(view.contents.chosen, Some(5));
            assert!(!view.contents.floats());
        });
        assert!(cx.find("pages-contents").is_some());
        assert!(!over_the_page(&cx));
    }

    #[test]
    fn hovering_draws_contents_above_the_focused_paragraph_without_taking_its_keys() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1000.);
        let field = "pages-block-3";
        cx.simulate_focus(field);
        let before = cx.update(&pages, |view, _, _| words_of(view));
        mouse_moves_on_the_rail(&mut cx);
        let edge = cx.find("pages-contents-edge").unwrap();
        assert!(matches!(
            edge.children(),
            [Node::Deferred { content, .. }] if content.key() == Some("pages-contents-peek")
        ));
        assert!(!over_the_page(&cx));
        assert_eq!(cx.focused().and_then(Node::key), Some(field));
        pointer_on_the_rail(&mut cx, false);
        assert!(!unfolded(&cx));
        assert_eq!(cx.focused().and_then(Node::key), Some(field));
        assert_eq!(cx.update(&pages, |view, _, _| words_of(view)), before);
    }

    #[test]
    fn the_mouse_on_the_rail_unfolds_every_heading_beside_the_page_until_it_leaves() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1000.);
        pointer_on_the_rail(&mut cx, true);
        assert!(!unfolded(&cx));
        mouse_moves_on_the_rail(&mut cx);
        assert!(unfolded(&cx));
        assert!(cx.find("pages-contents-2").is_some());
        assert!(cx.find("pages-contents-4").is_some());
        assert!(cx.find("pages-contents-5").is_some());
        assert!(cx.find("pages-contents-rail").is_none());
        assert!(cx.find("pages-contents-over").is_none());
        assert!(!over_the_page(&cx));
        cx.update(&pages, |view, _, _| assert!(!view.contents.floats()));
        mouse_moves_on_the_rail(&mut cx);
        assert!(unfolded(&cx));
        pointer_on_the_rail(&mut cx, false);
        assert!(!unfolded(&cx));
        assert!(cx.find("pages-contents-rail").is_some());
        assert!(cx.find("pages-contents-2").is_none());
    }

    #[test]
    fn a_heading_pressed_in_unfolded_contents_folds_them_until_the_pointer_leaves_and_returns() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1000.);
        mouse_moves_on_the_rail(&mut cx);
        cx.simulate_click("pages-contents-4");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert_eq!(view.contents.chosen, Some(4));
            assert_eq!(view.reveal.map(|(row, _)| row), Some(4));
        });
        assert!(!unfolded(&cx));
        assert!(cx.find("pages-contents-rail").is_some());
        mouse_moves_on_the_rail(&mut cx);
        assert!(!unfolded(&cx));
        pointer_on_the_rail(&mut cx, false);
        assert!(!unfolded(&cx));
        mouse_moves_on_the_rail(&mut cx);
        assert!(unfolded(&cx));
    }

    #[test]
    fn unfolded_contents_fold_when_the_rail_goes_and_stay_folded_when_it_returns() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1000.);
        mouse_moves_on_the_rail(&mut cx);
        cx.simulate_resize(1800., 1000.);
        cx.run_until_parked();
        the_slot_is_heard(&mut cx, "pages-contents-docked-at");
        cx.simulate_resize(1000., 1000.);
        cx.run_until_parked();
        assert!(!unfolded(&cx));
        assert!(cx.find("pages-contents-rail").is_some());
        mouse_moves_on_the_rail(&mut cx);
        assert!(unfolded(&cx));
        with_doc(&mut cx, &pages, unheaded());
        assert!(cx.find("pages-contents-edge").is_none());
        the_slot_is_heard(&mut cx, "pages-contents-empty-at");
        with_doc(&mut cx, &pages, doc());
        assert!(!unfolded(&cx));
        assert!(cx.find("pages-contents-rail").is_some());
    }

    #[test]
    fn contents_opened_by_a_press_stay_over_the_page_whatever_the_pointer_does() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1000.);
        cx.simulate_click("pages-contents-rail");
        cx.run_until_parked();
        assert!(over_the_page(&cx));
        pointer_on_the_rail(&mut cx, false);
        mouse_moves_on_the_rail(&mut cx);
        the_slot_is_heard(&mut cx, "pages-contents-rail-at");
        assert!(over_the_page(&cx));
        assert!(!unfolded(&cx));
        cx.update(&pages, |view, _, _| assert!(view.contents.floats()));
    }
}
