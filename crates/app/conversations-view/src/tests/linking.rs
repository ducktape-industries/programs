//! What links a message itself, as conversations' `Linking` tells it: its card under that message and its
//! line at the thread's foot, on a wide pane and a phone, though nobody wrote its link there.
use super::linked::{Works, done, foot_says, linking as writing, standing, task, tasks_wrote};
use super::*;
use ::store::standings::Stage;
use conversations::{Between, Linking};

fn links(root: u64, seq: u64, n: u64) -> Linking {
    Linking {
        root,
        seq,
        link: task(n),
    }
}

fn shows(cx: &TestAppContext, seq: u64, n: u64) -> bool {
    let card = format!("chat-message-m{seq}-linking-{}-unfold", task(n));
    cx.find(&card).is_some()
}

fn under_way(tasks: impl IntoIterator<Item = u64>) -> Works {
    let works = Works::default();
    let stand = tasks.into_iter().map(|n| (n, standing(Stage::UnderWay, 5)));
    works.standings.replace(stand.collect());
    works
}

fn in_a_room(
    talk: Talk,
    linking: Vec<Linking>,
    works: &Works,
    phone: bool,
) -> (TestAppContext, Entity<Conversation>, Talk) {
    talk.linking.replace(linking);
    let (mut cx, view, talk) = open_on(talk, |cx| works.serve(cx));
    cx.simulate_touch(phone);
    if phone {
        cx.simulate_resize(390., 640.);
    }
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view, talk)
}

fn with_a_reply(reply: impl FnOnce(MsgRow) -> MsgRow) -> Talk {
    let talk = Talk::new();
    let row = MsgRow {
        thread: Some(2),
        ..row(10, 8, "on it")
    };
    talk.replies.borrow_mut().push(reply(row));
    talk
}

#[test]
fn a_message_shows_the_task_that_links_it_though_nobody_wrote_its_link() {
    for phone in [false, true] {
        let works = under_way([7]);
        let told_twice = vec![links(2, 2, 7), links(2, 2, 7)];
        let (mut cx, _view, talk) = in_a_room(Talk::new(), told_twice, &works, phone);
        assert!(shows(&cx, 2, 7), "on a phone: {phone}");
        assert!(!shows(&cx, 1, 7));
        let titles = cx.texts().into_iter().filter(|text| text == "Task 7");
        assert_eq!(titles.count(), 1);

        works.standings.replace(vec![(7, standing(done(), 0))]);
        tasks_wrote(&mut cx);
        assert!(shows(&cx, 2, 7), "a finished task stays where it was asked");
        assert!(cx.has_text("Done"));

        talk.linking.borrow_mut().clear();
        moved(&mut cx);
        assert!(!shows(&cx, 2, 7), "its task let the message go");
    }
}

#[test]
fn a_reply_on_screen_that_writes_the_link_draws_its_one_card() {
    let talk = with_a_reply(|reply| writing(reply, &task(7)));
    let linking = vec![links(2, 2, 7), links(2, 2, 8)];
    let (mut cx, _view, _talk) = in_a_room(talk, linking, &under_way([7, 8]), false);
    assert!(shows(&cx, 2, 7), "the reply is not on screen");
    cx.simulate_click("chat-message-m2-replies");
    cx.run_until_parked();
    assert!(!shows(&cx, 2, 7));
    assert!(cx.find("chat-message-m10-block-0-embed-0-unfold").is_some());
    assert!(shows(&cx, 2, 8), "no message writes this one");
}

#[test]
fn a_reply_shows_the_task_that_links_it_and_the_threads_foot_lists_it() {
    let talk = with_a_reply(|reply| reply);
    let linking = vec![links(2, 10, 7)];
    let (mut cx, _view, _talk) = in_a_room(talk, linking, &under_way([7]), false);
    assert!(!cx.has_text("Task 7"), "its thread is closed");
    cx.simulate_click("chat-message-m2-replies");
    cx.run_until_parked();
    assert!(shows(&cx, 10, 7));
    assert!(!shows(&cx, 2, 7));
    assert!(foot_says(&cx).contains(&"Task 7".to_owned()));
}

#[test]
fn a_deleted_message_shows_none() {
    let talk = with_a_reply(|reply| reply);
    talk.rows.borrow_mut()[1].deleted = true;
    let linking = vec![links(2, 2, 7), links(3, 3, 8)];
    let (cx, _view, _talk) = in_a_room(talk, linking, &under_way([7, 8]), false);
    assert!(!shows(&cx, 2, 7));
    assert!(shows(&cx, 3, 8));
}

#[test]
fn every_task_shows_though_one_page_does_not_hold_them() {
    let tasks = 100..160;
    let linking = tasks.clone().map(|n| links(2, 2, n)).collect();
    let (cx, _view, talk) = in_a_room(Talk::new(), linking, &under_way(tasks.clone()), true);
    for n in tasks {
        assert!(shows(&cx, 2, n), "task {n}");
    }
    let held = Between {
        from: 1,
        before: None,
    };
    let asked = talk.asked_linking.borrow();
    assert_eq!(asked.last(), Some(&vec![held]), "the messages held alone");
}
