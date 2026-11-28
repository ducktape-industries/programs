//! A page's discussion beside it: each discussed block's newest thread in one timeline, oldest
//! first and kept at its newest; a thread's replies open its box under its block, the page's own
//! under its title, and a thread whose block is gone shows as on a removed block with none to open.
use pages::{BlockId, Threaded};
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::talk::{self, Message};
use crate::comments::Pinned;
use crate::{Cx, Kit, Pages, Side, words};

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    div()
        .id("pages-discussion")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head(cx, k))
        .child(timeline(view, cx, k))
}

fn head(cx: Cx, k: &Kit) -> Div {
    let close =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Discussion, cx));
    let page = cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_discussion(pages::TITLE, window, cx)
    });
    div()
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .child(words::DISCUSSION),
        )
        .child(design::icon_button(
            "pages-discussion-page",
            design::icon("message-square-plus", k.ladder.icon_row),
            words::COMMENT_ON_PAGE,
            &k.ladder,
            &k.theme,
            page,
        ))
        .when(!k.ladder.touch, |head| {
            head.child(design::icon_button(
                "pages-discussion-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &k.theme,
                close,
            ))
        })
}

fn timeline(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let threads = view.timeline();
    let keys: Vec<String> = (threads.iter())
        .map(|threaded| format!("thread-{}", threaded.thread.thread))
        .collect();
    let state = view.talk.feed.rows(&keys);
    let mut rows: Vec<Option<AnyElement>> = (threads.iter().zip(&keys))
        .map(|(threaded, key)| Some(row(view, threaded, key, cx, k)))
        .collect();
    match rows.is_empty() {
        true => div()
            .flex_1()
            .p(space::MD)
            .child(design::quiet(words::NOTHING_SAID, &k.theme))
            .into_any_element(),
        false => list("pages-discussion-feed", state, move |at, _, _| {
            (rows.get_mut(at).and_then(Option::take)).unwrap_or_else(|| div().into_any_element())
        })
        .flex_1()
        .into_any_element(),
    }
}

fn row(view: &Pages, threaded: &Threaded, key: &str, cx: Cx, k: &Kit) -> AnyElement {
    let block = threaded.thread.block;
    let replies = threaded.thread.notes.saturating_sub(1);
    let (target, replies) = match view.pinned(block) {
        Pinned::Row(label) => (
            block_link(block, label, key, cx, k),
            Some(open_replies(block, replies, key, cx, k)),
        ),
        Pinned::Gone => (
            removed(key),
            (replies > 0).then(|| replied(replies, key, k)),
        ),
    };
    let on = on_line(target, threaded.resolved, key, k);
    let said = Message::of(key.to_owned(), &threaded.opening);
    let said = talk::message(view, said, Some(on.into_any_element()), replies, cx, k);
    div()
        .id(ElementId::Name(key.to_owned().into()))
        .px(space::MD)
        .py(space::SM)
        .child(said)
        .into_any_element()
}

fn open_replies(block: BlockId, replies: u64, key: &str, cx: Cx, k: &Kit) -> AnyElement {
    let open = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_discussion(block, window, cx)
    });
    let replies = words::replies(replies);
    div()
        .id(ElementId::Name(format!("{key}-replies").into()))
        .role(Role::Button)
        .focusable()
        .cursor_pointer()
        .aria_label(replies.clone())
        .text_size(design::text::SECONDARY)
        .text_color(k.theme.link)
        .on_click(open)
        .child(replies)
        .into_any_element()
}

fn replied(replies: u64, key: &str, k: &Kit) -> AnyElement {
    div()
        .id(ElementId::Name(format!("{key}-replied").into()))
        .text_size(design::text::SECONDARY)
        .text_color(k.theme.muted)
        .child(words::replies(replies))
        .into_any_element()
}

fn block_link(block: BlockId, label: String, key: &str, cx: Cx, k: &Kit) -> Stateful<Div> {
    let reveal = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.reveal_block(block);
        cx.notify();
    });
    div()
        .id(ElementId::Name(format!("{key}-block").into()))
        .min_w_0()
        .truncate()
        .cursor_pointer()
        .role(Role::Link)
        .focusable()
        .text_color(k.theme.link)
        .on_click(reveal)
        .child(label)
}

fn removed(key: &str) -> Stateful<Div> {
    div()
        .id(ElementId::Name(format!("{key}-removed").into()))
        .min_w_0()
        .truncate()
        .child(words::REMOVED_BLOCK)
}

fn on_line(target: Stateful<Div>, resolved: bool, key: &str, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    div()
        .id(ElementId::Name(format!("{key}-on").into()))
        .flex()
        .items_center()
        .gap(space::XS)
        .min_w_0()
        .pl(space::SM)
        .border_l_2()
        .border_color(theme.border_strong)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(words::ON)
        .child(target)
        .when(resolved, |on| {
            on.child(design::badge(
                ElementId::Name(format!("{key}-resolved").into()),
                words::RESOLVED,
                &k.ladder,
                theme.success,
                theme.success_soft,
            ))
        })
}

#[cfg(test)]
mod tests {
    use pages::{BlockId, Note, Thread, Threaded};
    use view::prelude::*;
    use view::testing::TestAppContext;

    use crate::comments::Pinned;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};
    use crate::{Pages, Side};

    pub(super) fn page() -> pages::Page {
        pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        }
    }

    fn tree() -> Tree {
        let block = |id, kind, text: &str, pos| pages::Block {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 17,
        };
        Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(5, pages::Kind::Paragraph, "the block still here", 2),
        ])
    }

    fn on(thread: u64, block: BlockId, notes: u64) -> Threaded {
        Threaded {
            thread: Thread {
                thread,
                block,
                by: 17,
                height: thread,
                notes,
            },
            resolved: false,
            opening: Note {
                n: 1,
                by: 17,
                height: thread,
                time: None,
                text: "why".to_owned(),
                marks: Vec::new(),
            },
        }
    }

    #[test]
    fn a_thread_whose_block_is_gone_lists_as_on_a_removed_block_with_nothing_to_open() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
            view.side = Side::Discussion;
            view.talk.threads = Loadable::Ready(vec![on(1, 5, 2), on(2, 21, 2), on(3, 22, 1)]);
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(&pages, |view, _, _| {
            let pinned = view.pinned(5);
            assert_eq!(pinned, Pinned::Row("the block still here".to_owned()));
            assert_eq!(view.pinned(21), Pinned::Gone);
        });
        assert!(cx.find("thread-1-block").is_some());
        assert!(cx.find("thread-1-replies").is_some());
        assert!(cx.find("thread-1-removed").is_none());
        assert!(cx.find("thread-2-removed").is_some());
        assert!(cx.find("thread-2-block").is_none());
        assert!(cx.find("thread-2-replies").is_none());
        assert!(cx.find("thread-2-replied").is_some());
        assert!(cx.find("thread-3-removed").is_some());
        assert!(cx.find("thread-3-replied").is_none());
    }
}

#[cfg(test)]
mod box_tests {
    use pages::Note;
    use view::prelude::*;
    use view::testing::TestAppContext;

    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};
    use crate::{Opened, Pages};

    #[test]
    fn every_note_of_an_open_box_is_drawn_in_order_with_none_folded_away() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        let block = |id, kind, text: &str, pos| pages::Block {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 17,
        };
        let tree = Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(5, pages::Kind::Paragraph, "discussed", 2),
        ]);
        let notes: Vec<Note> = (0..6)
            .map(|n| Note {
                n,
                by: 17,
                height: n + 1,
                time: None,
                text: format!("note {n}"),
                marks: Vec::new(),
            })
            .collect();
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(super::tests::page(), Sync::of(1, 0, tree), 100));
            let opened = Opened {
                notes: Loadable::Ready(notes),
                ..Opened::default()
            };
            view.talk.open.insert(5, opened);
            cx.notify();
        });
        cx.run_until_parked();
        let texts = cx.texts();
        let at: Vec<Option<usize>> = (0..6)
            .map(|n| {
                texts
                    .iter()
                    .position(|text| text.contains(&format!("note {n}")))
            })
            .collect();
        assert!(at.iter().all(Option::is_some), "{texts:?}");
        assert!(at.windows(2).all(|pair| pair[0] < pair[1]), "{at:?}");
        assert!(cx.find("pages-talk-5-more").is_none());
    }
}
