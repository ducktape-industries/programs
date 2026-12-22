use super::*;
use conversations::frame::Given;
use view::methods::{FrameAsk, FrameLayout, Framing, FramingGiven};
use view::wire::{ContainerNode, Edit, Event, Node, TextChange, TextRange, click};

fn send_route(cx: &TestAppContext, id: &str) -> Option<u32> {
    let Node::Container(ContainerNode { interactivity, .. }) = cx.find(id)? else {
        return None;
    };
    interactivity.as_ref()?.on_click
}

#[test]
fn send_reaches_the_current_draft_even_from_the_frame_before_typing() {
    let mut general = at();
    general.anchor.clear();
    for (address, layout) in [(general, FrameLayout::Fill), (at(), FrameLayout::Fit)] {
        for touch in [false, true] {
            let talk = Talk::new();
            for row in talk.rows.borrow_mut().iter_mut() {
                row.root_key = address.root_key();
            }
            let (mut cx, _view, talk) = open_on(talk, |_| {});
            cx.simulate_touch(touch);
            let route = conversations::link::path(&address, None).join("/");
            cx.host().stream::<HostRoute>().send(route);
            cx.host().stream::<FramingGiven>().send(Framing {
                layout,
                given: borsh::to_vec(&Given::default()).unwrap(),
                hears: false,
            });
            cx.run_until_parked();
            let key = format!("draft-{}", address.place_key());
            let editor = format!("{key}/editor");
            let send = if touch {
                "send".into()
            } else {
                format!("{key}/send")
            };
            for words in ["첫 질문", "두 번째 질문"] {
                cx.simulate_input(&editor, words);
                cx.simulate_click(&send);
                assert_eq!(cx.field_text(&editor).as_deref(), Some(""));
            }
            let body = "ㅁㄴㄷㄹㅁㅈㄹ";
            cx.simulate_input(&editor, &" ".repeat(body.len()));
            cx.simulate_click(&send);
            let handler = send_route(&cx, &send).expect("Send takes a press before redraw");
            let Some(Node::Field {
                generation,
                revision,
                on_change: Some(change),
                ..
            }) = cx.find(&editor)
            else {
                panic!("composer has no edit route")
            };
            let marked = Event::Text {
                handler: *change,
                change: TextChange {
                    generation: *generation,
                    revision: *revision + 1,
                    edit: Some(Edit {
                        range: (0..body.len()).into(),
                        len: body.len() as u32,
                    }),
                    text: body.into(),
                    cursor: TextRange::caret(body.len()),
                    preedit: Some(("ㅁㄴㄷㄹㅁㅈ".len()..body.len()).into()),
                    tokens: Vec::new(),
                    marks: None,
                },
            };
            let press = Event::Click {
                handler,
                event: click::Click::Keyboard {
                    button: click::KeyboardButton::Enter,
                    bounds: Default::default(),
                },
            };
            cx.tick(vec![marked, press.clone(), press]);
            cx.run_until_parked();
            assert_eq!(cx.field_text(&editor).as_deref(), Some(""));
            let posted = talk.posted.borrow();
            let posts: Vec<_> = posted
                .iter()
                .filter_map(|op| match op {
                    conversations::Op::Post { at, blocks, .. } => Some((at, blocks.clone())),
                    _ => None,
                })
                .collect();
            assert_eq!(
                posts,
                ["첫 질문", "두 번째 질문", "ㅁㄴㄷㄹㅁㅈㄹ"]
                    .map(|text| (&address, vec![conversations::Block::paragraph(text)]))
            );
        }
    }
}

#[test]
fn a_send_naming_an_account_posts_at_once_without_asking_a_hearing_embedder() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    let (mut cx, _view, talk) = opened_with(|cx| {
        cx.host().handle::<FrameAsk>(move |asking| {
            heard.borrow_mut().push(asking.kind);
            Ok(Vec::new())
        });
    });
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fit,
        given: borsh::to_vec(&Given::default()).unwrap(),
        hears: true,
    });
    cx.run_until_parked();
    let key = format!("draft-{}", place());
    cx.simulate_input(&format!("{key}/editor"), "hello <@8>");
    cx.simulate_click(&format!("{key}/send"));
    cx.run_until_parked();
    assert!(asked.borrow().is_empty(), "{:?}", asked.borrow());
    let posted = talk.posted.borrow();
    assert!(
        posted
            .iter()
            .any(|op| matches!(op, conversations::Op::Post { .. })),
        "{posted:?}"
    );
}

#[test]
fn a_letter_typed_on_a_phone_redraws_nothing_the_host_does_not_show() {
    let mut general = at();
    general.anchor.clear();
    let talk = Talk::new();
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = general.root_key();
    }
    let (mut cx, _view, _talk) = open_on(talk, |_| {});
    cx.simulate_touch(true);
    let route = conversations::link::path(&general, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fill,
        given: borsh::to_vec(&Given::default()).unwrap(),
        hears: false,
    });
    cx.run_until_parked();
    let editor = format!("draft-{}/editor", general.place_key());
    cx.simulate_input(&editor, "a");
    cx.run_until_parked();
    let mut typed = String::from("a");
    for letter in "bc 안녕하세요 d".chars() {
        typed.push(letter);
        let before = cx.renders();
        cx.simulate_input(&editor, &typed);
        cx.run_until_parked();
        assert_eq!(
            cx.renders(),
            before,
            "typing {letter:?} redrew the conversation"
        );
    }
}

#[test]
fn a_block_that_moves_nothing_shown_redraws_nothing() {
    let mut general = at();
    general.anchor.clear();
    let talk = Talk::new();
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = general.root_key();
    }
    let (mut cx, _view, _talk) = open_on(talk, |_| {});
    cx.simulate_touch(true);
    let route = conversations::link::path(&general, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fill,
        given: borsh::to_vec(&Given::default()).unwrap(),
        hears: false,
    });
    cx.run_until_parked();
    for round in 0..3 {
        let before = cx.renders();
        cx.host()
            .stream::<view::methods::Changes<conversations::Conversations>>()
            .send(Some(view::methods::Change {
                height: 10 + round,
                keys: vec![conversations::tables::MESSAGES.key(&general.root_key())],
            }));
        cx.run_until_parked();
        assert_eq!(
            cx.renders(),
            before,
            "a block that moved nothing shown redrew the conversation"
        );
    }
}

#[test]
fn answers_that_come_back_the_same_redraw_nothing() {
    let mut general = at();
    general.anchor.clear();
    let talk = Talk::new();
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = general.root_key();
    }
    let (mut cx, _view, _talk) = open_on(talk, |_| {});
    let route = conversations::link::path(&general, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.host().stream::<FramingGiven>().send(Framing {
        layout: FrameLayout::Fill,
        given: borsh::to_vec(&Given::default()).unwrap(),
        hears: false,
    });
    cx.run_until_parked();
    let asked = |cx: &TestAppContext| {
        let mut asked = [0; 4];
        for query in cx.host().requests::<Ask<conversations::Conversations>>() {
            match query {
                conversations::Query::Heads { .. } => asked[0] += 1,
                conversations::Query::Access { .. } => asked[1] += 1,
                conversations::Query::Switches { .. } => asked[2] += 1,
                conversations::Query::Sealing { .. } => asked[3] += 1,
                _ => {}
            }
        }
        asked
    };
    for _ in 0..3 {
        let (before, drawn) = (asked(&cx), cx.renders());
        cx.host()
            .stream::<view::methods::Changes<conversations::Conversations>>()
            .send(None);
        cx.run_until_parked();
        let again = asked(&cx);
        assert!(
            before.iter().zip(&again).all(|(old, new)| new > old),
            "a reopened link asks all four again: {before:?} then {again:?}"
        );
        assert_eq!(
            cx.renders(),
            drawn,
            "answers that came back the same redrew the conversation"
        );
    }
}

#[test]
fn a_new_message_builds_itself_and_the_row_that_gave_it_the_keyboards_place() {
    let mut general = at();
    general.anchor.clear();
    let talk = Talk::new();
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = general.root_key();
    }
    let (mut cx, _view, talk) = open_on(talk, |_| {});
    let route = conversations::link::path(&general, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    cx.memo_checks(false);
    for seq in 4..7 {
        talk.rows.borrow_mut().push(MsgRow {
            root_key: general.root_key(),
            ..row(seq, 8, &format!("message {seq}"))
        });
        cx.host()
            .stream::<view::methods::Changes<conversations::Conversations>>()
            .send(None);
        cx.run_until_parked();
        assert!(cx.has_text(&format!("message {seq}")), "{:?}", cx.texts());
        assert_eq!(
            cx.memos_lowered(),
            [seq - 1, seq].map(|built| format!("chat-message-m{built}-drawn"))
        );
    }
}

#[test]
fn a_message_written_to_the_open_room_is_drawn() {
    use conversations::tables::{HEADS, MESSAGES, ROOTS};
    let mut general = at();
    general.anchor.clear();
    let place = general.root_key();
    let talk = Talk::new();
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = place.clone();
    }
    let (mut cx, _view, talk) = open_on(talk, |_| {});
    let route = conversations::link::path(&general, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    for seq in 4..7u64 {
        let said = format!("message {seq}");
        assert!(!cx.has_text(&said));
        talk.rows.borrow_mut().push(MsgRow {
            root_key: place.clone(),
            ..row(seq, 8, &said)
        });
        cx.host()
            .stream::<view::methods::Changes<conversations::Conversations>>()
            .send(Some(view::methods::Change {
                height: 10 + seq,
                keys: vec![
                    MESSAGES.key(&(place.clone(), seq)),
                    ROOTS.key(&(place.clone(), seq)),
                    HEADS.key(&general.resource.key()),
                ],
            }));
        cx.run_until_parked();
        assert!(cx.has_text(&said), "{:?}", cx.texts());
    }
}

#[test]
fn a_head_that_moves_nothing_shown_draws_nothing() {
    use conversations::tables::HEADS;
    let mut general = at();
    general.anchor.clear();
    let talk = Talk::new();
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = general.root_key();
    }
    let (mut cx, _view, talk) = open_on(talk, |_| {});
    let route = conversations::link::path(&general, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let drawn = cx.renders();
    for seq in 4..7u64 {
        talk.rows.borrow_mut().push(MsgRow {
            root_key: general.root_key(),
            ..row(seq, 8, "a reply")
        });
        cx.host()
            .stream::<view::methods::Changes<conversations::Conversations>>()
            .send(Some(view::methods::Change {
                height: 10 + seq,
                keys: vec![HEADS.key(&general.resource.key())],
            }));
        cx.run_until_parked();
        assert_eq!(cx.renders(), drawn, "the head is drawn nowhere");
    }
}

#[test]
fn nobody_afar_to_name_draws_nothing_and_somebody_is_offered() {
    use conversations::tables::HEADS;
    let mut general = at();
    general.anchor.clear();
    let afar = chat::FOREIGN | 1;
    let seated = Rc::new(RefCell::new(Vec::new()));
    let (talk, answered) = (Talk::new(), seated.clone());
    for row in talk.rows.borrow_mut().iter_mut() {
        row.root_key = general.root_key();
    }
    let answering = talk.clone();
    let (mut cx, view, _talk) = open_on(talk, move |cx| {
        cx.host()
            .handle::<Ask<conversations::Conversations>>(move |query| {
                Ok(match query {
                    conversations::Query::Nameable { .. } => {
                        conversations::Reply::Nameable(answered.borrow().clone())
                    }
                    query => answering.answer(query),
                })
            });
    });
    let route = conversations::link::path(&general, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let asked = |cx: &TestAppContext| {
        (cx.host()
            .requests::<Ask<conversations::Conversations>>()
            .iter())
        .filter(|query| matches!(query, conversations::Query::Nameable { .. }))
        .count()
    };
    let mut chief = person(afar, "chief");
    chief.control = identity::Control::Foreign {
        link: 1,
        account: 17,
    };
    let roster = [person(7, "eddy"), person(8, "ada"), chief];
    cx.update(&view, |chat, _, _| {
        chat.names = Loadable::Ready(conversations::view::Names::from_accounts(roster));
    });
    let hear = |cx: &mut TestAppContext, keys: Vec<Vec<u8>>| {
        let (before, drawn) = (asked(cx), cx.renders());
        cx.host()
            .stream::<view::methods::Changes<conversations::Conversations>>()
            .send(Some(view::methods::Change { height: 10, keys }));
        cx.run_until_parked();
        assert!(asked(cx) > before, "who may be named is asked");
        cx.renders() - drawn
    };
    let a_block = vec![HEADS.key(&general.resource.key())];
    assert_eq!(hear(&mut cx, a_block.clone()), 0, "nobody is offered");
    seated.borrow_mut().push(afar);
    cx.update(&view, |chat, _, _| {
        crate::room::room_of(chat).afar = Loadable::Idle
    });
    assert_eq!(hear(&mut cx, a_block), 1, "somebody is offered");
}
