//! A message's face, the box its network badge draws around it and a follow-up's empty face
//! column are one width, so the author's line and a follow-up's body start at the same edge.
use super::*;
use view::wire::Node;

#[test]
fn an_authors_face_its_badge_and_a_follow_ups_face_column_are_one_width() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = vec![row(1, 7, "hello"), row(2, 7, "and again")];
    let (cx, _view, _) = open_on(talk, |_| {});
    let face = cx.style("chat-message-m1-avatar").size.clone();
    let styles = cx.styles();
    let face_column = |message: &str| {
        let card = cx.node(&format!("chat-message-{message}-card"));
        let column = &card.children()[1];
        styles[column.style().expect("a styled face column")]
            .size
            .clone()
    };
    assert_eq!(face_column("m1"), face, "the badge is its face's own size");
    assert_eq!(
        face_column("m2").width,
        face.width,
        "a follow-up keeps the face's width empty"
    );
}

#[test]
fn an_authors_card_offers_send_message_only_while_a_program_keeps_rooms() {
    let (mut cx, _view, _) = opened();
    cx.simulate_click("chat-message-m2-avatar");
    cx.run_until_parked();
    assert!(cx.has_text("Send message"), "{:?}", cx.texts());
    cx.host().fills(rooms_trait::NAME, None);
    cx.run_until_parked();
    assert!(!cx.has_text("Send message"), "{:?}", cx.texts());
    assert!(cx.find("chat-card").is_some(), "the card stays open");
}

#[test]
fn a_computers_face_offers_its_profile_but_no_message() {
    for touch in [false, true] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = vec![row(1, 9, "hello")];
        let (mut cx, _view, _) = open_on(talk, |cx| {
            cx.simulate_touch(touch);
            let machine = identity::Account {
                control: identity::Control::Program {
                    script: None,
                    manager: 7,
                    category: identity::Category::Computer,
                    life: identity::Life::Active { keys: Vec::new() },
                },
                ..person(9, "machine-22b30b9c")
            };
            roster(cx, vec![machine, person(7, "eddy")]);
        });
        cx.simulate_click("chat-message-m1-avatar");
        cx.run_until_parked();
        assert!(cx.has_text("Open profile"), "{touch}: {:?}", cx.texts());
        assert!(!cx.has_text("Send message"), "{touch}: {:?}", cx.texts());
    }
}

#[test]
fn send_message_waits_for_who_the_author_is_and_opens_the_room_shared_with_their_network() {
    const AFAR: u64 = identity::FOREIGN | 9;
    for touch in [false, true] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = vec![row(1, AFAR, "hello")];
        let (mut cx, _view, _) = open_on(talk, |cx| {
            cx.simulate_touch(touch);
            cx.host().never::<Ask<Identity>>();
        });
        cx.simulate_click("chat-message-m1-avatar");
        cx.run_until_parked();
        assert!(cx.has_text("Open profile"), "{touch}: {:?}", cx.texts());
        assert!(!cx.has_text("Send message"), "{touch}: {:?}", cx.texts());
        let there = identity::Control::Foreign {
            link: 1,
            account: 17,
        };
        let chief = identity::Account {
            control: there,
            ..person(AFAR, "chief")
        };
        roster(&mut cx, vec![chief, person(7, "eddy")]);
        cx.host().answer_held::<Ask<Identity>>();
        cx.run_until_parked();
        cx.simulate_click(crate::ui::menu::card::SEND_MESSAGE);
        let room = ::chat::foreign_dm_channel_id(7, 17, 1);
        let link = ducklink::mint(&session().chain_id, ::chat::PROGRAM, &[&room]);
        let opened = cx.host().visited(view::methods::LinkPlace::Here);
        assert_eq!(opened, [link.expect("the session names a chain")]);
    }
}

#[test]
fn a_linked_networks_account_wears_what_its_network_says_it_is() {
    const AFAR: u64 = 9;
    let agent = identity::Being::Agent {
        standing: identity::Standing::Active,
    };
    let person = identity::Being::Person;
    let patterned = |face: &Node| matches!(face, Node::Svg { .. });
    for (said, letter) in [(None, Some("C")), (Some(agent), None), (Some(person), None)] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = vec![row(1, AFAR, "hello")];
        let (mut cx, _view, _) = open_on(talk, |cx| {
            let chief = identity::Face {
                being: said,
                kind: identity::Kind::Foreign {
                    link: 1,
                    account: 17,
                },
                ..super::person(AFAR, "chief").face()
            };
            let held = [chief, super::person(7, "eddy").face()];
            cx.host().handle::<Ask<Identity>>(move |query| {
                match identity::mock::found(&held, &query) {
                    Some(reply) => Ok(reply),
                    None => in_the_roster(&[], query),
                }
            });
        });
        cx.run_until_parked();
        let face = cx.node("chat-message-m1-avatar").children();
        assert_eq!(face.len(), 1, "{said:?}");
        assert_eq!(face[0].text(), letter, "{said:?}");
        assert_eq!(patterned(&face[0]), letter.is_none(), "{said:?}");
    }
}

#[test]
fn a_message_says_when_only_once_it_says_who() {
    for touch in [false, true] {
        let (mut cx, _view, _talk) = opened_with(|cx| {
            cx.simulate_touch(touch);
            cx.host().never::<Ask<Identity>>();
        });
        let head = "chat-message-m1-header";
        assert_eq!(cx.style(head).opacity, Some(0.), "touch: {touch}");
        roster(&mut cx, vec![person(7, "eddy"), person(8, "ada")]);
        cx.host().answer_held::<Ask<Identity>>();
        cx.run_until_parked();
        assert!(cx.has_text("eddy"), "touch: {touch}, {:?}", cx.texts());
        assert_eq!(cx.style(head).opacity, None, "touch: {touch}");
    }
}

#[test]
fn a_message_whose_author_could_not_be_read_still_says_when() {
    for touch in [false, true] {
        let (mut cx, _view, _talk) = opened_with(|cx| {
            cx.simulate_touch(touch);
            cx.host().never::<Ask<Identity>>();
        });
        let head = "chat-message-m1-header";
        assert_eq!(cx.style(head).opacity, Some(0.), "touch: {touch}");
        cx.host()
            .refuse::<Ask<Identity>>("unavailable", "identity is away");
        cx.host().answer_held::<Ask<Identity>>();
        cx.run_until_parked();
        assert_eq!(cx.style(head).opacity, None, "touch: {touch}");
    }
}
