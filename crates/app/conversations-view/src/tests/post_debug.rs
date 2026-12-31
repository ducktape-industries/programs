//! A parent notice and the original comment read the same answer, without trading identities.
use super::*;
use agents_trait::{Made, Which, Work, Wrote};
use conversations::{Block, PROGRAM, namespace};
use view::methods::HostDebug;

fn made(effort: Option<&str>) -> Made {
    Made {
        model: "test-model".into(),
        effort: effort.map(str::to_owned),
        read: 15,
        cached: 3,
        wrote: 5,
        filled: Some(20),
    }
}

fn answers(cx: &mut TestAppContext, record: Rc<RefCell<Option<Made>>>) {
    debug::with_agent(cx);
    let _ = cx.host().stand::<conversations::Conversations>();
    let _ = cx.host().stand::<files::Files>();
    cx.host().handle::<Ask<files::Files>>(|asked| match asked {
        files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
        _ => panic!("unexpected files question"),
    });
    agents_are_at(cx, move || Agents {
        works: vec![Work {
            wrote: vec![Wrote {
                message: "comment".into(),
                made: record.borrow().clone(),
            }],
            ..Work::of(8, 12)
        }],
        ..Agents::default()
    });
}

/// How often it was asked who wrote the posts shown, and which posts that was asked of last.
fn asked_of(cx: &TestAppContext) -> (usize, Vec<String>) {
    let asked = cx.host().requests::<Ask<agents_trait::Asked>>().into_iter();
    let asked = asked.filter_map(|asked| match asked {
        agents_trait::Query::At {
            which: Which::Wrote(messages),
            ..
        } => Some(messages),
        _ => None,
    });
    let asked: Vec<Vec<String>> = asked.collect();
    (asked.len(), asked.last().cloned().unwrap_or_default())
}

#[test]
fn discussion_uses_the_answer_once_and_takes_it_up_as_the_turn_records() {
    let shown = [(false, false), (true, false), (false, true), (true, true)];
    let levels = [None, Some("high"), Some("off"), Some("low")];
    for ((phone, paired), level) in shown.into_iter().zip(levels) {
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
        let post = Rc::new(RefCell::new(None));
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
        assert_eq!(asked_of(&cx).1, ["comment"]);
        post.replace(Some(made(level)));
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        let effort = level
            .map(|level| format!(" · Effort {level}"))
            .unwrap_or_default();
        let line = format!("C12 · test-model{effort} · In 15 / Out 5 · Cached 3 · Context 20%");
        let texts = cx.texts();
        let said = texts.iter().filter(|text| **text == line).count();
        assert_eq!(said, 1 + usize::from(paired), "{line}: {texts:?}");
        assert!(cx.find(&id).is_some());
        assert_eq!(cx.find("chat-message-comment-debug").is_some(), paired);
        assert!(cx.find("chat-message-m1-debug").is_none());
        let before = asked_of(&cx).0;
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert_eq!(
            asked_of(&cx).0,
            before,
            "a post told whole is asked of no more"
        );
        debug::debug(&mut cx, false);
        assert!(cx.find(&id).is_none());
        assert!(cx.find("chat-message-comment-debug").is_none());
        debug::debug(&mut cx, true);
        assert!(cx.find(&id).is_some());
        cx.host().stream::<HostDebug>().refuse("unsupported", "off");
        cx.run_until_parked();
        assert!(cx.find(&id).is_none(), "a host that tells of no debug mode");
    }
}

#[test]
fn a_count_nobody_told_is_left_out() {
    let talk = cards::with_an_activity_notice_linking(&cards::comment_link("9"));
    talk.rows.borrow_mut()[1].message_id = "comment".into();
    let uncounted = Made {
        read: 0,
        cached: 0,
        wrote: 0,
        ..made(None)
    };
    let record = Rc::new(RefCell::new(Some(uncounted)));
    let (mut cx, _view, _) = open_on(talk, move |cx| answers(cx, record));
    debug::debug(&mut cx, true);
    cx.run_until_parked();
    let line = "C12 · test-model · Context 20%";
    assert!(cx.has_text(line), "{:?}", cx.texts());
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
