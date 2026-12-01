//! The embed contract: what the frame is handed (`host.framed`), what it tells its embedder
//! (`host.frame_tell`) and the thread it asks it to open (`host.frame_ask`).
use super::*;
use conversations::frame::{Given, SHOWN, Shown, THREAD_OPEN, ThreadOpen, ThreadOpened};
use view::methods::{FrameAsk, FrameAsking, FrameGiven, FrameTell, Framed};

fn told(cx: &mut TestAppContext) -> Rc<RefCell<Vec<FrameAsking>>> {
    let told = Rc::new(RefCell::new(Vec::new()));
    let heard = told.clone();
    cx.host().handle::<FrameTell>(move |asking| {
        heard.borrow_mut().push(asking);
        Ok(())
    });
    told
}

fn framed(cx: &mut TestAppContext, entry: Option<u64>, hears: bool) {
    let given = borsh::to_vec(&Given { entry }).expect("a given encodes");
    cx.host()
        .stream::<FrameGiven>()
        .send(Framed { given, hears });
    cx.run_until_parked();
}

fn shown(asking: &FrameAsking) -> Shown {
    assert_eq!(asking.kind, SHOWN);
    borsh::from_slice(&asking.body).expect("a shown decodes")
}

#[test]
fn a_frame_that_hears_is_told_what_is_on_screen_once_each_time_it_moves() {
    let mut told_to = None;
    let (mut cx, view, _) = opened_with(|cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, true);
    let first = told
        .borrow()
        .last()
        .map(shown)
        .expect("the frame told what it shows");
    assert_eq!(first.at, at());
    assert_eq!(first.threads, Vec::new());
    let count = told.borrow().len();
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(
        told.borrow().len(),
        count,
        "a frame that moved nothing tells nothing"
    );
}

#[test]
fn a_frame_nobody_hears_tells_nothing() {
    let mut told_to = None;
    let (mut cx, _view, _) = opened_with(|cx| told_to = Some(told(cx)));
    let told = told_to.expect("the frame's tell is answered");
    framed(&mut cx, None, false);
    assert!(told.borrow().is_empty());
}

#[test]
fn the_entry_the_embedder_hands_stands_the_unread_line_past_it() {
    let (mut cx, view, _) = opened();
    assert!(
        cx.find("chat-unread-marker").is_none(),
        "nothing handed, nothing unread"
    );
    framed(&mut cx, Some(1), false);
    view.read(|chat| assert_eq!(chat.reads.boundary, 1));
    assert!(
        chat_framed(&view),
        "a frame that is handed an entry is embedded"
    );
    assert!(cx.find("chat-unread-marker").is_some());
}

fn chat_framed(view: &Entity<Conversation>) -> bool {
    view.read(|chat| chat.framed)
}

fn thread_opened_by(cx: &mut TestAppContext, opened: ThreadOpened) -> Rc<RefCell<Vec<ThreadOpen>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    cx.host().handle::<FrameAsk>(move |asking| {
        assert_eq!(asking.kind, THREAD_OPEN);
        let open = borsh::from_slice(&asking.body).expect("a thread open decodes");
        heard.borrow_mut().push(open);
        Ok(borsh::to_vec(&opened).expect("an answer encodes"))
    });
    asked
}

#[test]
fn a_hearing_embedder_is_asked_to_open_a_thread_and_one_it_opens_stays_shut_below() {
    for (opened, below) in [(ThreadOpened::Opened, false), (ThreadOpened::Below, true)] {
        let mut asked_by = None;
        let (mut cx, view, _) = opened_with(|cx| asked_by = Some(thread_opened_by(cx, opened)));
        let asked = asked_by.expect("the frame's ask is answered");
        let _ = told(&mut cx);
        framed(&mut cx, None, true);
        cx.update(&view, |chat, _, cx| {
            cx.notify();
            chat.open_thread(2, cx);
        });
        cx.run_until_parked();
        assert_eq!(*asked.borrow(), [ThreadOpen { at: at(), root: 2 }]);
        let shown = view.read(|chat| {
            chat.room
                .as_ref()
                .is_some_and(|room| room.threads.contains_key(&2))
        });
        assert_eq!(shown, below, "{opened:?}");
    }
}

#[test]
fn a_frame_nobody_hears_opens_its_threads_below_unasked() {
    let (mut cx, view, _) = opened();
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.open_thread(2, cx);
    });
    cx.run_until_parked();
    view.read(|chat| {
        assert!(
            chat.room
                .as_ref()
                .is_some_and(|room| room.threads.contains_key(&2))
        )
    });
}

#[test]
fn a_given_carrying_fields_this_view_does_not_know_still_stands_its_unread_line() {
    let (mut cx, view, _) = opened();
    let mut given = borsh::to_vec(&Given { entry: Some(1) }).expect("a given encodes");
    given.extend([1, 2, 3]);
    cx.host().stream::<FrameGiven>().send(Framed {
        given,
        hears: false,
    });
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.reads.boundary, 1));
}
