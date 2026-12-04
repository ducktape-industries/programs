//! The embed contract: what the frame is handed (`host.framed`), what it tells its embedder
//! (`host.frame_tell`) and the thread it asks it to open (`host.frame_ask`).
use super::*;
use conversations::frame::{
    Given, PART_LABEL, PART_OPEN, PartOpen, PartOpened, SHOWN, Shown, THREAD_OPEN, ThreadOpen,
    ThreadOpened,
};
use view::methods::{FrameAsk, FrameAsking, FrameGiven, FrameTell, Framed, LinkOpen};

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

#[test]
fn a_frame_lands_on_the_message_its_link_names_and_a_link_conversations_refuses_opens_none() {
    let message = conversations::link::path(&at(), Some(2)).join("/");
    let unmarked = message.replacen('@', "", 1);
    let segments: Vec<&str> = unmarked.split('/').collect();
    let refused = conversations::link::of(&segments);
    assert!(refused.is_none(), "{unmarked} names no conversation");
    for (route, opens) in [(message, Some((place(), 2))), (unmarked, None)] {
        let mut cx = TestAppContext::new();
        configure(&mut cx, &Talk::new());
        let view = cx.open::<Conversation>();
        cx.run_until_parked();
        cx.host().stream::<HostSession>().send(session());
        cx.host().stream::<HostVisible>().send(true);
        framed(&mut cx, None, false);
        cx.host().stream::<HostRoute>().send(route.clone());
        cx.run_until_parked();
        view.read(|chat| {
            let open = chat
                .room
                .as_ref()
                .map(|room| (room.id.clone(), room.target));
            assert_eq!(open, opens, "{route}");
        });
        match opens {
            Some(_) => assert!(cx.has_text("hi there"), "{route}"),
            None => assert!(cx.has_text(words::NO_CONVERSATION), "{route}"),
        }
    }
}

fn the_page() -> Address {
    Address::of(at().resource)
}

fn commented() -> MsgRow {
    let path = conversations::link::path(&at(), Some(2));
    let segments: Vec<&str> = path.iter().map(String::as_str).collect();
    let notice = conversations::Notice {
        kind: "activity".into(),
        group: "m2".into(),
        subject: "Commented".into(),
        link: ducklink::path(conversations::PROGRAM, &segments),
        status: conversations::message::Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    MsgRow {
        root_key: the_page().root_key(),
        seq: 4,
        message_id: "parent.m2".into(),
        height: 1,
        blocks: vec![conversations::Block::Notice(notice)],
        text: "Commented".into(),
        ..MsgRow::by(Principal::Account(8))
    }
}

fn parts_answered(cx: &mut TestAppContext, opened: PartOpened) -> Rc<RefCell<Vec<FrameAsking>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    cx.host().handle::<FrameAsk>(move |asking| {
        let answer = match asking.kind.as_str() {
            PART_LABEL => borsh::to_vec(&Some("Ship the beta".to_owned())),
            PART_OPEN => borsh::to_vec(&opened),
            _ => Ok(Vec::new()),
        };
        heard.borrow_mut().push(asking);
        Ok(answer.expect("an answer encodes"))
    });
    asked
}

#[test]
fn a_comment_below_reads_as_its_quote_under_the_parts_name_and_opens_where_the_embedder_says() {
    for (opened, opens_the_link) in [(PartOpened::Opened, false), (PartOpened::Elsewhere, true)] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = vec![commented()];
        *talk.quoted.borrow_mut() = vec![row(2, 7, "the beta needs a date")];
        let mut asked_by = None;
        let page = conversations::link::path(&the_page(), None).join("/");
        let (mut cx, _view, _) =
            open_at(talk, page, |cx| asked_by = Some(parts_answered(cx, opened)));
        let asked = asked_by.expect("the frame's asks are answered");
        let _ = told(&mut cx);
        framed(&mut cx, None, true);
        assert!(
            cx.has_text("Ship the beta"),
            "the block's text, as its embedder shortens it, above the comment"
        );
        assert!(cx.has_text("eddy"), "the comment's author");
        assert!(
            cx.has_text("the beta needs a date"),
            "the comment reads as it reads now"
        );
        cx.simulate_click("chat-message-parent.m2-block-0-source");
        cx.run_until_parked();
        let open: Vec<PartOpen> = (asked.borrow().iter())
            .filter(|asking| asking.kind == PART_OPEN)
            .map(|asking| borsh::from_slice(&asking.body).expect("a part open decodes"))
            .collect();
        assert_eq!(open, [PartOpen { at: at(), seq: 2 }]);
        assert_eq!(
            !cx.host().requests::<LinkOpen>().is_empty(),
            opens_the_link,
            "the link opens only where the embedder did not"
        );
    }
}
