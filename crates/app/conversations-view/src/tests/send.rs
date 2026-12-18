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
