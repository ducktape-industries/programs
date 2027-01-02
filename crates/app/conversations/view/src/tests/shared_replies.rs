//! A reply also posted to the channel stands in the timeline under its own number. Every control on
//! it opens the whole thread it is in, on that reply, wherever the thread opens.
use super::frame::{framed, places_of, thread_opened_by, told};
use super::*;
use conversations::frame::{ThreadOpen, ThreadOpened};
use conversations::{Query, Reply};
use view::methods::{FrameAsk, FrameAsking};

const ROOT: u64 = 2;

fn replies_after(newest_root: u64) -> [u64; 3] {
    [newest_root + 1, newest_root + 2, newest_root + 3]
}

fn shared_after(newest_root: u64) -> u64 {
    newest_root + 2
}

pub(super) fn talk_with_roots(newest_root: u64) -> Talk {
    let talk = Talk::new();
    let reply = |seq: u64| MsgRow {
        thread: Some(ROOT),
        ..row(seq, 8, "a reply")
    };
    let mut rows: Vec<MsgRow> = (1..=newest_root).map(|seq| row(seq, 7, "a root")).collect();
    rows.push(reply(shared_after(newest_root)));
    *talk.rows.borrow_mut() = rows;
    *talk.replies.borrow_mut() = replies_after(newest_root).map(reply).to_vec();
    talk
}

pub(super) fn a_page_showing_the_shared_reply(
    newest_root: u64,
    touch: bool,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let talk = talk_with_roots(newest_root);
    let answering = talk.clone();
    let (mut cx, view, _) = open_on(talk, |cx| {
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| {
                Ok(match query {
                    Query::InTimelineAt { seqs, .. } => Reply::InTimeline(seqs),
                    query => answering.answer(query),
                })
            });
        prepare(cx);
    });
    cx.simulate_touch(touch);
    cx.simulate_resize(800., 600.);
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view)
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn replied_in_a_thread(reply: u64, touch: bool) -> String {
    match touch {
        true => format!("chat-message-m{reply}-replies"),
        false => format!("chat-message-m{reply}-in-thread"),
    }
}

fn threads_open(view: &Entity<Conversation>) -> Vec<u64> {
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the page is open");
        room.threads.roots().collect()
    })
}

/// The message the room was last sent to.
fn sent_to(view: &Entity<Conversation>) -> Option<u64> {
    view.read(|chat| chat.timeline_drawn.borrow().opened_on)
}

fn the_whole_thread_is_open_on(view: &Entity<Conversation>, newest_root: u64) {
    assert_eq!(threads_open(view), [ROOT], "the thread is kept by its root");
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the page is open");
        let thread = room.threads.get(ROOT).expect("the thread is open");
        let replies = thread.replies.ready().into_iter().flatten();
        let held: Vec<u64> = replies.map(|row| row.seq).collect();
        assert_eq!(held, replies_after(newest_root), "every reply of it");
        let on_the_reply = (Pane::Thread(ROOT), shared_after(newest_root));
        assert_eq!(room.focused, Some(on_the_reply));
    });
    assert_eq!(sent_to(view), Some(ROOT), "the room is where the box opens");
}

#[test]
fn replied_in_a_thread_opens_the_whole_thread_on_the_reply_pressed() {
    for touch in [false, true] {
        let (mut cx, view) = a_page_showing_the_shared_reply(3, touch, |_| {});
        press(&mut cx, &replied_in_a_thread(shared_after(3), touch));
        the_whole_thread_is_open_on(&view, 3);
    }
}

#[test]
fn each_control_a_pointer_has_on_the_reply_opens_that_thread() {
    let reply = format!("chat-message-m{}", shared_after(3));
    let strip = format!("{reply}-thread");
    let more = format!("{reply}-more");
    for presses in [vec![strip.as_str()], vec![more.as_str(), "chat-menu-reply"]] {
        let (mut cx, view) = a_page_showing_the_shared_reply(3, false, |_| {});
        for key in &presses {
            press(&mut cx, key);
        }
        the_whole_thread_is_open_on(&view, 3);
    }
}

#[test]
fn a_reader_who_cannot_write_opens_the_thread_of_the_reply_too() {
    let strip = format!("chat-message-m{}-thread", shared_after(3));
    let (mut cx, view) = a_page_showing_the_shared_reply(3, false, |_| {});
    cx.host().stream::<HostSession>().send(Session {
        account: None,
        ..session()
    });
    cx.run_until_parked();
    assert!(view.read(|chat| !chat.may_write()));
    press(&mut cx, &strip);
    the_whole_thread_is_open_on(&view, 3);
}

#[test]
fn a_second_press_lands_on_the_reply_again_and_only_the_roots_own_count_hides_the_thread() {
    for touch in [false, true] {
        let (mut cx, view) = a_page_showing_the_shared_reply(3, touch, |_| {});
        let shared = replied_in_a_thread(shared_after(3), touch);
        press(&mut cx, &shared);
        cx.update(&view, |chat, _, cx| {
            chat.jump_latest(Pane::Thread(ROOT), cx);
        });
        cx.run_until_parked();
        press(&mut cx, &shared);
        the_whole_thread_is_open_on(&view, 3);
        press(&mut cx, &format!("chat-message-m{ROOT}-replies"));
        assert!(threads_open(&view).is_empty());
    }
}

#[test]
fn a_root_the_timeline_does_not_hold_is_read_and_its_thread_opens_below_it() {
    let newest_root = 200;
    for touch in [false, true] {
        let (mut cx, view) = a_page_showing_the_shared_reply(newest_root, touch, |_| {});
        let holds_the_root = |view: &Entity<Conversation>| {
            view.read(|chat| {
                let room = chat.room.as_ref().expect("the page is open");
                let mut rows = room.messages.ready().into_iter().flatten();
                rows.any(|row| row.seq == ROOT)
            })
        };
        assert!(!holds_the_root(&view), "the newest page alone is held");
        press(
            &mut cx,
            &replied_in_a_thread(shared_after(newest_root), touch),
        );
        assert!(holds_the_root(&view));
        the_whole_thread_is_open_on(&view, newest_root);
    }
}

#[test]
fn an_embedder_is_asked_for_the_thread_on_the_reply_and_opens_it_beside_or_leaves_it_below() {
    for touch in [false, true] {
        for opened in [ThreadOpened::Opened, ThreadOpened::Below] {
            let mut asked_by = None;
            let (mut cx, view) = a_page_showing_the_shared_reply(3, touch, |cx| {
                let _ = told(cx);
                asked_by = Some(thread_opened_by(cx, opened));
            });
            let asked = asked_by.expect("the frame's ask is answered");
            framed(&mut cx, None, true);
            press(&mut cx, &replied_in_a_thread(shared_after(3), touch));
            let on_the_reply = ThreadOpen {
                at: Address::of(a_page()),
                root: ROOT,
                seq: Some(shared_after(3)),
                landing: false,
                reply: false,
                root_row: Vec::new(),
                unasked: false,
            };
            assert_eq!(places_of(&asked), [on_the_reply], "asked once");
            match opened {
                ThreadOpened::Below => the_whole_thread_is_open_on(&view, 3),
                ThreadOpened::Opened => {
                    assert!(threads_open(&view).is_empty());
                    let stands = view.read(|chat| {
                        let room = chat.room.as_ref().expect("the page is open");
                        (room.landed, room.target)
                    });
                    assert_eq!(stands, (false, 0), "the reader stays where they read");
                }
            }
        }
    }
}

#[test]
fn an_embedder_is_told_which_press_opens_a_thread_to_write_in_it() {
    let reply = format!("chat-message-m{}", shared_after(3));
    let (strip, more) = (format!("{reply}-thread"), format!("{reply}-more"));
    let shared = replied_in_a_thread(shared_after(3), false);
    let to_write = vec![more.as_str(), "chat-menu-reply"];
    for (presses, writes) in [
        (vec![strip.as_str()], true),
        (to_write, true),
        (vec![shared.as_str()], false),
    ] {
        let mut asked_by = None;
        let (mut cx, _view) = a_page_showing_the_shared_reply(3, false, |cx| {
            let _ = told(cx);
            asked_by = Some(thread_opened_by(cx, ThreadOpened::Opened));
        });
        let asked = asked_by.expect("the frame's ask is answered");
        framed(&mut cx, None, true);
        for key in &presses {
            press(&mut cx, key);
        }
        let told: Vec<bool> = asked.borrow().iter().map(|open| open.reply).collect();
        assert_eq!(told, [writes], "{presses:?}");
    }
}

#[test]
fn a_route_to_the_reply_in_its_thread_lands_on_it_in_a_pane_of_its_own() {
    let (mut cx, view) = a_page_showing_the_shared_reply(3, false, |_| {});
    let thread = crate::place::in_thread(&Address::of(a_page()).place_key(), Some(ROOT));
    let route = conversations::link::path(&thread, Some(shared_after(3))).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert_eq!(threads_open(&view), [ROOT]);
    let target = view.read(|chat| chat.thread(ROOT).map(|thread| thread.target));
    assert_eq!(target, Some(shared_after(3)));
}

#[test]
fn an_answer_that_comes_after_the_reader_left_opens_no_thread_where_they_went() {
    let (mut cx, view) = a_page_showing_the_shared_reply(3, false, |cx| {
        let _ = told(cx);
        cx.host().never::<FrameAsk>();
    });
    framed(&mut cx, None, true);
    press(&mut cx, &replied_in_a_thread(shared_after(3), false));
    let another_page = conversations::Resource::new("ducktape-industries/pages", "page", "8");
    super::attachments::go(&mut cx, &view, &Address::of(another_page));
    let below = conversations::frame::encode(&ThreadOpened::Below);
    cx.host()
        .handle::<FrameAsk>(move |_: FrameAsking| Ok(below.clone()));
    cx.host().answer_held::<FrameAsk>();
    cx.run_until_parked();
    assert!(threads_open(&view).is_empty());
    let target = view.read(|chat| chat.room.as_ref().map(|room| room.target));
    assert_eq!(target, Some(0));
}

#[test]
fn a_shared_reply_still_on_its_way_opens_the_thread_it_was_written_in() {
    let (mut cx, view) = a_page_showing_the_shared_reply(3, false, |_| {});
    cx.host().never::<Submit<::conversations::Conversations>>();
    cx.update(&view, |chat, _, cx| {
        let target = crate::composer::Target::Post {
            channel: chat.room_id(),
            thread: Some(ROOT),
        };
        chat.drafts.entry(&target.key(), cx);
        let send = crate::composer::Send {
            body: "on its way".into(),
            quote: None,
            to_channel: true,
            over: None,
        };
        chat.post_now(target, send, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let on_its_way = view.read(|chat| {
        let room = chat.room.as_ref().expect("the page is open");
        let row = room.pending.first().expect("the send stands");
        (row.seq, row.message_id.clone())
    });
    assert_eq!(on_its_way.0, 0, "it has no number yet");
    press(&mut cx, &format!("chat-message-{}-in-thread", on_its_way.1));
    assert_eq!(threads_open(&view), [ROOT]);
    assert_eq!(sent_to(&view), Some(ROOT));
}
