use super::*;
use view::methods::{PartRead, ReadPart, TellShown, WatchReadParts};

fn with_replies() -> Talk {
    let talk = one_reply_under_2();
    talk.replies.borrow_mut().extend([
        MsgRow {
            thread: Some(1),
            ..row(5, 8, "another thread")
        },
        MsgRow {
            thread: Some(2),
            ..row(6, 8, "farther down")
        },
    ]);
    talk
}

fn threaded(cx: &mut TestAppContext) -> String {
    let path = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(path.clone());
    cx.run_until_parked();
    path
}

#[test]
fn messages_wait_for_their_own_appearance_and_only_advance_their_part() {
    for phone in [false, true] {
        let (mut cx, view, _) = open_on(with_replies(), |_| {});
        cx.simulate_touch(phone);
        let path = threaded(&mut cx);
        assert!(cx.host().requests::<TellShown>().is_empty());
        appeared(&mut cx, 3);
        let reports = cx.host().requests::<TellShown>();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].read_to, 3);
        assert!(reports[0].threads.is_empty());
        assert!(cx.find("chat-shown-m3").is_none());
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<TellShown>().len(), 1);
        appeared(&mut cx, 4);
        let reports = cx.host().requests::<TellShown>();
        let seen = reports.last().unwrap();
        assert_eq!(seen.threads, [(2, 4)]);
        assert_eq!(seen.read_to, 0);
        assert_eq!(seen.since, 0);
        assert_eq!(seen.conversation, path);
        cx.host().stream::<HostVisible>().send(false);
        cx.run_until_parked();
        assert!(cx.find("chat-shown-m6").is_none());
        cx.host().stream::<HostVisible>().send(true);
        cx.run_until_parked();
        appeared(&mut cx, 6);
        let reports = cx.host().requests::<TellShown>();
        assert_eq!(reports.last().unwrap().threads, [(2, 6)]);
    }
}

#[test]
fn each_reply_button_follows_only_its_own_position_not_an_older_display_origin() {
    for phone in [false, true] {
        let (mut cx, _view, _) = open_on(with_replies(), |cx| {
            let _ = cx.host().stream::<WatchReadParts>();
        });
        cx.simulate_touch(phone);
        let conversation = threaded(&mut cx);
        let expected = [1, 2].map(|root| ReadPart {
            conversation: conversation.clone(),
            thread: Some(root),
        });
        let requests = cx.host().requests::<WatchReadParts>();
        assert_eq!(requests.last().unwrap(), &expected);
        let parts = cx.host().stream::<WatchReadParts>();
        let dots = |cx: &TestAppContext| {
            [1, 2].map(|root| cx.find(&format!("chat-unread-replies-{root}")).is_some())
        };
        assert_eq!(dots(&cx), [false, false]);
        let old = PartRead {
            display_after: Some(5),
            ..PartRead::default()
        };
        parts.send(vec![old.clone(), old.clone()]);
        cx.run_until_parked();
        assert_eq!(dots(&cx), [false, true]);
        let read = PartRead {
            read_to: Some(6),
            ..old.clone()
        };
        let pending = PartRead {
            unread_notices: 1,
            ..old.clone()
        };
        parts.send(vec![pending, read.clone()]);
        cx.run_until_parked();
        assert_eq!(dots(&cx), [true, false]);
        parts.send(vec![old, read]);
        cx.run_until_parked();
        assert_eq!(dots(&cx), [false, false]);
        assert!(cx.host().requests::<TellShown>().is_empty());
    }
}

#[test]
fn a_whole_room_needs_the_last_row_in_view_at_the_foot() {
    let (mut cx, view, _) = open_on(one_reply_under_2(), |_| {});
    framed_whole(&mut cx);
    let tail = |cx: &mut TestAppContext, at_tail| {
        cx.update(&view, |chat, _, cx| {
            chat.room.as_mut().unwrap().at_tail = at_tail;
            cx.notify();
        });
        cx.run_until_parked();
    };
    tail(&mut cx, false);
    appeared(&mut cx, 3);
    let reports = cx.host().requests::<TellShown>();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].threads.is_empty());
    tail(&mut cx, true);
    assert_eq!(cx.host().requests::<TellShown>().len(), 1);
    appeared(&mut cx, 3);
    let reports = cx.host().requests::<TellShown>();
    assert_eq!(reports.last().unwrap().threads, [(2, 4)]);
}
