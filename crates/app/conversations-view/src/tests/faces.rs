//! A message's face, the box its network badge draws around it and a follow-up's empty face
//! column are one width, so the author's line and a follow-up's body start at the same edge.
use super::*;
use identity::{Kind, Known, Nature, Standing};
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
fn a_picture_opened_from_the_card_fills_its_surface_as_the_pane_turns() {
    use view::methods::{BlobGet, FrameLayout, Framing, FramingGiven};
    use view::testing::laid::laid_within;
    use view::wire::FullBleed;

    for (touch, fit) in [(true, false), (false, false), (true, true), (false, true)] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = vec![row(1, 9, "hello")];
        let (mut cx, _view, _) = open_on(talk, |cx| {
            cx.simulate_touch(touch);
            cx.simulate_resize(390., 844.);
            let mut author = person(9, "Clara Alvarez");
            author.card.avatar = Some(files::BlobId::Sha256([8; 32]));
            roster(cx, vec![author, person(7, "Lee")]);
            cx.host()
                .handle::<BlobGet>(|_| Ok(Some(attachments::png(512, 512))));
        });
        let overlay = match fit {
            true => {
                cx.host().stream::<FramingGiven>().send(Framing {
                    given: conversations::frame::encode(&conversations::frame::Given::default()),
                    layout: FrameLayout::Fit,
                    ..Framing::default()
                });
                cx.run_until_parked();
                "chat-picture-overlay-modal"
            }
            false => crate::ui::attachment::WHOLE_OVERLAY,
        };
        cx.simulate_click("chat-message-m1-avatar");
        cx.run_until_parked();
        cx.simulate_click("chat-card-picture");
        cx.run_until_parked();
        assert!(cx.find("chat-card").is_none());
        let stage = &cx.node(overlay).children()[1];
        assert_eq!(stage.key(), Some("chat-picture/stage"));
        let mark = stage.interactivity().unwrap().full_bleed;
        assert_eq!(mark, Some(FullBleed { dark: true }));
        let panes = match fit {
            true => [(390., 250., 202.), (390., 400., 342.), (390., 300., 252.)],
            false => [(390., 844., 342.), (844., 390., 342.), (1440., 900., 512.)],
        };
        for (width, height, side) in panes {
            if !fit {
                cx.simulate_resize(width, height);
                cx.run_until_parked();
            }
            let layer = (width, height);
            let laid = laid_within(cx.node(overlay), cx.styles(), layer);
            let room = laid.place("chat-picture/room").unwrap();
            let origin = (room.left, room.top);
            cx.simulate_bounds("chat-picture/room", origin, (room.width(), room.height()));
            cx.run_until_parked();
            let laid = laid_within(cx.node(overlay), cx.styles(), layer);
            let surface = laid.place("chat-picture").unwrap();
            assert_eq!((surface.width(), surface.height()), (side, side));
            assert_eq!(laid.place("chat-picture/image"), Some(surface));
            assert!(surface.left >= room.left && surface.right <= room.right);
            assert!(surface.top >= room.top && surface.bottom <= room.bottom);
        }
        assert!(cx.style("chat-picture").background.is_some());
        let fill = cx.style(overlay).background.as_ref().unwrap();
        let ground = cx.style("chat-picture/stage").background.as_ref().unwrap();
        assert_eq!(ground, fill);
        assert_eq!(fill.color().unwrap().as_solid().unwrap().a, 1.);
        match fit {
            true => cx.simulate_click("chat-picture/outside"),
            false => cx.simulate_dismiss(overlay),
        }
        cx.run_until_parked();
        assert!(cx.find("chat-picture").is_none());
    }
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
    let agent = Nature::Agent {
        standing: Standing::Active,
    };
    let person = Nature::Person;
    let patterned = |face: &Node| matches!(face, Node::Svg { .. });
    for (said, letter) in [(None, Some("C")), (Some(agent), None), (Some(person), None)] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = vec![row(1, AFAR, "hello")];
        let (mut cx, _view, _) = open_on(talk, |cx| {
            let there = Kind::Foreign {
                link: 1,
                account: 17,
            };
            let chief = Known {
                nature: said.as_ref().map(Open::of),
                kind: Open::of(&there),
                ..Known::of(&super::person(AFAR, "chief"))
            };
            let held = [chief, Known::of(&super::person(7, "eddy"))];
            cx.host().handle::<Ask<Identity>>(move |query| {
                identity_saying(query, |asked| identity_role::mock::found(&held, asked))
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
