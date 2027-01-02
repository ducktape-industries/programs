//! Escape in the desktop editor, from the first press the field takes to the one its box hears.
use super::arriving::{draft_key, general};
use super::frame::framed;
use super::writing::opened_at;
use super::*;
use view::wire::keyboard::{Key, Named};
use view::wire::{Event, Node, TextChange, TextRange};

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(Node::key)
}

fn field_takes_escape(cx: &TestAppContext, editor: &str) -> bool {
    let Node::Field { claims, .. } = cx.node(editor) else {
        panic!("not an editor")
    };
    claims
        .iter()
        .any(|claim| claim.key == Key::Named(Named::Escape))
}

fn escape(cx: &mut TestAppContext, editor: &str) {
    assert_eq!(focused(cx), Some(editor));
    match field_takes_escape(cx, editor) {
        true => cx.simulate_field_key(editor, "escape"),
        false => cx.simulate_key_down(editor, "escape"),
    }
    cx.run_until_parked();
}

#[test]
fn escape_closes_the_names_then_the_edit() {
    let (mut cx, _view, _) = two_writers::editing(false, "hello");
    let edit = format!("edit-{}-1", place());
    let editor = format!("{edit}/editor");
    let choice = format!("{edit}/mention/@everyone");
    two_writers::writes(&mut cx, "@ev");
    assert!(cx.find(&choice).is_some());
    assert!(field_takes_escape(&cx, &editor));
    escape(&mut cx, &editor);
    assert!(cx.find(&choice).is_none());
    assert_eq!(cx.field_text(&editor).as_deref(), Some("@ev"));
    escape(&mut cx, &editor);
    assert!(cx.find(&editor).is_none());
}

#[test]
fn the_end_of_korean_composition_leaves_the_edit_for_the_next_escape() {
    let (mut cx, _view, _) = two_writers::editing(false, "한");
    let editor = format!("edit-{}-1/editor", place());
    for preedit in [Some((0.."한".len()).into()), None] {
        let Node::Field {
            generation,
            revision,
            on_change: Some(change),
            ..
        } = cx.node(&editor)
        else {
            panic!("no edit field")
        };
        let composition = Event::Text {
            handler: *change,
            change: TextChange {
                generation: *generation,
                revision: *revision + 1,
                edit: None,
                text: "한".into(),
                cursor: TextRange::caret("한".len()),
                preedit,
                tokens: Vec::new(),
                marks: None,
                by: None,
            },
        };
        cx.tick(vec![composition]);
        cx.run_until_parked();
        assert_eq!(focused(&cx), Some(editor.as_str()));
        assert!(!field_takes_escape(&cx, &editor));
    }
    escape(&mut cx, &editor);
    assert!(cx.find(&editor).is_none());
}

#[test]
fn the_edit_takes_escape_before_the_pane_holding_the_thread() {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(4, 7, "my reply")
    });
    let (mut cx, _view, _) = open_on(talk, |_| {});
    cx.simulate_resize(800., 600.);
    framed(&mut cx, None, true);
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    let list = "chat-thread-list";
    cx.simulate_focus(list);
    cx.simulate_key_down(list, "e");
    cx.run_until_parked();
    let editor = format!("edit-{}-4/editor", Address::of(a_page()).place_key());
    cx.simulate_input(&editor, "a change");
    cx.run_until_parked();
    let keys = &cx.interactivity("chat-message-editing").consumes_keys;
    assert!(keys.iter().any(|key| key.as_ref() == "escape"));
    escape(&mut cx, &editor);
    assert!(cx.find(&editor).is_none());
    assert_eq!(focused(&cx), Some(list));
    assert!(cx.has_text("my reply"));
}

#[test]
fn escape_like_cancel_returns_to_the_draft_without_saving_in_a_room_page_or_task() {
    let task = conversations::Resource::new("ducktape-industries/task", "task", "7");
    for at in [general(), Address::of(a_page()), Address::of(task)] {
        let (mut cx, _view, talk) = opened_at(&at);
        framed(&mut cx, None, true);
        let draft = format!("{}/editor", draft_key(&at));
        let edit = format!("edit-{}-3", at.place_key());
        let editor = format!("{edit}/editor");
        cx.simulate_focus(&draft);
        cx.simulate_input(&draft, "still writing");
        cx.run_until_parked();
        for by_key in [true, false] {
            cx.simulate_click("chat-message-m3-more");
            cx.run_until_parked();
            cx.simulate_click("chat-menu-edit");
            cx.run_until_parked();
            assert_eq!(cx.field_text(&editor).as_deref(), Some("a third"));
            cx.simulate_input(&editor, "new words");
            cx.run_until_parked();
            match by_key {
                true => escape(&mut cx, &editor),
                false => cx.simulate_click(&format!("{edit}/cancel")),
            }
            cx.run_until_parked();
            assert!(cx.find(&editor).is_none());
            assert_eq!(focused(&cx), Some(draft.as_str()));
            assert_eq!(cx.field_text(&draft).as_deref(), Some("still writing"));
        }
        use conversations::Op;
        let saved = |op: &Op| matches!(op, Op::Edit { .. } | Op::EditOver { .. } | Op::Post { .. });
        assert!(!talk.posted.borrow().iter().any(saved));
    }
}
