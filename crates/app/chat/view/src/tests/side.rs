//! A pane slides into its place beside the room as it opens and out of it as it shuts (`ui::side`),
//! while the room gives way to it at once.
use super::frame::thread_beside;
use super::*;
use view::design::{ARRIVE, LEAVE};
use view::testing::laid::{Place, laid};
use view::wire::Timing;
use view::wire::gpui::Visibility;

const THREAD: &str = "chat-thread";
const DETAILS: &str = "chat-details";
/// Where a pane stands, in widths of its own to the right of its place.
const IN_PLACE: f32 = 0.;
const PAST_THE_EDGE: f32 = 1.;

fn eases(cx: &TestAppContext, key: &str) -> Option<Timing> {
    let motion = cx.interactivity(key).motion.as_deref();
    let motion = motion.expect("the app knows where it stood");
    assert!(
        motion.enter.is_none(),
        "only what stood there is seen to move"
    );
    motion.change.clone()
}

/// Where the pane is and how it goes there. What is past the edge is heard and tabbed to no more, but
/// seen until it is there.
fn slides(cx: &TestAppContext, pane: &str) -> (f32, Option<Timing>) {
    let sliding = format!("{pane}-slides");
    let at = [IN_PLACE, PAST_THE_EDGE]
        .into_iter()
        .find(|at| cx.style(&sliding).inset.left == Some(view::relative(*at).into()))
        .expect("it is in place or past the edge");
    let goes = eases(cx, &sliding);
    let place = format!("{pane}-place");
    let hidden = cx.style(&place).visibility == Some(Visibility::Hidden);
    assert_eq!(hidden, at == PAST_THE_EDGE);
    let seen_for = goes.clone().filter(|_| hidden);
    assert_eq!(eases(cx, &place), seen_for, "open, it is seen at once");
    (at, goes)
}

fn beside_the_room() -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    cx.simulate_resize(1280., 800.);
    (cx, view)
}

#[test]
fn room_actions_are_unboxed_and_details_say_what_they_open() {
    fn is_unboxed(node: &view::wire::Node, styles: &view::wire::Styles) -> bool {
        node.style().is_none_or(|style| {
            let look = &styles[style];
            look.border_color.is_none() && look.background.is_none()
        }) && node
            .children()
            .iter()
            .all(|child| is_unboxed(child, styles))
    }
    let (mut cx, _) = beside_the_room();
    let details = "chat-room-details";
    assert!(cx.has_text("Details"));
    for key in [details, "chat-room-huddle"] {
        assert!(
            is_unboxed(cx.node(key), cx.styles()),
            "{key} has no resting plate"
        );
    }
    let action = cx.interactivity(details);
    assert_eq!(action.aria.label.as_deref(), Some("Channel details"));
    assert_eq!(action.aria.expanded, Some(false));
    assert!(action.focus_visible.is_some());
    cx.simulate_click(details);
    assert_eq!(cx.interactivity(details).aria.expanded, Some(true));
    assert!(cx.style(details).background.is_some());
    cx.simulate_resize(640., 800.);
    assert!(
        !cx.has_text("Details"),
        "the remaining room pane, not the window, is narrow"
    );
    assert!(cx.interactivity(details).tooltip.is_some());
    cx.simulate_click("chat-details-close");
    assert_eq!(cx.interactivity(details).aria.expanded, Some(false));
    assert!(cx.has_text("Details"), "the room has its width back");
    assert!(is_unboxed(cx.node(details), cx.styles()));
}

#[test]
fn a_thread_slides_in_as_it_opens_and_out_with_its_head_as_it_shuts() {
    let (mut cx, _) = beside_the_room();
    assert_eq!(slides(&cx, THREAD), (PAST_THE_EDGE, None));
    for escape in [true, false] {
        thread_beside(&mut cx, 2);
        assert_eq!(slides(&cx, THREAD), (IN_PLACE, Some(ARRIVE)));
        thread_beside(&mut cx, 3);
        let stands = (IN_PLACE, Some(ARRIVE));
        assert_eq!(slides(&cx, THREAD), stands, "another thread moves nothing");
        if escape {
            cx.simulate_key_down("chat-thread-pane", "escape");
        } else {
            cx.simulate_click("chat-thread-close");
        }
        cx.run_until_parked();
        assert_eq!(slides(&cx, THREAD), (PAST_THE_EDGE, Some(LEAVE)));
        for left in ["chat-thread-header", "chat-thread-frame"] {
            assert!(cx.find(left).is_some(), "{left} slides out with it");
        }
    }
}

#[test]
fn details_slide_as_a_thread_does_and_what_they_held_is_drawn_until_they_are_out() {
    let (mut cx, _) = beside_the_room();
    cx.simulate_click("chat-room-details");
    assert_eq!(slides(&cx, DETAILS), (IN_PLACE, Some(ARRIVE)));
    let motion = cx.interactivity("chat-details-pane").motion.as_deref();
    let exit = motion.and_then(|motion| motion.exit.as_ref());
    assert_eq!(exit.map(|exit| &exit.timing), Some(&LEAVE));
    cx.simulate_click("chat-details-close");
    assert!(cx.find("chat-details-pane").is_none());
    assert_eq!(slides(&cx, DETAILS), (PAST_THE_EDGE, Some(LEAVE)));
}

#[test]
fn a_room_that_comes_with_its_thread_or_goes_with_it_slides_nothing() {
    let (mut cx, view) = beside_the_room();
    let choose = |cx: &mut TestAppContext| {
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send("dm-7-8".to_owned());
        cx.run_until_parked();
    };
    choose(&mut cx);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("general/message:2/2".to_owned());
    cx.run_until_parked();
    assert_eq!(beside(&mut cx, &view), Some(2));
    assert_eq!(slides(&cx, THREAD), (IN_PLACE, None));
    choose(&mut cx);
    assert_eq!(slides(&cx, THREAD), (PAST_THE_EDGE, None));
}

#[test]
fn a_pane_that_takes_the_place_of_another_stands_there_at_once() {
    let (mut cx, _) = beside_the_room();
    thread_beside(&mut cx, 2);
    cx.simulate_click("chat-room-details");
    assert_eq!(slides(&cx, THREAD), (PAST_THE_EDGE, None));
    assert_eq!(slides(&cx, DETAILS), (IN_PLACE, None));
    cx.simulate_click("chat-details-close");
    assert_eq!(slides(&cx, DETAILS), (PAST_THE_EDGE, None));
    assert_eq!(slides(&cx, THREAD), (IN_PLACE, None));
}

#[test]
fn the_room_gives_way_at_once_and_the_pane_is_as_wide_out_of_sight_as_in_it() {
    let (mut cx, view) = beside_the_room();
    cx.update(&view, |chat, _, cx| {
        chat.layout.thread = 900.;
        cx.notify();
    });
    for (width, pane) in [(1920., 900.), (1044., 704.)] {
        cx.simulate_resize(width, 800.);
        thread_beside(&mut cx, 2);
        let places = |cx: &TestAppContext| -> [Place; 2] {
            let root = cx.find("chat-root").expect("the panes are drawn");
            let laid = laid(root, cx.styles(), width);
            let place = |key| laid.place(key).expect("it is drawn");
            [place("chat-room"), place("chat-thread-place")]
        };
        let [room, open] = places(&cx);
        assert_eq!(
            (room.right, open.left, open.right),
            (width - pane - 1., width - pane, width)
        );
        cx.simulate_click("chat-thread-close");
        let [room, shut] = places(&cx);
        assert_eq!(room.right, width);
        assert_eq!((shut.left, shut.right), (open.left, open.right));
    }
}

#[test]
fn a_drag_of_its_edge_sizes_the_place_of_the_pane_which_stands_still_in_it() {
    fn beside_the_handle(node: &wire::Node) -> Option<&wire::Node> {
        let children = node.children();
        let is_handle = |node: &wire::Node| matches!(node, wire::Node::ResizeHandle { .. });
        let at = children.iter().position(is_handle);
        at.map(|at| &children[at + 1])
            .or_else(|| children.iter().find_map(beside_the_handle))
    }
    let (mut cx, _) = beside_the_room();
    thread_beside(&mut cx, 2);
    let sized = beside_the_handle(cx.root()).and_then(wire::Node::key);
    assert_eq!(
        sized,
        Some("chat-thread-place"),
        "the app sizes what is next to the handle"
    );
    cx.simulate_drag("chat-thread-resize", -100., 0.);
    assert_eq!(slides(&cx, THREAD), (IN_PLACE, Some(ARRIVE)), "as it was");
    assert_eq!(
        cx.style("chat-thread-place").size.width,
        Some(px(430.).into())
    );
}
