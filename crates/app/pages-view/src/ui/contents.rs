//! The open page's contents in the empty space left of it: its headings and subheadings, each
//! going to its heading, the one being read marked; shown only where that margin has room.
use view::design::{self, space};
use view::prelude::*;

use super::talk::LANE_AND_CARD;
use crate::sections::{contents, reading};
use crate::{Cx, Kit, Pages, words};

pub(crate) fn shown(view: &Pages, k: &Kit) -> bool {
    let spare = super::pane_width(view) - super::blocks::column_w(view);
    let left = match super::blocks::card_beside(view, k).is_some() {
        true => (spare / 2.).min(spare - LANE_AND_CARD),
        false => spare / 2.,
    };
    left >= design::width::SIDE as f32
}

pub(crate) fn sensed(view: &Pages, block: u64, drawn: AnyElement, cx: Cx) -> AnyElement {
    let Some(page) = view.doc.as_ref().map(|doc| doc.page.id) else {
        return drawn;
    };
    let heard = cx.listener(move |view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        view.contents.heard_head(page, block, f32::from(bounds.origin.y));
        cx.notify();
    });
    sensor(ElementId::Name(format!("pages-head-{block}").into()), drawn)
        .w_full()
        .flex()
        .flex_col()
        .on_bounds(heard)
        .into_any_element()
}

pub(crate) fn sensed_content(view: &Pages, content: AnyElement, cx: Cx, k: &Kit) -> AnyElement {
    let page = view.doc.as_ref().map(|doc| doc.page.id);
    let Some(page) = page.filter(|_| shown(view, k)) else {
        return content;
    };
    let heard = cx.listener(move |view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        view.contents.heard_content(page, f32::from(bounds.origin.y));
        cx.notify();
    });
    sensor("pages-content", content)
        .w_full()
        .on_bounds(heard)
        .into_any_element()
}

pub(crate) fn column(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let doc = view.doc.as_ref()?;
    let entries = contents(&doc.rows);
    if entries.is_empty() | !shown(view, k) {
        return None;
    }
    let theme = k.theme;
    let read = reading(&entries, &view.contents, doc.page.id);
    let items = entries.into_iter().map(|entry| {
        let block = entry.block;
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
            .pl(match entry.level {
                1 => space::SM,
                _ => space::XL,
            })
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
    let list = div()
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
        .children(items);
    let heard = cx.listener(|view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        (view.contents).heard_view(f32::from(bounds.origin.y), f32::from(bounds.size.height));
        cx.notify();
    });
    Some(
        sensor("pages-contents-at", list)
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(design::widths::SIDE)
            .on_bounds(heard)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use view::testing::TestAppContext;

    use crate::Pages;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    fn doc() -> Doc {
        let block = |id, kind, text: &str, pos| pages::Block {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        let tree = Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(2, pages::Kind::Heading(1), "Problem", 2),
            block(3, pages::Kind::Paragraph, "words", 3),
            block(4, pages::Kind::Heading(2), "Detail", 4),
            block(5, pages::Kind::Heading(3), "Deeper", 5),
        ]);
        Doc::of(page, Sync::of(1, 0, tree), 100)
    }

    #[test]
    fn the_contents_stand_left_of_the_page_only_where_the_pane_has_room_and_go_to_a_heading() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(doc());
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("pages-contents").is_some());
        assert!(cx.find("pages-contents-2").is_some());
        assert!(cx.find("pages-contents-4").is_some());
        assert!(cx.find("pages-contents-5").is_none());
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
        assert!(cx.find("pages-head-2").is_none());
        assert!(cx.find("pages-content").is_none());
    }
}
