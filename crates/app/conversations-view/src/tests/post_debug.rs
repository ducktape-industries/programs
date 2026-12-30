//! A parent notice and the original comment read the same answer, without trading identities.
use super::*;
use abi::open::Open;
use agents_trait::{Made, Origin};
use conversations::{Block, PROGRAM, namespace};

fn answer(effort: Option<&str>) -> Origin {
    Origin {
        message: "comment".into(),
        conversation: 12,
        at: None,
        is_inbox: false,
        topic: None,
        made: Some(Made {
            model: "test-model".into(),
            effort: effort.map(str::to_owned),
            read: 15,
            cached: 3,
            wrote: 5,
            filled: Some(20),
        }),
    }
}

fn answers(cx: &mut TestAppContext, record: Rc<RefCell<Origin>>) {
    debug::with_agent(cx);
    let _ = cx.host().stand::<conversations::Conversations>();
    let _ = cx.host().stand::<files::Files>();
    cx.host().handle::<Ask<files::Files>>(|asked| match asked {
        files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
        _ => panic!("unexpected files question"),
    });
    cx.host()
        .handle::<Ask<agents_trait::Asked>>(move |asked| match asked {
            agents_trait::Query::Marks { .. } => Ok(agents_trait::Reply::Marks(empty())),
            agents_trait::Query::Origins { messages, .. } => {
                let record = record.borrow().clone();
                assert_eq!(messages, std::slice::from_ref(&record.message));
                Ok(agents_trait::Reply::Origins(listed(vec![Open::of(
                    &record,
                )])))
            }
            _ => panic!("unexpected question of agents"),
        });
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
        streaming.made = None;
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
        for level in [None, Some("high"), Some("off")] {
            *post.borrow_mut() = answer(level);
            cx.host().stand::<agents_trait::Asked>().moved();
            cx.run_until_parked();
            let effort = level
                .map(|level| format!(" · Effort {level}"))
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
