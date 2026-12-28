//! An agent's answer against the fake host: drawn as its message while it is written, read on from
//! the text held, and its posted message in the same row once it lands.
use super::*;
use crate::Pane;
use abi::open::Open;
use harness::{ActivityState, Draft, DraftHeld, Place};

const ANSWER: &str = "harness-41-toolu_p";

#[derive(Clone)]
struct Writer {
    root: Option<u64>,
    state: Rc<RefCell<ActivityState>>,
    text: Rc<RefCell<Option<String>>>,
    held: Rc<RefCell<Vec<DraftHeld>>>,
}

impl Writer {
    fn at(root: Option<u64>, text: &str) -> Writer {
        Writer {
            root,
            state: Rc::new(RefCell::new(ActivityState::Answering)),
            text: Rc::new(RefCell::new(Some(text.to_owned()))),
            held: Rc::default(),
        }
    }

    fn place(&self) -> Place {
        Place::Part {
            at: at(),
            root: self.root,
        }
    }

    fn draft(&self, held: &[DraftHeld]) -> Option<Draft> {
        let text = self.text.borrow().clone()?;
        let asked = held.iter().find(|held| held.conversation == 41)?;
        let from = match asked.message.as_deref() == Some(ANSWER) {
            true => asked.bytes as usize,
            false => 0,
        };
        Some(Draft {
            conversation: 41,
            place: self.place(),
            message: ANSWER.into(),
            from: from as u64,
            text: text[from..].to_owned(),
        })
    }

    fn answers(&self) -> impl FnOnce(&mut TestAppContext) + use<> {
        let writer = self.clone();
        move |cx| {
            cx.host().handle::<Ask<harness::Harness>>(move |asked| {
                Ok(match asked {
                    harness::Query::Marks { .. } => harness::Reply::Marks(harness::PageResponse {
                        items: vec![harness::Mark {
                            conversation: 41,
                            agent: 8,
                            place: writer.place(),
                            state: writer.state.borrow().clone(),
                        }],
                        ..empty()
                    }),
                    harness::Query::Drafts { held } => {
                        let drafts = writer.draft(&held).iter().map(Open::of).collect();
                        writer.held.borrow_mut().extend(held);
                        harness::Reply::Drafts(drafts)
                    }
                    harness::Query::TurnsNow { .. } => harness::Reply::TurnsNow(Vec::new()),
                    harness::Query::WaitsOnProvider { .. } => {
                        harness::Reply::WaitsOnProvider(Vec::new())
                    }
                    harness::Query::PostDetails { .. } => harness::Reply::PostDetails(empty()),
                    _ => panic!("unexpected harness question"),
                })
            });
        }
    }

    fn writes(&self, cx: &mut TestAppContext, text: Option<&str>) {
        *self.text.borrow_mut() = text.map(str::to_owned);
        if text.is_none() {
            *self.state.borrow_mut() = ActivityState::Preparing;
        }
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
    }
}

fn answer_row() -> String {
    format!("chat-message-{ANSWER}-row")
}

fn says(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().concat().contains(text)
}

fn rises(cx: &TestAppContext, word: usize) -> bool {
    let line = crate::markup::block_key(&crate::fences::message_key(ANSWER), 0);
    let word = format!("{line}-word-{word}");
    cx.find(&word).is_some() && cx.interactivity(&word).motion.is_some()
}

#[test]
fn an_answer_stands_as_its_message_while_it_is_written_and_only_its_new_words_rise() {
    for touch in [false, true] {
        let writer = Writer::at(None, "Two words ");
        let (mut cx, _view, _) = opened_with(writer.answers());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find(&answer_row()).is_some());
        assert!(says(&cx, "Two words"), "{:?}", cx.texts());
        writer.writes(&mut cx, Some("Two words then more"));
        let asked = DraftHeld {
            conversation: 41,
            message: Some(ANSWER.into()),
            bytes: "Two words ".len() as u64,
        };
        assert!(
            writer.held.borrow().contains(&asked),
            "it asks on from the text held"
        );
        assert!(says(&cx, "Two words then more"), "{:?}", cx.texts());
        let rising: Vec<bool> = (1..=4).map(|word| rises(&cx, word)).collect();
        assert_eq!(rising, [false, false, true, true]);
    }
}

#[test]
fn the_posted_message_takes_the_answers_row_and_the_room_lists_it_once() {
    let writer = Writer::at(None, "Two words");
    let (mut cx, view, talk) = opened_with(writer.answers());
    talk.rows.borrow_mut().push(MsgRow {
        message_id: ANSWER.into(),
        ..row(4, 8, "Two words and the end")
    });
    writer.writes(&mut cx, None);
    assert!(cx.find(&answer_row()).is_some());
    assert!(cx.has_text("Two words and the end"), "{:?}", cx.texts());
    moved(&mut cx);
    let ids = |chat: &Conversation| -> Vec<String> {
        let messages = chat.messages(Pane::Timeline);
        messages.iter().map(|message| message.id.clone()).collect()
    };
    view.read(|chat| assert_eq!(ids(chat), ["m1", "m2", "m3", ANSWER]));
}

#[test]
fn an_answer_that_posts_nothing_leaves() {
    let writer = Writer::at(None, "Two words");
    let (mut cx, _view, _) = opened_with(writer.answers());
    assert!(cx.find(&answer_row()).is_some());
    writer.writes(&mut cx, None);
    assert!(cx.find(&answer_row()).is_none());
}

#[test]
fn an_answer_in_a_thread_stands_in_none_of_the_rooms_own_rows() {
    let writer = Writer::at(Some(2), "Two words");
    let (_cx, view, _) = opened_with(writer.answers());
    view.read(|chat| {
        let messages = chat.messages(Pane::Timeline);
        assert!(messages.iter().all(|message| message.id != ANSWER));
        assert_eq!(chat.room.as_ref().unwrap().writers.len(), 1);
    });
}
