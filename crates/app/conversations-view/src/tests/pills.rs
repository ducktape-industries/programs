//! A mention picked into a draft turns into a pill the view draws, with the face of whom it names; one
//! read back with its draft stands still, and an app that draws no token keeps the name as text.
use super::seals::{elsewhere, lands};
use super::*;
use view::methods::{HostMethods, Hosted};
use view::wire::Node;

const ADA: &str = "<@8>";

fn draft() -> String {
    format!("draft-{}", place())
}

fn picks_ada(cx: &mut TestAppContext) {
    cx.simulate_input(&format!("{}/editor", draft()), "@ad");
    cx.run_until_parked();
    cx.simulate_click(&format!("{}/mention/{ADA}", draft()));
    cx.run_until_parked();
}

fn pills(cx: &TestAppContext) -> Vec<(String, Node)> {
    let Node::Field {
        drawn_tokens,
        children,
        ..
    } = cx.node(&format!("{}/editor", draft()))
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
