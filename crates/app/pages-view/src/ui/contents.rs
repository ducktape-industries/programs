//! The open page's contents left of it: its headings and subheadings, each going to its heading,
//! the one being read marked; docked where that margin has room, else a thin rail that unfolds
//! them while the mouse is on it, and on a press opens them as a dialog a press outside closes.
//! Unfolded they keep to that margin, and lie over the page only where it is too narrow for them.
use std::rc::Rc;

use pages_contract::BlockId;
use view::accesskit::AriaCurrent;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, HoverListenerMode, Memo, MouseMoveEvent, Rems, Stateful};

use crate::sections::{Entry, Slot, reading};
use crate::{Cx, Kit, Pages, words};

const LEAST: f32 = 180.;

pub(crate) fn shown(view: &Pages, cx: &App) -> bool {
    in_the_margin(view, cx, |margin| margin >= design::width::SIDE as f32)
}

fn in_the_margin<T: PartialEq + Clone + 'static>(
    view: &Pages,
    cx: &App,
    of: impl Fn(f32) -> T + 'static,
) -> T {
    let column = super::across::column_w(view);
    super::measured(view, cx, move |pane| of((pane - column) / 2.))
}

fn unfolded_w(view: &Pages, cx: &App) -> Rems {
    let side = design::width::SIDE as f32;
    let width = in_the_margin(view, cx, move |margin| match margin >= LEAST {
        true => margin.min(side).floor(),
        false => side,
    });
    design::rem(f64::from(width))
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
        view.open_page.contents.close();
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
    let entries = Rc::clone(&view.open_page.headings);
    let read = doc.and_then(|doc| {
        let laid = doc.laid();
        reading(&entries, &view.open_page.contents, doc.page.id, &laid.heads)
    });
    let slot = match (entries.is_empty(), shown(view, cx)) {
        (true, _) => Slot::Empty,
        (false, true) => Slot::Docked,
        (false, false) => Slot::Rail,
    };
    let (beside, over) = match slot {
        Slot::Empty => (div().h_full().px(space::SM).into_any_element(), None),
        Slot::Docked => (list(entries, read, cx, k).into_any_element(), None),
        Slot::Rail => edge(view, entries, read, cx, k),
    };
    let heard = cx.listener(move |view: &mut Pages, _: &Bounds<Pixels>, _, cx| {
        if view.open_page.contents.heard_slot(slot) {
            cx.notify();
        }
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

fn list(entries: Rc<Vec<Entry>>, read: Option<BlockId>, cx: Cx, k: &Kit) -> Memo {
    let look = (Rc::clone(&entries), read, k.ladder);
    let k = *k;
    cx.memo("pages-contents", look, move |_, _, cx| {
        headings(&entries, read, cx, &k)
    })
}

fn headings(entries: &[Entry], read: Option<BlockId>, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let items = entries.iter().map(|entry| {
        let block = entry.block;
        let indent = Rems(space::SM.0 + f32::from(entry.depth) * space::LG.0);
        let here = read == Some(block);
        let words = match entry.words.is_empty() {
            true => words::UNTITLED.to_owned(),
            false => entry.words.clone(),
        };
        let go = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
            view.go_to_heading(block, cx);
            cx.notify();
        });
        div()
            .id(ElementId::Name(format!("pages-contents-{block}").into()))
            .role(Role::Link)
            .focusable()
            .map(|entry| design::one_line(entry, &k.ladder))
            .flex_none()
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
            .when(here, |entry| entry.aria_current(AriaCurrent::Location))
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
    entries: Rc<Vec<Entry>>,
    read: Option<BlockId>,
    cx: Cx,
    k: &Kit,
) -> (AnyElement, Option<AnyElement>) {
    let ticks: Vec<(bool, u8)> = (entries.iter())
        .map(|entry| (read == Some(entry.block), entry.depth))
        .collect();
    let peeking = view.open_page.contents.peeks();
    let width = unfolded_w(view, cx);
    let (shown, over) = match (peeking, view.open_page.contents.floats()) {
        (true, _) => {
            let panel = panel("pages-contents-peek", list(entries, read, cx, k), k).w(width);
            (deferred(panel).into_any_element(), None)
        }
        (false, true) => (
            rail(ticks, cx, k).into_any_element(),
            Some(over(list(entries, read, cx, k), width, cx, k)),
        ),
        (false, false) => (rail(ticks, cx, k).into_any_element(), None),
    };
    let moved = cx.listener(|view: &mut Pages, _: &MouseMoveEvent, _, cx| {
        if view.open_page.contents.mouse_moved_on_rail() {
            cx.notify();
        }
    });
    let hovered = cx.listener(|view: &mut Pages, hovered: &bool, _, cx| {
        if *hovered {
            return;
        }
        if view.open_page.contents.pointer_left_rail() {
            cx.notify();
        }
    });
    let edge = div()
        .id("pages-contents-edge")
        .h_full()
        .when(peeking, |edge| edge.w(width))
        .occlude()
        .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
        .on_mouse_move(moved)
        .on_hover(hovered)
        .child(shown)
        .into_any_element();
    (edge, over)
}

fn rail(ticks: Vec<(bool, u8)>, cx: Cx, k: &Kit) -> Memo {
    let look = (ticks.clone(), k.ladder);
    let k = *k;
    cx.memo("pages-contents-rail", look, move |_, _, cx| {
        ticked(&ticks, cx, &k)
    })
}

fn ticked(ticks: &[(bool, u8)], cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let open = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.open_page.contents.open();
        cx.notify();
    });
    let ticks = ticks.iter().map(|(here, depth)| {
        div()
            .h(px(2.))
            .w(px(12. - 4. * f32::from((*depth).min(2))))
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
        .h_full()
        .px(space::SM)
        .pt(space::XL)
        .flex()
        .flex_col()
        .items_start()
        .gap(space::XS)
        .on_click(open)
        .children(ticks)
}

fn panel(id: &'static str, list: Memo, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    div()
        .id(id)
        .relative()
        .h_full()
        .bg(theme.surface_raised)
        .border_r_1()
        .border_color(theme.border)
        .shadow_md()
        .child(list)
}

fn over(list: Memo, width: Rems, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.open_page.contents.close();
        cx.notify();
    });
    panel("pages-contents-over", list, k)
        .w(width)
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
    use view::{design, px};

    use crate::doc::Doc;
    use crate::page_lines::Line;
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
        host.never::<view::methods::Query<identity_role::Contract>>();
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
        cx.simulate_click("pages-contents-4");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert_eq!(view.open_page.contents.chosen, Some(4));
            assert_eq!(view.open_page.reveal.map(|(row, _)| row), Some(4));
        });
        cx.simulate_resize(1000., 1000.);
        cx.run_until_parked();
        assert!(cx.find("pages-contents").is_none());
        assert!(cx.find("pages-contents-rail").is_some());
        cx.simulate_click("pages-contents-rail");
        cx.run_until_parked();
        assert!(cx.find("pages-contents-over").is_some());
        assert!(over_the_page(&cx));
        cx.simulate_click("pages-contents-2");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert_eq!(view.open_page.contents.chosen, Some(2));
            assert!(!view.open_page.contents.floats());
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
        let before = cx.update(&pages, |view, _, _| (view.open_page.focus, words_of(view)));
        cx.simulate_dismiss("pages-page");
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            assert!(!view.open_page.contents.floats());
            assert_eq!(view.open_page.contents.chosen, None);
            assert_eq!(view.open_page.focus.row(), None);
            assert!(view.open_page.selected.is_empty());
            assert_eq!((view.open_page.focus, words_of(view)), before);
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
            view.open_page.contents.open();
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
            assert_eq!(view.open_page.contents.chosen, Some(5));
            assert!(!view.open_page.contents.floats());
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
        cx.update(&pages, |view, _, _| {
            assert!(!view.open_page.contents.floats())
        });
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
            assert_eq!(view.open_page.contents.chosen, Some(4));
            assert_eq!(view.open_page.reveal.map(|(row, _)| row), Some(4));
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
    fn a_heading_keeps_its_height_in_contents_longer_than_their_pane() {
        let mut cx = TestAppContext::new();
        opened(&mut cx, 1800.);
        for heading in ["pages-contents-2", "pages-contents-4", "pages-contents-5"] {
            assert_eq!(cx.style(heading).flex_shrink, Some(0.), "{heading}");
        }
    }

    fn width_of(cx: &TestAppContext, key: &str) -> Option<view::Length> {
        cx.style(key).size.width
    }

    #[test]
    fn unfolded_contents_keep_to_the_margin_where_it_holds_them() {
        let widths = [
            (1168., 224.),
            (1300., 290.),
            (1000., design::width::SIDE as f32),
        ];
        for (pane, width) in widths {
            let mut cx = TestAppContext::new();
            opened(&mut cx, pane);
            mouse_moves_on_the_rail(&mut cx);
            let width = Some(view::design::rem(f64::from(width)).into());
            assert_eq!(width_of(&cx, "pages-contents-peek"), width, "{pane}");
            assert_eq!(width_of(&cx, "pages-contents-edge"), width, "{pane}");
            cx.simulate_click("pages-contents-2");
            cx.simulate_click("pages-contents-rail");
            cx.run_until_parked();
            assert_eq!(width_of(&cx, "pages-contents-over"), width, "{pane}");
        }
    }

    #[test]
    fn a_heading_pressed_goes_to_the_top_though_it_was_on_the_screen() {
        let mut cx = TestAppContext::new();
        let pages = opened(&mut cx, 1000.);
        cx.simulate_click("pages-contents-rail");
        cx.run_until_parked();
        cx.simulate_click("pages-contents-4");
        cx.run_until_parked();
        let top = cx.update(&pages, |view, _, _| {
            let drawn = view.open_page.listed.drawn()?;
            let at = drawn.state.logical_scroll_top();
            Some((drawn.laid.lines[at.item_ix], at.offset_in_item))
        });
        assert_eq!(top, Some((Line::Block(4), px(0.))));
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
        cx.update(&pages, |view, _, _| {
            assert!(view.open_page.contents.floats())
        });
    }
}
