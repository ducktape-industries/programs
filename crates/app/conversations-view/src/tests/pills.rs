//! A mention picked into a draft turns into a pill the view draws, with the face of whom it names; one
//! read back with its draft stands still, a draft may name several people wherever it is written, and
//! an app that draws no token keeps the name as text. `@everyone` is offered as it is typed.
use super::kept_drafts::another_pane;
use super::seals::{elsewhere, lands};
use super::threads::room_of;
use super::*;
use crate::composer::Target;
use conversations_contract::parse_message;
use view::methods::{HostMethods, Hosted};
use view::wire::Node;

const ADA: &str = "<@8>";
const EDDY: &str = "<@7>";

fn draft() -> String {
    format!("draft-{}", place())
}

fn picks_ada(cx: &mut TestAppContext) {
    picks_ada_in(cx, &draft());
}

fn picks_ada_in(cx: &mut TestAppContext, draft: &str) {
    cx.simulate_input(&format!("{draft}/editor"), "@ad");
    cx.run_until_parked();
    cx.simulate_click(&format!("{draft}/mention/{ADA}"));
    cx.run_until_parked();
}

#[derive(Clone, Copy)]
enum Picks {
    ByKey,
    ByClick,
}

fn picks_ada_and_eddy(cx: &mut TestAppContext, draft: &str, second: Picks) {
    picks_ada_in(cx, draft);
    let editor = format!("{draft}/editor");
    cx.simulate_input(&editor, "@ada @ed");
    cx.run_until_parked();
    match second {
        Picks::ByKey => cx.simulate_field_key(&editor, "enter"),
        Picks::ByClick => cx.simulate_click(&format!("{draft}/mention/{EDDY}")),
    }
    cx.run_until_parked();
}

fn draws_ada_and_eddy(cx: &TestAppContext, draft: &str) {
    let text = cx.field_text(&format!("{draft}/editor"));
    assert_eq!(text.as_deref(), Some("@ada @eddy "));
    let drawn = pills_in(cx, draft);
    let [(eddy, his), (ada, hers)] = drawn.as_slice() else {
        panic!("two pills: {drawn:?}")
    };
    assert_eq!([eddy.as_str(), ada.as_str()], [EDDY, ADA]);
    assert!(says(his, "eddy") && says(hers, "ada"));
}

fn opens_a_thread(cx: &mut TestAppContext, view: &Entity<Conversation>) -> Target {
    lands(cx, &Address::of(a_page()));
    cx.update(view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    Target::Post {
        channel: room_of(view),
        thread: Some(2),
    }
}

fn pills(cx: &TestAppContext) -> Vec<(String, Node)> {
    pills_in(cx, &draft())
}

fn pills_in(cx: &TestAppContext, draft: &str) -> Vec<(String, Node)> {
    let Node::Field {
        drawn_tokens,
        children,
        ..
    } = cx.node(&format!("{draft}/editor"))
    else {
        panic!("a field")
    };
    let drawn = drawn_tokens.iter().cloned();
    drawn.zip(children.iter().cloned()).collect()
}

fn says(node: &Node, name: &str) -> bool {
    let own = matches!(node, Node::Text(text) if text.content == name);
    own || node.children().iter().any(|child| says(child, name))
}

fn moves(node: &Node) -> bool {
    let own = node.interactivity().and_then(|own| own.motion.as_deref());
    own.is_some_and(|motion| motion.enter.is_some()) || node.children().iter().any(moves)
}

#[test]
fn a_picked_mention_turns_into_a_pill_and_stands_once_its_draft_is_read_back() {
    for touch in [false, true] {
        let (mut cx, _view, _) = opened();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(pills(&cx).is_empty());
        picks_ada(&mut cx);
        let drawn = pills(&cx);
        let [(id, pill)] = drawn.as_slice() else {
            panic!("one pill: {drawn:?}")
        };
        assert_eq!(id, ADA);
        assert!(says(pill, "ada") && moves(pill));
        lands(&mut cx, &elsewhere());
        lands(&mut cx, &at());
        let drawn = pills(&cx);
        let [(_, pill)] = drawn.as_slice() else {
            panic!("one pill: {drawn:?}")
        };
        assert!(says(pill, "ada") && !moves(pill));
    }
}

#[test]
fn everyone_is_offered_once_typed_and_below_the_people() {
    let (mut cx, view, _) = opened();
    let offered = |typed: &str| -> Vec<String> {
        let choices = view.read(|chat| chat.naming_choices('@', typed));
        let found = crate::composer::matching_choices(&choices, '@', typed);
        found.iter().map(|choice| choice.token.clone()).collect()
    };
    let everyone = "@everyone".to_owned();
    let bare = offered("");
    assert!(bare.contains(&"@all".to_owned()) && !bare.contains(&everyone));
    let named = offered("e");
    assert!(named.contains(&EDDY.to_owned()));
    assert_eq!(named.last(), Some(&everyone));
    let editor = format!("{}/editor", draft());
    cx.simulate_input(&editor, "@ev");
    cx.run_until_parked();
    cx.simulate_click(&format!("{}/mention/{everyone}", draft()));
    cx.run_until_parked();
    assert_eq!(cx.field_text(&editor).as_deref(), Some("@everyone "));
}

#[test]
fn a_draft_that_names_two_people_draws_both_and_opens_again_with_them() {
    for touch in [false, true] {
        for second in [Picks::ByKey, Picks::ByClick] {
            let (mut cx, _view, talk) = opened();
            cx.simulate_touch(touch);
            cx.run_until_parked();
            picks_ada_and_eddy(&mut cx, &draft(), second);
            draws_ada_and_eddy(&cx, &draft());
            lands(&mut cx, &elsewhere());
            lands(&mut cx, &at());
            draws_ada_and_eddy(&cx, &draft());
            let (mut next, _view, _talk) = another_pane(&cx, talk, 1);
            next.simulate_touch(touch);
            next.run_until_parked();
            draws_ada_and_eddy(&next, &draft());
        }
    }
}

#[test]
fn a_reply_that_names_two_people_is_kept_with_its_thread_and_goes() {
    for second in [Picks::ByKey, Picks::ByClick] {
        let (mut cx, view, talk) = opened();
        let reply = opens_a_thread(&mut cx, &view).key();
        picks_ada_and_eddy(&mut cx, &reply, second);
        draws_ada_and_eddy(&cx, &reply);
        let (mut next, view, talk) = another_pane(&cx, talk, 1);
        let target = opens_a_thread(&mut next, &view);
        draws_ada_and_eddy(&next, &target.key());
        next.simulate_click(&format!("{}/send", target.key()));
        next.run_until_parked();
        let thread = crate::place::in_thread(target.channel(), Some(2));
        let said = parse_message(&format!("{ADA} {EDDY}"));
        assert!(talk.posted.borrow().iter().any(|op| matches!(
            op, conversations::Op::Post { at, blocks, .. } if *at == thread && *blocks == said
        )));
        assert!(pills_in(&next, &target.key()).is_empty());
    }
}

#[test]
fn a_message_that_names_two_people_is_edited_with_both_drawn() {
    let talk = Talk::new();
    talk.rows.borrow_mut()[0].blocks = parse_message(&format!("{ADA} {EDDY} look"));
    let (mut cx, view, _) = open_on(talk, |_| {});
    cx.update(&view, |chat, window, cx| {
        let (editing, at) = (crate::Mode::Editing, crate::Spot::Keys);
        chat.open_menu(Pane::Timeline, 1, editing, at, window, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let edit = view.read(|chat| chat.editing().expect("a message being edited"));
    assert_eq!(pills_in(&cx, &edit.key()).len(), 2);
}

#[test]
fn an_app_that_draws_no_token_keeps_the_name_as_text() {
    let (mut cx, _view, _) = opened_with(|cx| {
        cx.host().handle::<HostMethods>(|()| {
            let kinds = view::methods::ALL.iter().map(|kind| (*kind).to_owned());
            Ok(Hosted {
                level: view::wire::DRAWN_TOKEN_LEVEL - 1,
                kinds: kinds.collect(),
            })
        });
    });
    picks_ada(&mut cx);
    assert!(pills(&cx).is_empty());
    let text = cx.field_text(&format!("{}/editor", draft()));
    assert_eq!(text.as_deref(), Some("@ada "));
}
