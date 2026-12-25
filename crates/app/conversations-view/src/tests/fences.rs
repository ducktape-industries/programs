//! A message's `mermaid` and `json-render` fences draw as their pictures in the room and under a finger, and
//! one that does not read stands as its code. Wherever the message is drawn, what was settled on its
//! screen stands, and each drawing of its diagram is zoomed and switched apart.
use std::collections::BTreeMap;

use super::*;
use conversations::{Block, Mark, Span};
use view::methods::{
    BlobSection, Call, ChainHeads, ChainTx, ClipboardWrite, Head, Located, NamedChanges,
    NamedSubmit, Outcome, Receipt, Sectioned, Submitted, Tx, refusal,
};

const FLOW: &str = "flowchart LR\n  A[Start] --> B[End]";
const SCREEN: &str =
    r#"{"root":"line","elements":{"line":{"type":"Text","props":{"text":"Greeter"}}}}"#;

const ASKS: &str = r#"{"root":"send","elements":{"send":{"type":"Button","props":{"label":"Ping"},
    "on":{"press":{"action":"op","params":{"program":"nothing","op":{"ping":{}}}}}}}}"#;
const ASKED: &str = r#"nothing {"ping":{}}"#;
const RENAMES: &str = r#"{"root":"send","elements":{"send":{"type":"Button","props":{"label":"Rename"},
    "on":{"press":{"action":"op","params":{"program":"chat","op":{"rename_channel":{"channel_id":"general","name":"plans"}}}}}}}}"#;
const SETTLED: &str = "reader/0102/settled";

type Marks = BTreeMap<[u8; 32], bool>;
type Words = BTreeMap<String, BTreeMap<String, bool>>;

fn fenced(lang: &str, text: &str) -> Block {
    Block::Code {
        lang: Some(lang.into()),
        text: text.into(),
    }
}

fn opened_with_pictures() -> (TestAppContext, Entity<Conversation>) {
    let talk = Talk::new();
    let said = MsgRow {
        blocks: vec![
            fenced("mermaid", FLOW),
            fenced("json-render", SCREEN),
            fenced("mermaid", "not a diagram"),
            fenced("json-render", "{"),
        ],
        ..row(4, 8, "")
    };
    talk.rows.borrow_mut().push(said);
    let (cx, view, _) = open_on(talk, |cx| cx.host().measure_text());
    (cx, view)
}

fn opened_on_pictures() -> TestAppContext {
    opened_with_pictures().0
}

fn roomed(cx: &mut TestAppContext, key: &str) {
    cx.simulate_bounds(&format!("{key}-room"), (0., 0.), (100_000., 400.));
    cx.run_until_parked();
}

fn clicked(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

#[test]
fn a_messages_fences_draw_as_their_pictures_on_a_desktop_and_a_phone() {
    for touch in [false, true] {
        let mut cx = opened_on_pictures();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        roomed(&mut cx, "chat-message-m4-block-0");
        for shown in ["Start", "End", "Greeter"] {
            assert!(cx.has_text(shown), "{shown}: {:?}", cx.texts());
        }
        assert!(cx.find("chat-message-m4-block-0-copy").is_none());
        for unread in ["chat-message-m4-block-2", "chat-message-m4-block-3"] {
            assert!(cx.find(&format!("{unread}-failed")).is_some());
            assert!(cx.find(&format!("{unread}-copy")).is_some(), "its code");
        }
        clicked(&mut cx, "chat-message-m4-block-0-switch");
        assert!(!cx.has_text("Start"));
        assert!(cx.find("chat-message-m4-block-0-copy").is_some());
    }
}

const COPIES: &str = "chat-message-m4-block-2-copy";

#[test]
fn a_copied_code_block_is_answered_with_a_check_that_plays_once_a_press() {
    for touch in [false, true] {
        let mut cx = opened_on_pictures();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        assert!(cx.answers().is_empty());
        for times in [1, 2] {
            clicked(&mut cx, COPIES);
            assert_eq!(cx.answers(), [(times, words::COPIED_CODE)]);
            let named = cx.interactivity(COPIES).aria.label.as_deref();
            assert_eq!(named, Some(words::COPY_CODE), "the button stays");
        }
        clicked(&mut cx, "chat-message-m4-block-3-copy");
        let both = [(2, words::COPIED_CODE), (3, words::COPIED_CODE)];
        assert_eq!(cx.answers(), both, "each block has its own");
        assert_eq!(
            cx.host().requests::<ClipboardWrite>(),
            ["not a diagram", "not a diagram", "{"]
        );
    }
}

#[test]
fn a_copied_code_block_seen_again_shows_its_copy_button() {
    let (mut cx, view) = opened_with_pictures();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    clicked(&mut cx, COPIES);
    cx.simulate_drawn(false);
    cx.update(&view, |_, _, cx| cx.notify());
    cx.simulate_drawn(true);
    assert!(cx.find(COPIES).is_some());
    assert!(cx.answers().is_empty());
}

#[test]
fn a_code_block_the_clipboard_refused_shows_no_check() {
    let mut cx = opened_on_pictures();
    cx.host()
        .refuse::<ClipboardWrite>("host_fault", "the clipboard is locked");
    clicked(&mut cx, COPIES);
    assert!(cx.find(COPIES).is_some());
    assert!(cx.answers().is_empty());
}

#[test]
fn a_reply_also_said_in_its_room_keeps_its_diagram_apart_there_and_in_its_thread() {
    let talk = Talk::new();
    let reply = MsgRow {
        thread: Some(2),
        blocks: vec![fenced("mermaid", FLOW)],
        ..row(4, 8, "")
    };
    talk.rows.borrow_mut().push(reply.clone());
    talk.replies.borrow_mut().push(reply);
    let (mut cx, view, _) = open_on(talk, |cx| cx.host().measure_text());
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    clicked(&mut cx, "chat-message-m2-thread");
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().expect("the page's conversation");
        room.in_channel.insert(4);
        cx.notify();
    });
    cx.run_until_parked();
    let (in_room, in_thread) = (
        "chat-message-m4-block-0",
        "chat-message-m4-block-0-in-thread",
    );
    roomed(&mut cx, in_room);
    roomed(&mut cx, in_thread);
    clicked(&mut cx, &format!("{in_room}-switch"));
    assert!(cx.find(&format!("{in_room}-copy")).is_some());
    assert!(cx.find(&format!("{in_thread}-drawing")).is_some());
}

fn link_to(seq: u64) -> String {
    let page = Address::of(a_page());
    links::conversation_link(&session().chain_id, &page, Some(seq)).expect("a link")
}

fn cancelled(cx: &TestAppContext) -> usize {
    let texts = cx.texts();
    texts.iter().filter(|text| *text == "Cancelled").count()
}

#[test]
fn an_op_settled_in_one_place_is_settled_wherever_its_message_is_drawn() {
    for touch in [false, true] {
        let talk = Talk::new();
        let asking = MsgRow {
            blocks: vec![fenced("json-render", ASKS)],
            ..row(4, 8, "")
        };
        let quoting = MsgRow {
            blocks: vec![crate::quoting::block(&link_to(4))],
            ..row(5, 7, "")
        };
        let linking = MsgRow {
            blocks: vec![Block::Paragraph(vec![Span {
                text: "the ping".into(),
                marks: vec![Mark::Link(link_to(4))],
            }])],
            ..row(6, 7, "")
        };
        talk.rows.borrow_mut().extend([asking, quoting, linking]);
        let (mut cx, _, _) = open_on(talk, |_| {});
        cx.simulate_touch(touch);
        cx.run_until_parked();
        clicked(&mut cx, "chat-message-m4-block-0-send");
        let cancel = "chat-message-m4-block-0-approval-cancel";
        let keys = cx.focused().and_then(|node| node.key());
        assert_eq!(
            keys,
            Some(cancel),
            "the one beside what was pressed, not its quote's"
        );
        clicked(&mut cx, cancel);
        assert_eq!(cancelled(&cx), 2, "and in its quote: {:?}", cx.texts());
        let kept: Option<Marks> = cx.host().kept(&format!("{SETTLED}/marks"));
        let kept = kept.expect("the device keeps it");
        assert_eq!(kept.values().collect::<Vec<_>>(), [&false]);
        cx.simulate_rich_click("chat-message-m6-block-0", 0);
        cx.run_until_parked();
        assert!(cx.find("chat-peek").is_some(), "{:?}", cx.texts());
        assert_eq!(cancelled(&cx), 3, "and in its peek: {:?}", cx.texts());
    }
}

#[test]
fn an_op_settled_before_on_a_folded_screen_is_settled_in_its_thread_and_its_peek() {
    let talk = Talk::new();
    let folding = Block::Details {
        summary: Vec::new(),
        blocks: vec![Block::paragraph("ready?"), fenced("json-render", ASKS)],
    };
    let reply = MsgRow {
        thread: Some(2),
        blocks: vec![folding],
        ..row(4, 8, "")
    };
    talk.replies.borrow_mut().push(reply);
    let folded = "chat-message-m4-block-0-folded-block-1".to_owned();
    let kept: Words = [(folded, [(ASKED.to_owned(), false)].into())].into();
    let (mut cx, view, _) = open_on(talk, |cx| cx.host().keep(SETTLED, &kept));
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    clicked(&mut cx, "chat-message-m2-thread");
    clicked(&mut cx, "chat-message-m4-block-0-summary");
    assert_eq!(cancelled(&cx), 1, "its thread: {:?}", cx.texts());
    cx.update(&view, |chat, _, cx| chat.press_link(link_to(4), cx));
    cx.run_until_parked();
    assert_eq!(cancelled(&cx), 2, "and its peek: {:?}", cx.texts());
}

fn a_rename_approved(answer: impl Fn() -> Result<Submitted, Error> + 'static) -> TestAppContext {
    let talk = Talk::new();
    let asking = MsgRow {
        blocks: vec![fenced("json-render", RENAMES)],
        ..row(4, 8, "")
    };
    talk.rows.borrow_mut().push(asking);
    let (mut cx, _, _) = open_on(talk, |_| {});
    cx.host().handle::<Ask<programs::Programs>>(|query| {
        let programs::Query::Program(program) = query else {
            panic!("unexpected programs query: {query:?}")
        };
        let entry = Some(programs::Entry {
            code: abi::BlobId::Sha256([1; 32]),
            program,
            params: Vec::new(),
        });
        Ok(programs::Reply::Program { height: 1, entry })
    });
    cx.host().handle::<BlobSection>(|_| {
        let interface = program::schema::interface::<chat::Chat>();
        Ok(Some(Sectioned {
            section: Some(borsh::to_vec(&interface).expect("a schema's bytes")),
        }))
    });
    cx.host().handle::<NamedSubmit>(move |_: Call| answer());
    let _changes = cx.host().stream::<NamedChanges>();
    clicked(&mut cx, "chat-message-m4-block-0-send");
    clicked(&mut cx, "chat-message-m4-block-0-approval-approve");
    assert_eq!(
        cx.host().requests::<NamedSubmit>().len(),
        1,
        "{:?}",
        cx.texts()
    );
    cx
}

fn kept_on_the_device(cx: &TestAppContext) -> Vec<u8> {
    let kept: BTreeMap<[u8; 32], u8> = (cx.host().kept(&format!("{SETTLED}/marks")))
        .expect("the device keeps it from the moment it is approved");
    kept.into_values().collect()
}

#[test]
fn an_op_whose_answer_never_came_is_not_offered_again_there_or_on_the_next_visit() {
    let cx = a_rename_approved(|| Err(Error::new(refusal::REQUEST_CLOSED, "the host went away")));
    assert!(cx.has_text("Not confirmed"), "{:?}", cx.texts());
    assert!(!cx.has_text("Rename"), "{:?}", cx.texts());
    assert_eq!(kept_on_the_device(&cx), [2]);
    let talk = Talk::new();
    let asking = MsgRow {
        blocks: vec![fenced("json-render", RENAMES)],
        ..row(4, 8, "")
    };
    talk.rows.borrow_mut().push(asking);
    let (next, _, _) = open_on(talk, |next| next.host().share_store(&cx.host()));
    assert!(next.has_text("Not confirmed"), "{:?}", next.texts());
    assert!(!next.has_text("Rename"), "{:?}", next.texts());
}

#[test]
fn an_op_in_doubt_ends_as_the_last_block_that_could_carry_it_says() {
    let frame = [3; 32];
    for (is_carried, said) in [(true, "Approved"), (false, "Rename")] {
        let in_doubt = Submitted::InDoubt { frame, until: 9 };
        let mut cx = a_rename_approved(move || Ok(in_doubt.clone()));
        assert!(cx.has_text("Sending…"), "{:?}", cx.texts());
        assert_eq!(kept_on_the_device(&cx), [2], "its view may close first");
        cx.host().handle::<ChainTx>(move |_| {
            let ran = Receipt {
                program: "chat".into(),
                outcome: Outcome::Applied { output: Vec::new() },
                nested: Vec::new(),
                events: Vec::new(),
            };
            Ok(is_carried.then(|| Located {
                tx: Tx {
                    hash: frame,
                    receipt: Some(ran.clone()),
                    ..Tx::default()
                },
                ..Located::default()
            }))
        });
        cx.host().stream::<ChainHeads>().send(Head {
            height: 10,
            ..Head::default()
        });
        cx.run_until_parked();
        assert!(cx.has_text(said), "{is_carried}: {:?}", cx.texts());
        assert!(!cx.has_text("Sending…"));
        assert_eq!(kept_on_the_device(&cx).len(), usize::from(is_carried));
    }
}
