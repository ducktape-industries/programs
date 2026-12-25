//! A parent notice and the original comment read the same answer, without trading identities.
use super::*;
use conversations::{Block, PROGRAM, namespace};
use harness::{PostDetails, PostFacts, PostTurn, Thinking};

fn answer(level: Option<Thinking>) -> PostDetails {
    PostDetails {
        facts: PostFacts {
            message: "comment".into(),
            conversation: 12,
            bound: None,
            current: false,
            topic: None,
            turn: Some(PostTurn {
                model: "test-model".into(),
                usage: harness::Usage {
                    input: 10,
                    cache_read: 3,
                    cache_write: 2,
                    output: 5,
                },
                context: harness::Context::Measured(20),
                window: Some(100),
            }),
        },
        thinking: level,
    }
}

fn answers(cx: &mut TestAppContext, record: Rc<RefCell<PostDetails>>) {
    debug::with_agent(cx);
    let _ = cx.host().stand::<conversations::Conversations>();
    let _ = cx.host().stand::<files::Files>();
    cx.host().handle::<Ask<files::Files>>(|asked| match asked {
        files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
        _ => panic!("unexpected files question"),
    });
    cx.host()
        .handle::<Ask<harness::Harness>>(move |asked| match asked {
            harness::Query::Marks { .. } => Ok(harness::Reply::Marks(empty())),
            harness::Query::PostDetails { messages, .. } => {
                let record = record.borrow().clone();
                assert_eq!(messages, std::slice::from_ref(&record.facts.message));
                Ok(harness::Reply::PostDetails(page(vec![record])))
            }
            _ => panic!("unexpected harness question"),
        });
}

#[test]
fn a_held_message_lifts_without_the_line_debug_mode_writes_over_it() {
    let mut post = answer(None);
    post.facts.message = "m2".into();
    let record = Rc::new(RefCell::new(post));
    let (mut cx, _view, _) = open_on(Talk::new(), move |cx| answers(cx, record));
    debug::debug(&mut cx, true);
    lifted::held(&mut cx, "m2");
    lifted::laid(&mut cx);
    assert!(
        cx.find("chat-message-m2-debug").is_some(),
        "the list keeps it"
    );
    let card = cx.node("chat-lifted-card");
    assert!(menus::holds(card, "chat-message-m2-author"));
    assert!(!menus::holds(card, "chat-message-m2-debug"));
}

#[test]
fn discussion_uses_the_answer_once_and_tracks_it_as_the_turn_records() {
    for (phone, paired) in [(false, false), (true, false), (false, true), (true, true)] {
        let talk = cards::with_an_activity_notice_linking(&cards::comment_link("9"));
        let notice = namespace::id(PROGRAM, "parent.comment");
        {
            let mut rows = talk.rows.borrow_mut();
            rows[1].message_id = "comment".into();
            rows[3].message_id = notice.clone();
            if !paired {
                rows.remove(1);
            }
        }
        let mut streaming = answer(None);
        streaming.facts.turn = None;
        let post = Rc::new(RefCell::new(streaming));
        let record = post.clone();
        let (mut cx, _view, _) = open_on(talk, move |cx| answers(cx, record));
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 640.);
            cx.run_until_parked();
        }
        let id = format!("chat-message-{notice}-debug");
        assert!(cx.find(&id).is_none());
        debug::debug(&mut cx, true);
        assert!(cx.find(&id).is_some());
        assert!(cx.has_text("C12"));
        assert!(!cx.has_text("test-model"));
        for level in [None, Some(Thinking::High), Some(Thinking::Off)] {
            *post.borrow_mut() = answer(level);
            cx.host().stand::<harness::Harness>().moved();
            cx.run_until_parked();
            let effort = level
                .map(|level| format!(" · Effort {}", level.word()))
                .unwrap_or_default();
            let line = format!("C12 · test-model{effort} · In 15 / Out 5 · Cached 3 · Context 20%");
            assert_eq!(
                cx.texts()
                    .iter()
                    .filter(|text| text.as_str() == line)
                    .count(),
                1 + usize::from(paired),
                "expected {line} in {:?}",
                cx.texts()
            );
            assert!(cx.find(&id).is_some());
            assert_eq!(cx.find("chat-message-comment-debug").is_some(), paired);
            assert!(cx.find("chat-message-m1-debug").is_none());
        }
        debug::debug(&mut cx, false);
        assert!(cx.find(&id).is_none());
        assert!(cx.find("chat-message-comment-debug").is_none());
    }
}

#[test]
fn a_group_alone_cannot_relabel_an_unrelated_post() {
    let mut note = cards::activity(&cards::comment_link("9"));
    let mut item = row(4, 8, "");
    item.blocks = vec![Block::Notice(note.clone())];
    assert_eq!(item.source_message_id(), "m4");
    item.message_id = namespace::id(PROGRAM, "parent.other");
    assert_eq!(item.source_message_id(), item.message_id);
    note.kind = "other".into();
    item.message_id = namespace::id(PROGRAM, "parent.comment");
    item.blocks = vec![Block::Notice(note)];
    assert_eq!(item.source_message_id(), item.message_id);
}
