//! A mention is one pill with the face of whom it names, in a draft and in what was posted, wherever
//! either names an account; an app that cannot draw it keeps the name as text. One read back with its
//! draft stands still, and `@everyone` is offered as it is typed.
use super::kept_drafts::another_pane;
use super::seals::{elsewhere, lands};
use super::threads::room_of;
use super::*;
use crate::composer::Target;
use conversations_contract::{Block, Mark, Span, parse_message};
use identity::Known;
use view::methods::{BlobGet, HostMethods, Hosted, LinkPlace, LinkVisit};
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

fn hosted_below(cx: &mut TestAppContext, level: u32) {
    cx.host().handle::<HostMethods>(move |()| {
        let kinds = view::methods::ALL.iter().map(|kind| (*kind).to_owned());
        Ok(Hosted {
            level: level - 1,
            kinds: kinds.collect(),
        })
    });
}

fn said(body: &str) -> Talk {
    of_blocks(parse_message(body))
}

fn of_blocks(blocks: Vec<Block>) -> Talk {
    let talk = Talk::new();
    talk.rows.borrow_mut()[0].blocks = blocks;
    talk
}

fn told_of_ada() -> Vec<Block> {
    vec![Block::Notice(conversations::Notice {
        kind: "page".into(),
        group: "pages".into(),
        subject: "Edited".into(),
        link: None,
        status: conversations::message::Status::Note,
        detail: String::new(),
        concerns: vec![8],
    })]
}

pub(super) fn drawn_over(node: &Node) -> Vec<(String, Node)> {
    let own = match node {
        Node::RichText {
            text,
            drawn_ranges,
            children,
            ..
        } => {
            let words = drawn_ranges.iter().map(|range| text[range.clone()].into());
            words.zip(children.iter().cloned()).collect()
        }
        _ => Vec::new(),
    };
    let below = node.children().iter().flat_map(drawn_over);
    own.into_iter().chain(below).collect()
}

fn posted(cx: &TestAppContext) -> Vec<(String, Node)> {
    drawn_over(cx.node("chat-message-m1-place"))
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
    let (mut cx, _view, _) = opened_with(|cx| hosted_below(cx, view::wire::DRAWN_TOKEN_LEVEL));
    picks_ada(&mut cx);
    assert!(pills(&cx).is_empty());
    let text = cx.field_text(&format!("{}/editor", draft()));
    assert_eq!(text.as_deref(), Some("@ada "));
}

#[test]
fn a_posted_mention_is_a_pill_that_stands_over_its_words_and_still_presses_through() {
    for touch in [false, true] {
        let (mut cx, _view, _) = open_on(said("hi <@8>, look"), |_| {});
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let drawn = posted(&cx);
        let [(over, pill)] = drawn.as_slice() else {
            panic!("one pill: {drawn:?}")
        };
        assert_eq!(over, "@ada");
        assert!(says(pill, "ada") && !moves(pill));
        assert!(cx.has_text("hi @ada, look"), "{:?}", cx.texts());
        cx.host().handle::<LinkVisit>(|_| Ok(()));
        cx.simulate_rich_click("chat-message-m1-block-0", 0);
        cx.run_until_parked();
        let opened = cx.host().visited(LinkPlace::Here);
        assert_eq!(opened, ["duck://testnet-0a1b2c3d/identity/8"]);
    }
}

#[test]
fn a_pressed_mention_opens_the_screen_of_whichever_program_keeps_accounts() {
    let (mut cx, _view, _) = open_on(said("hi <@8>, look"), |cx| {
        cx.host().fills(abi::role::IDENTITY, Some("acme/people"));
        roster(cx, vec![person(7, "eddy"), person(8, "ada")]);
    });
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.simulate_rich_click("chat-message-m1-block-0", 0);
    cx.run_until_parked();
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, ["duck://testnet-0a1b2c3d/@acme/people/8"]);
}

#[test]
fn a_posted_pill_stands_wherever_an_account_is_named_and_nowhere_else() {
    let body = "# <@8> says\n\n| who |\n|---|\n| <@7> |\n\n- <@8>\n\n> <@7>\n\n@everyone `<@8>`";
    for touch in [false, true] {
        let (mut cx, _view, _) = open_on(said(body), |_| {});
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let over: Vec<_> = posted(&cx).into_iter().map(|(over, _)| over).collect();
        assert_eq!(over, ["@ada", "@eddy", "@ada", "@eddy"]);
    }
}

#[test]
fn a_posted_pill_is_drawn_again_once_its_face_comes() {
    fn is_pictured(node: &Node) -> bool {
        matches!(node, Node::Image { .. }) || node.children().iter().any(is_pictured)
    }
    for blocks in [parse_message("hi <@8>"), told_of_ada()] {
        let (mut cx, _view, _) = open_on(of_blocks(blocks), |cx| {
            let ada = Known {
                avatar: Some(program::abi::BlobId::Sha256([8; 32])),
                ..Known::of(&super::person(8, "ada"))
            };
            let held = [ada, Known::of(&super::person(7, "eddy"))];
            cx.host().handle::<Ask<Identity>>(move |query| {
                identity_saying(query, |asked| identity_role::mock::found(&held, asked))
            });
            cx.host().never::<BlobGet>();
        });
        assert!(!is_pictured(&posted(&cx)[0].1));
        cx.host()
            .handle::<BlobGet>(|_| Ok(Some(super::attachments::png(96, 96))));
        cx.host().answer_held::<BlobGet>();
        cx.run_until_parked();
        assert!(is_pictured(&posted(&cx)[0].1));
    }
}

#[test]
fn a_custom_emoji_stands_over_its_name_whatever_else_the_line_holds() {
    for (body, over) in [
        ("hi :partyduck: there", vec![":partyduck:"]),
        ("hi :partyduck: <@8>", vec![":partyduck:", "@ada"]),
        ("`:partyduck:` it is", vec![]),
    ] {
        for touch in [false, true] {
            let talk = said(body);
            talk.emojis.borrow_mut().push(conversations::Emoji {
                name: "partyduck".into(),
                image: program::abi::BlobId::Sha256([1; 32]),
                added_by: Principal::Account(7),
                added_at: 0,
            });
            let (mut cx, _view, _) = open_on(talk, |_| {});
            cx.simulate_touch(touch);
            cx.run_until_parked();
            let drawn: Vec<_> = posted(&cx).into_iter().map(|(words, _)| words).collect();
            assert_eq!(drawn, over, "{body}");
        }
    }
}

#[test]
fn find_shows_on_the_pill_whose_name_it_found() {
    let at_ada = Span {
        text: "@ada".into(),
        marks: vec![Mark::Mention(Principal::Account(8))],
    };
    let blocks = vec![Block::Paragraph(vec![
        Span::plain("hi "),
        at_ada,
        Span::plain(", look"),
    ])];
    for (typed, is_the_name) in [("ada", true), ("look", false)] {
        let (mut cx, view, _) = open_on(of_blocks(blocks.clone()), |_| {});
        let theme = cx.update(&view, |_, _, cx| *cx.global::<Theme>());
        let ground = |cx: &TestAppContext| {
            let fill = cx.style("ground").background.as_ref()?;
            fill.color()?.as_solid()
        };
        assert_ne!(ground(&cx), Some(theme.warning_soft));
        let editor = format!("{}/editor", draft());
        cx.simulate_focus(&editor);
        cx.simulate_key_down(&editor, "ctrl-f");
        cx.run_until_parked();
        cx.simulate_input(crate::find::FIELD, typed);
        cx.run_until_parked();
        view.read(|chat| assert_eq!(chat.find_current(), Some(1)));
        assert_eq!(ground(&cx) == Some(theme.warning_soft), is_the_name);
    }
}

#[test]
fn an_app_that_draws_nothing_over_a_text_keeps_a_posted_name_as_text() {
    let (cx, _view, _) = open_on(said("hi <@8>"), |cx| {
        hosted_below(cx, view::wire::DRAWN_RANGE_LEVEL)
    });
    assert!(posted(&cx).is_empty());
    assert!(cx.has_text("hi @ada"));
}
