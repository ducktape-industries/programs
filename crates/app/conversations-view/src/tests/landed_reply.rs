//! A notice or a link that names a reply shows that reply, wherever its reader stood: the thread opens on
//! it below its message, and its list asks for the row, which the app answers through the thread's box
//! and the room's list around it.
use conversations::Query;
use conversations::frame::Given;
use view::wire::{ListCommand, ListOffset, Node};

use super::card::{a_links_card, framing_on};
use super::frame::framed;
use super::older::{a_reader_of, answers, room, routes, talk_of};
use super::threads::{list_rests_at_its_end, list_shows};
use super::*;

const ROOT: u64 = 149;
const REPLY: u64 = 151;
const ROW_OF_THE_REPLY: usize = 1;

fn reads_the_room(talk: &Talk, touch: bool) -> (TestAppContext, Entity<Conversation>) {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    cx.simulate_touch(touch);
    let view = cx.open::<Conversation>();
    cx.memo_checks(false);
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.simulate_resize(800., 600.);
    framed(&mut cx, None, true);
    routes(&mut cx, &room(), None);
    cx.run_until_parked();
    (cx, view)
}

fn row_of_the_root(view: &Entity<Conversation>) -> usize {
    let is_the_root = |key: &String| *key == format!("m{ROOT}");
    let row = view.read(|chat| {
        let drawn = chat.timeline_drawn.borrow();
        drawn.keys.iter().position(is_the_root)
    });
    row.expect("the message is among the rows held")
}

/// Where one list was sent. Its last commands stand in the frames that give it none, so a new
/// revision alone says it was told something.
#[derive(Default)]
struct Sent {
    revision: u64,
    to: Vec<ListCommand>,
}

impl Sent {
    fn hears(&mut self, cx: &TestAppContext, pane: &str) {
        let Some(Node::List {
            revision, commands, ..
        }) = cx.find(pane).and_then(list_in)
        else {
            return;
        };
        if std::mem::replace(&mut self.revision, *revision) != *revision {
            let sent = commands.iter().filter(|told| says_where(told));
            self.to.extend(sent.cloned());
        }
    }
}

/// Where the room's list and the thread's were sent since the view opened, or since `from_here`.
#[derive(Default)]
struct Told {
    room: Sent,
    thread: Sent,
}

impl Told {
    fn from_here(cx: &TestAppContext, root: u64) -> Self {
        let mut told = Self::default();
        told.hears(cx, root);
        told.room.to.clear();
        told.thread.to.clear();
        told
    }

    fn hears(&mut self, cx: &TestAppContext, root: u64) {
        self.room.hears(cx, "chat-timeline");
        self.thread.hears(cx, &format!("chat-thread-below-{root}"));
    }

    fn until_all_is_read(mut self, cx: &mut TestAppContext, root: u64) -> Self {
        loop {
            let report = cx.tick(Vec::new());
            self.hears(cx, root);
            let is_read = !report.busy & (report.requests == 0);
            if is_read {
                return self;
            }
        }
    }

    fn opens_on_the_reply(&self) -> bool {
        self.thread.to.contains(&stands_on_the_reply())
    }

    fn shows_the_reply(&self) -> bool {
        let shown = [
            stands_on_the_reply(),
            ListCommand::ScrollToRevealItem(ROW_OF_THE_REPLY),
        ];
        self.thread.to.ends_with(&shown)
    }
}

fn stands_on_the_reply() -> ListCommand {
    ListCommand::ScrollTo(ListOffset {
        item_ix: ROW_OF_THE_REPLY,
        offset_in_item: 0.,
    })
}

fn says_where(command: &ListCommand) -> bool {
    matches!(
        command,
        ListCommand::ScrollTo(_)
            | ListCommand::ScrollToEnd
            | ListCommand::ScrollToRevealItem(_)
            | ListCommand::PauseFollowingTail
    )
}

fn holds_what_a_thread_reads(cx: &TestAppContext, talk: &Talk) {
    use conversations::Rows::{Replies, RepliesFrom};
    let answering = talk.clone();
    let host = cx.host();
    host.handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
        let is_of_a_thread = matches!(
            query,
            Query::Reread {
                read: Replies { .. } | RepliesFrom { .. },
                ..
            }
        );
        (!is_of_a_thread).then(|| Ok(answers(&answering, query)))
    });
}

fn answers_what_waits(cx: &TestAppContext, talk: &Talk) {
    let answering = talk.clone();
    let host = cx.host();
    host.handle::<Ask<::conversations::Conversations>>(move |query| Ok(answers(&answering, query)));
    host.answer_held::<Ask<::conversations::Conversations>>();
}

#[test]
fn a_reply_is_shown_wherever_its_reader_stood() {
    for touch in [false, true] {
        let stood: [fn(&mut TestAppContext, usize); 3] = [
            |cx, root| list_shows(cx, root - 1..root + 2),
            |cx, root| list_shows(cx, root..root + 1),
            |cx, _| list_shows(cx, 0..3),
        ];
        for (at, stands) in stood.into_iter().enumerate() {
            let (mut cx, view) = reads_the_room(&talk_of(40, 3), touch);
            let root = row_of_the_root(&view);
            stands(&mut cx, root);
            routes(&mut cx, &room(), Some(REPLY));
            let told = Told::default().until_all_is_read(&mut cx, ROOT);
            assert!(
                told.shows_the_reply(),
                "{at}, {touch}: {:?}",
                told.thread.to
            );
        }
    }
}

#[test]
fn a_room_opened_by_a_notice_shows_the_reply_it_names() {
    let (mut cx, _view) = framing_on(&talk_of(40, 3), REPLY, Given::default(), |_| {});
    let told = Told::default().until_all_is_read(&mut cx, ROOT);
    assert!(told.shows_the_reply(), "{:?}", told.thread.to);
}

#[test]
fn a_room_at_its_end_opens_down_from_the_root_of_a_reply_also_posted_to_it() {
    let talk = talk_of(40, 3);
    let also_posted = talk.message(REPLY).expect("the reply is said");
    talk.rows.borrow_mut().push(also_posted);
    let (mut cx, view) = reads_the_room(&talk, false);
    let end = view.read(|chat| chat.timeline_drawn.borrow().keys.len());
    list_rests_at_its_end(&mut cx, "chat-timeline", end - 4..end);
    let told = Told::from_here(&cx, ROOT);
    routes(&mut cx, &room(), Some(REPLY));
    let told = told.until_all_is_read(&mut cx, ROOT);
    let lets_go_of_its_end = told.room.to.contains(&ListCommand::PauseFollowingTail);
    assert!(lets_go_of_its_end, "{:?}", told.room.to);
    let is_a_jump = |told: &ListCommand| matches!(told, ListCommand::ScrollTo(_));
    let is_made_anew = told.room.to.iter().any(is_a_jump);
    assert!(!is_made_anew, "{:?}", told.room.to);
    assert!(told.shows_the_reply(), "{:?}", told.thread.to);
}

#[test]
fn a_reply_pressed_again_is_shown_again() {
    let (mut cx, _view) = reads_the_room(&talk_of(40, 3), false);
    for pressed in [Some(REPLY), None] {
        routes(&mut cx, &room(), pressed);
        cx.run_until_parked();
    }
    list_shows(&mut cx, 0..3);
    let told = Told::from_here(&cx, ROOT);
    routes(&mut cx, &room(), Some(REPLY));
    let told = told.until_all_is_read(&mut cx, ROOT);
    assert!(told.shows_the_reply(), "{:?}", told.thread.to);
}

#[test]
fn a_page_goes_to_the_reply_and_not_back_to_the_message_over_it() {
    let (mut cx, _view) = framing_on(&talk_of(40, 3), REPLY, Given::default(), |_| {});
    cx.run_until_parked();
    routes(&mut cx, &room(), None);
    cx.run_until_parked();
    let told = Told::from_here(&cx, ROOT);
    routes(&mut cx, &room(), Some(REPLY));
    let told = told.until_all_is_read(&mut cx, ROOT);
    assert!(told.shows_the_reply(), "{:?}", told.thread.to);
    let is_an_ask = |told: &ListCommand| matches!(told, ListCommand::ScrollToRevealItem(_));
    let asked_for_the_root = told.room.to.iter().any(is_an_ask);
    assert!(!asked_for_the_root, "{:?}", told.room.to);
}

#[test]
fn whoever_goes_on_reading_before_the_replies_come_is_left_there() {
    for goes_on in [false, true] {
        let talk = talk_of(40, 3);
        let (mut cx, view) = reads_the_room(&talk, false);
        holds_what_a_thread_reads(&cx, &talk);
        routes(&mut cx, &room(), Some(REPLY));
        cx.run_until_parked();
        for above in [1, 1 + usize::from(goes_on)] {
            let root = row_of_the_root(&view);
            list_shows(&mut cx, root - above..root + 2);
        }
        let told = Told::from_here(&cx, ROOT);
        answers_what_waits(&cx, &talk);
        let told = told.until_all_is_read(&mut cx, ROOT);
        assert!(told.opens_on_the_reply(), "{:?}", told.thread.to);
        assert_eq!(told.shows_the_reply(), !goes_on, "{:?}", told.thread.to);
    }
}

#[test]
fn a_card_of_a_reply_moves_nothing_around_it() {
    let (mut cx, _view) = framing_on(&talk_of(40, 3), REPLY, a_links_card(), |_| {});
    let told = Told::default().until_all_is_read(&mut cx, ROOT);
    assert!(told.opens_on_the_reply(), "{:?}", told.thread.to);
    assert!(!told.shows_the_reply(), "{:?}", told.thread.to);
}
