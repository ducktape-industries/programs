//! An agent's answer against the fake host: drawn as its message while it is written, read on from
//! the text held, and its posted message in the same row once it lands. Then one heard where
//! whoever runs it says it is, which the chain is asked nothing of while it is written.
use super::heard::line as named;
use super::said_alone::{agent, holding, said_to, stands, work_of};
use super::sealed;
use super::seals::{Embedder, TO_ADA, ada_answers_sealed, takes_posts};
use super::standstill::{LINE, still};
use super::working::at_end;
use super::*;
use crate::Pane;
use agents_trait::mock::Mark;
use agents_trait::{ActivityState, Draft, LiveFeed, Now, PostFate, PostHeld};
use conversations::frame::ThreadOpened;
use harness_provider_trait::{LimitReached, Standstill};
use model_wire::forming::line;
use model_wire::{Block as Written, Event};
use std::cell::Cell;
use std::collections::BTreeMap;
use view::methods::{
    ChainHeads, FollowLane, FrameAsk, FramingGiven, Head, HostMethods, Hosted, LaneHeard,
};
use view::wire::{Node, RichTextRuns};

const ANSWER: &str = "harness-41-toolu_p";

const REPLY: u64 = 4;

#[derive(Clone)]
pub(super) struct Writer {
    at: Address,
    root: Option<u64>,
    state: Rc<RefCell<ActivityState>>,
    text: Rc<RefCell<Option<String>>>,
    /// The message its words become, and whether others may yet take their place.
    message: Rc<RefCell<String>>,
    may_give_way: Rc<Cell<bool>>,
    /// The reply the chain forms, and which attempt at it is heard.
    reply: Rc<Cell<Option<u64>>>,
    attempt: Rc<Cell<u8>>,
    /// What is said to have become of its posts, by their messages: one not named here forms still.
    fates: Rc<RefCell<BTreeMap<String, PostFate>>>,
    /// The posts asked of, last those of the last question.
    asked: Rc<RefCell<Vec<Vec<PostHeld>>>>,
    /// Why no AI account answers it, by what the chain knows.
    still: Rc<RefCell<Option<Standstill>>>,
}

impl Writer {
    fn at(root: Option<u64>, text: &str) -> Writer {
        Writer {
            at: at(),
            root,
            state: Rc::new(RefCell::new(ActivityState::Answering)),
            text: Rc::new(RefCell::new(Some(text.to_owned()))),
            message: Rc::new(RefCell::new(ANSWER.to_owned())),
            may_give_way: Rc::default(),
            reply: Rc::default(),
            attempt: Rc::default(),
            fates: Rc::default(),
            asked: Rc::default(),
            still: Rc::default(),
        }
    }

    /// One whose words the chain holds none of yet.
    pub(super) fn heard(root: Option<u64>) -> Writer {
        let writer = Writer::at(root, "");
        *writer.text.borrow_mut() = None;
        *writer.state.borrow_mut() = ActivityState::Preparing;
        writer.reply.set(Some(REPLY));
        writer
    }

    /// One whose reply is encrypted, so that no feed of it is named to everybody.
    pub(super) fn sealed() -> Writer {
        let writer = Writer::heard(None);
        writer.reply.set(None);
        writer
    }

    /// Its first words, of a post here or in a thread.
    pub(super) fn begins(&self, text: &str) -> Vec<Event> {
        self.begins_as(0, "toolu_p", text)
    }

    /// The first words of the post its reply makes as its block `index`.
    fn begins_as(&self, index: u64, call: &str, text: &str) -> Vec<Event> {
        let at = serde_json::to_string(&self.at).unwrap();
        let to = self.root.map(|root| format!(r#","reply_to":{root}"#));
        let to = to.unwrap_or_default();
        let block = Written::ToolUse {
            id: call.into(),
            name: agents_trait::post_input::POST.into(),
            input: String::new(),
        };
        let input = format!(r#"{{"at":{at}{to},"text":"{text}"#);
        vec![Event::Block { index, block }, grows_in(index, &input)]
    }

    fn place(&self) -> Address {
        self.at.threaded(self.root)
    }

    pub(super) fn mark(&self) -> Mark {
        Mark {
            conversation: 41,
            agent: 8,
            at: self.place(),
            state: *self.state.borrow(),
        }
    }

    /// Where its reply is said. One the chain forms after it is said nowhere yet.
    pub(super) fn feed(&self) -> Option<LiveFeed> {
        let reply = self.reply.get().filter(|reply| *reply == REPLY)?;
        Some(LiveFeed {
            conversation: 41,
            reply,
            lane: "model/live-model-feed".into(),
            node: vec![7; 32],
            ask: vec![self.attempt.get()],
            posts_as: "harness-41-".into(),
        })
    }

    fn draft(&self, held: &[PostHeld]) -> Option<Draft> {
        let text = self.text.borrow().clone()?;
        let message = self.message.borrow().clone();
        let held = held.iter().find(|held| held.message == message);
        let from = held.map_or(0, |held| held.bytes as usize);
        Some(Draft {
            at: self.place(),
            message,
            from: from as u64,
            text: text[from..].to_owned(),
            may_give_way: self.may_give_way.get(),
        })
    }

    /// What it does now, to somebody who holds `held` of its posts.
    fn now(&self, held: &[PostHeld]) -> Now {
        let fates = self.fates.borrow();
        let fate = |post: &PostHeld| fates.get(&post.message).copied();
        let fates = held
            .iter()
            .map(|post| fate(post).unwrap_or(PostFate::Forms));
        let is_answered = self.still.borrow().is_none();
        Now {
            unanswered: (!is_answered).then(|| PROVIDER.into()),
            feed: self.feed(),
            draft: self.draft(held),
            fates: fates.collect(),
            ..Now::of(41, *self.state.borrow())
        }
    }

    fn held_by(&self, asked: &agents_trait::Query) -> Vec<PostHeld> {
        let agents_trait::Query::Now { of } = asked else {
            return Vec::new();
        };
        let mut shown = of.iter().filter(|one| one.conversation == 41);
        let Some(held) = shown.find_map(|one| one.shows.clone()) else {
            return Vec::new();
        };
        self.asked.borrow_mut().push(held.clone());
        held
    }

    pub(super) fn answers(&self) -> impl FnOnce(&mut TestAppContext) + use<> {
        let writer = self.clone();
        let still = self.still.clone();
        move |cx| {
            let model = cx.host();
            model.handle::<Ask<harness_provider_trait::Asked>>(move |asked| {
                Ok(provider_said(asked, still.borrow().clone()))
            });
            cx.host().handle::<Ask<agents_trait::Asked>>(move |asked| {
                let agents = Agents {
                    marks: vec![writer.mark()],
                    now: vec![writer.now(&writer.held_by(&asked))],
                    ..Agents::default()
                };
                let answer = agents.answer(&asked);
                Ok(answer.unwrap_or_else(|| panic!("unexpected question of agents: {asked:?}")))
            });
        }
    }

    fn writes(&self, cx: &mut TestAppContext, text: &str) {
        *self.text.borrow_mut() = Some(text.to_owned());
        block_of_the_agents(cx);
    }

    /// Whoever runs it says what became of the post, and that its reply is over. No other program has
    /// said a word of that block yet, as a node tells each of them apart.
    fn ends(&self, cx: &mut TestAppContext, fate: PostFate) {
        *self.text.borrow_mut() = None;
        *self.state.borrow_mut() = ActivityState::Preparing;
        self.reply.set(None);
        self.becomes(cx, ANSWER, fate);
    }

    fn becomes(&self, cx: &mut TestAppContext, message: &str, fate: PostFate) {
        self.fates.borrow_mut().insert(message.to_owned(), fate);
        block_of_the_agents(cx);
    }
}

fn block_of_the_agents(cx: &mut TestAppContext) {
    cx.host().stand::<agents_trait::Asked>().moved();
    cx.run_until_parked();
}

const NEVER_POSTED: [PostFate; 3] = [PostFate::Failed, PostFate::Withdrawn, PostFate::BrokeOff];

pub(super) fn grows(text: &str) -> Event {
    grows_in(0, text)
}

fn grows_in(index: u64, text: &str) -> Event {
    let text = text.into();
    Event::Delta { index, text }
}

fn ends() -> Vec<Event> {
    vec![grows(r#""}"#), Event::End { index: 0 }]
}

pub(super) fn hears(cx: &mut TestAppContext, events: Vec<Event>) {
    let bytes = events.iter().flat_map(line).collect();
    let feed = cx.host().stream::<FollowLane>();
    feed.send(LaneHeard::Bytes(bytes));
    cx.run_until_parked();
}

fn questions(cx: &TestAppContext) -> usize {
    let agents = cx.host().requests::<Ask<agents_trait::Asked>>().len();
    let messages = cx
        .host()
        .requests::<Ask<conversations::Conversations>>()
        .len();
    agents + messages
}

/// How often the chain was asked what message an answer became.
fn looked_up(cx: &TestAppContext) -> usize {
    let asked = (cx.host()).requests::<Ask<conversations::Conversations>>();
    let by_id = asked
        .iter()
        .filter(|asked| matches!(asked, conversations::Query::MessageById { .. }));
    by_id.count()
}

fn answer_row() -> String {
    format!("chat-message-{ANSWER}-row")
}

fn times_listed(view: &Entity<Conversation>, pane: Pane, id: &str) -> usize {
    view.read(|chat| {
        let messages = chat.messages(pane);
        messages.iter().filter(|message| message.id == id).count()
    })
}

/// Puts the thread under the second message on the screen, alone.
fn reads_the_thread(cx: &mut TestAppContext) {
    let _ = super::frame::told(cx);
    let _ = super::frame::thread_opened_by(cx, ThreadOpened::Opened);
    super::frame::framed(cx, None, true);
    let thread = crate::place::in_thread(&place(), Some(2));
    let route = conversations::link::path(&thread, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
}

fn says(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().concat().contains(text)
}

/// The one line of a message that is still written: its words that hold their ink, those that come clear
/// with its box, and that ink.
fn written(cx: &TestAppContext, message: &str) -> (String, String, view::Hsla) {
    let line = crate::markup::block_key(&crate::fences::message_key(message), 0);
    let Node::RichText {
        text,
        runs: RichTextRuns::Highlights(runs),
        ..
    } = cx.node(&line)
    else {
        panic!("{:?}", cx.node(&line));
    };
    let piece = format!("{line}-written-{}", text.len());
    let motion = cx.interactivity(&piece).motion.as_deref();
    let comes_in = motion.is_some_and(|motion| motion.enter.is_some());
    assert!(comes_in, "its newest words come clear");
    let ink = cx.style(&piece).text.color;
    let held = runs.iter().filter(|(_, style)| style.color == ink);
    let stood = held.map(|(range, _)| range.end).max().unwrap_or(0);
    let (stood, newest) = text.split_at(stood);
    (stood.into(), newest.into(), ink.expect("it has an ink"))
}

#[test]
fn an_answer_stands_as_its_message_while_it_is_written() {
    for touch in [false, true] {
        let writer = Writer::at(None, "Two words ");
        let (mut cx, _view, _) = opened_with(writer.answers());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find(&answer_row()).is_some());
        assert!(says(&cx, "Two words"), "{:?}", cx.texts());
        writer.writes(&mut cx, "Two words then more");
        let held = PostHeld {
            message: ANSWER.into(),
            bytes: "Two words ".len() as u64,
            heard: None,
        };
        assert!(
            writer.asked.borrow().contains(&vec![held]),
            "it asks on from the text held"
        );
        assert!(says(&cx, "Two words then more"), "{:?}", cx.texts());
    }
}

#[test]
fn the_words_of_an_answer_are_one_text_as_it_is_written_as_they_are_in_its_message() {
    for touch in [false, true] {
        let writer = Writer::heard(None);
        let (mut cx, _view, talk) = opened_with(writer.answers());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let parted = |cx: &TestAppContext| {
            let (stood, newest, _) = written(cx, ANSWER);
            (stood, newest)
        };
        hears(&mut cx, writer.begins("Two words,"));
        assert_eq!(parted(&cx), (String::new(), "Two words,".into()));
        hears(&mut cx, vec![grows(" then 한국")]);
        assert_eq!(parted(&cx), ("Two words, ".into(), "then 한국".into()));
        hears(&mut cx, vec![grows("어로 쓴 말도 more")]);
        let words = "Two words, then 한국어로 쓴 말도 more";
        let ended_word = "Two words, then 한국어로 ".to_owned();
        assert_eq!(parted(&cx), (ended_word, "쓴 말도 more".into()));
        assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
        hears(&mut cx, ends());
        talk.rows.borrow_mut().push(MsgRow {
            message_id: ANSWER.into(),
            ..row(4, 8, words)
        });
        writer.ends(&mut cx, PostFate::Posted);
        moved(&mut cx);
        assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
    }
}

#[test]
fn an_answer_said_to_its_end_is_being_written_until_its_message_stands() {
    let writer = Writer::heard(None);
    let (mut cx, _view, talk) = opened_with(writer.answers());
    let mark = at_end(&writer.mark());
    hears(&mut cx, writer.begins("Two words"));
    assert_eq!(named(&cx, &mark), "ada · writing");
    hears(&mut cx, ends());
    assert_eq!(named(&cx, &mark), "ada · writing", "said to its end");
    writer.ends(&mut cx, PostFate::Posted);
    assert_eq!(
        named(&cx, &mark),
        "ada · writing",
        "its message not read yet"
    );
    talk.rows.borrow_mut().push(MsgRow {
        message_id: ANSWER.into(),
        ..row(4, 8, "Two words")
    });
    moved(&mut cx);
    assert_eq!(named(&cx, &mark), "ada · thinking", "its agent goes on");
}

#[test]
fn an_agent_told_nothing_while_its_computer_is_off_says_that_it_waits_for_it() {
    let writer = Writer::sealed();
    let mut desk = person(30, "mina-desk");
    desk.control = identity::Control::User {
        keys: vec![identity::Key {
            scheme: program::Scheme::Ed25519,
            key: vec![7; 32],
            label: None,
            added_at: 0,
        }],
    };
    let (mut cx, _view, _) = opened_with(|cx| {
        writer.answers()(cx);
        roster(cx, vec![person(7, "eddy"), person(8, "ada"), desk]);
    });
    Embedder::says(TO_ADA).answers(&cx);
    ada_answers_sealed(&cx, Writer::heard(None).feed());
    let framing = cx.host().stream::<FramingGiven>();
    framing.send(takes_posts(1, 0));
    cx.run_until_parked();
    let mark = at_end(&writer.mark());
    assert_eq!(named(&cx, &mark), "ada · thinking");
    let lane = cx.host().stream::<FollowLane>();
    lane.end_refused(abi::reason::WRONG_STATE, "no member halo can reach");
    let _ = cx.host().feeds::<FollowLane>();
    cx.run_until_parked();
    let waits = "ada · waiting for its computer, mina-desk";
    assert_eq!(named(&cx, &mark), waits);
    for height in [1, 2] {
        cx.host().stream::<ChainHeads>().send(Head {
            height,
            ..Head::default()
        });
        cx.run_until_parked();
    }
    cx.host().stream::<FollowLane>().send(LaneHeard::Opened);
    cx.run_until_parked();
    assert_eq!(named(&cx, &mark), "ada · thinking");
}

#[test]
fn the_words_that_stood_of_a_line_that_may_give_way_are_as_grey_as_its_newest() {
    let writer = on_its_way("I look ");
    let (mut cx, _view, _) = opened_with(writer.answers());
    writer.writes(&mut cx, "I look there");
    let (stood, newest, grey) = written(&cx, NOTE);
    assert_eq!((stood.as_str(), newest.as_str()), ("I look ", "there"));
    writer.may_give_way.set(false);
    block_of_the_agents(&mut cx);
    let (stood, newest, ink) = written(&cx, NOTE);
    assert_eq!((stood.as_str(), newest.as_str()), ("I look ", "there"));
    assert_ne!(grey, ink, "its turn ended on it");
}

fn is_grey(view: &Entity<Conversation>, pane: Pane, id: &str) -> bool {
    view.read(|chat| {
        let messages = chat.messages(pane);
        let message = messages.iter().find(|message| message.id == id);
        message.expect("it is listed").unconfirmed()
    })
}

const NOTE: &str = "harness-41-answer-5-9";
const NEXT: &str = "harness-41-answer-5-12";

/// One whose words so far are said on its way to an answer in the room.
fn on_its_way(text: &str) -> Writer {
    let writer = Writer::at(None, text);
    writer.message.replace(NOTE.into());
    writer.may_give_way.set(true);
    writer
}

#[test]
fn words_that_may_give_way_are_grey_and_stand_until_what_comes_next_takes_their_row() {
    for (root, touch) in [
        (None, false),
        (None, true),
        (Some(2), false),
        (Some(2), true),
    ] {
        let writer = Writer::at(root, "I look there");
        writer.message.replace(NOTE.into());
        writer.may_give_way.set(true);
        let (mut cx, view, _) = opened_with(writer.answers());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        if root.is_some() {
            reads_the_thread(&mut cx);
        }
        let pane = root.map_or(Pane::Timeline, Pane::Thread);
        assert!(is_grey(&view, pane, NOTE));
        writer.state.replace(ActivityState::Tools);
        block_of_the_agents(&mut cx);
        assert!(says(&cx, "I look there"), "{:?}", cx.texts());
        assert!(is_grey(&view, pane, NOTE), "a step is no message either");

        writer.message.replace(NEXT.into());
        (writer.fates.borrow_mut()).insert(NOTE.into(), PostFate::BrokeOff);
        writer.writes(&mut cx, "It is done");
        assert!(
            says(&cx, "It is done"),
            "told before its agent is said to write again: {:?}",
            cx.texts()
        );
        assert!(!says(&cx, "I look there"), "{:?}", cx.texts());
        assert_eq!(times_listed(&view, pane, NOTE), 0);
        assert!(is_grey(&view, pane, NEXT));
        let comes_in = view.read(|chat| chat.arrives(pane, NEXT));
        assert!(!comes_in, "it stands in a row that was there");

        writer.state.replace(ActivityState::Answering);
        writer.may_give_way.set(false);
        block_of_the_agents(&mut cx);
        assert!(!is_grey(&view, pane, NEXT), "its turn ended on it");
        assert_eq!(times_listed(&view, pane, NEXT), 1);
    }
}

#[test]
fn words_that_may_give_way_stand_until_what_comes_next_has_a_word_to_show() {
    for unsaid in ["", "**It is"] {
        for comes_to_words in [true, false] {
            let writer = on_its_way("I look there");
            let (mut cx, view, _) = opened_with(writer.answers());
            let listed = |id: &str| times_listed(&view, Pane::Timeline, id);
            writer.message.replace(NEXT.into());
            (writer.fates.borrow_mut()).insert(NOTE.into(), PostFate::BrokeOff);
            writer.writes(&mut cx, unsaid);
            assert!(says(&cx, "I look there"), "{unsaid:?}: {:?}", cx.texts());
            assert_eq!([listed(NOTE), listed(NEXT)], [1, 0]);
            if comes_to_words {
                writer.writes(&mut cx, "**It is** done");
                assert!(says(&cx, "done"), "{:?}", cx.texts());
                assert_eq!([listed(NOTE), listed(NEXT)], [0, 1]);
            } else {
                writer.text.replace(None);
                writer.becomes(&mut cx, NEXT, PostFate::Failed);
                assert_eq!([listed(NOTE), listed(NEXT)], [0, 0]);
            }
        }
    }
}

#[test]
fn words_that_gave_way_to_a_post_heard_stay_gone_though_the_chain_tells_them_still() {
    let writer = on_its_way("I look there");
    writer.reply.set(Some(REPLY));
    let (mut cx, view, _) = opened_with(writer.answers());
    let listed = |id: &str| times_listed(&view, Pane::Timeline, id);
    hears(&mut cx, writer.begins(""));
    assert_eq!([listed(NOTE), listed(ANSWER)], [1, 0]);
    hears(&mut cx, vec![grows("It is done")]);
    assert_eq!([listed(NOTE), listed(ANSWER)], [0, 1]);
    block_of_the_agents(&mut cx);
    assert_eq!([listed(NOTE), listed(ANSWER)], [0, 1]);
}

#[test]
fn the_posted_message_takes_the_answers_row_and_the_room_lists_it_once() {
    let writer = Writer::at(None, "Two words");
    let (mut cx, view, talk) = opened_with(writer.answers());
    talk.rows.borrow_mut().push(MsgRow {
        message_id: ANSWER.into(),
        ..row(4, 8, "Two words and the end")
    });
    writer.ends(&mut cx, PostFate::Posted);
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
fn an_agents_answer_stands_while_written_when_posted_and_when_the_reader_returns() {
    const REVIEWER: u64 = 56;
    const LEAD: u64 = 22;
    for touch in [false, true] {
        let writer = Writer::at(None, "Two words");
        let rows = vec![
            said_to(1, 8, REVIEWER, "read this"),
            row(2, REVIEWER, "approved"),
        ];
        let (mut cx, view, talk) = open_on(holding(rows), |cx| {
            let agents = [
                agent(8, "tech"),
                agent(REVIEWER, "reviewer"),
                agent(LEAD, "lead"),
            ];
            roster(cx, agents.into_iter().chain([person(7, "eddy")]).collect());
            writer.answers()(cx);
        });
        cx.simulate_touch(touch);
        work_of(&mut cx, LEAD);
        assert_eq!(stands(&view), [1, 2, 0]);
        assert!(says(&cx, "Two words"), "{:?}", cx.texts());
        let posted = MsgRow {
            message_id: ANSWER.into(),
            ..row(3, 8, "Two words")
        };
        talk.rows.borrow_mut().push(posted);
        writer.ends(&mut cx, PostFate::Posted);
        moved(&mut cx);
        assert_eq!(stands(&view), [1, 2, 3]);
        assert!(says(&cx, "Two words"), "{:?}", cx.texts());
        assert!(cx.has_text("approved"));
        talk.rows
            .borrow_mut()
            .push(row(4, REVIEWER, "posted unread"));
        moved(&mut cx);
        assert_eq!(stands(&view), [1, 2, 3, 4]);
        assert!(cx.has_text("posted unread"), "{:?}", cx.texts());
        let state = cx.snapshot().expect("the view hands its state over");
        let view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
        work_of(&mut cx, LEAD);
        assert_eq!(stands(&view), [1, 2, 3, 4], "as new code takes over");
        for to in [Address::of(a_page()), at()] {
            let route = conversations::link::path(&to, None).join("/");
            cx.host().stream::<HostRoute>().send(route);
            cx.run_until_parked();
        }
        assert_eq!(stands(&view), [1, 2, 3, 4]);
        assert!(says(&cx, "Two words"), "{:?}", cx.texts());
    }
}

#[test]
fn an_answer_that_posts_nothing_leaves() {
    for fate in NEVER_POSTED {
        let writer = Writer::at(None, "Two words");
        let (mut cx, _view, _) = opened_with(writer.answers());
        assert!(cx.find(&answer_row()).is_some());
        writer.ends(&mut cx, fate);
        assert!(cx.find(&answer_row()).is_none(), "{fate:?}");
    }
}

#[test]
fn the_room_and_the_thread_count_the_answer_once_it_has_a_message() {
    use super::frame::{framed, thread_opened_by, told};
    use super::older::routes;

    for touch in [false, true] {
        let room = Address::of(chat::room("founders"));
        let mut writer = Writer::at(Some(2), "The harbor opens");
        writer.at = room.clone();
        let talk = Talk::new();
        talk.rows.replace(vec![MsgRow {
            root_key: room.root_key(),
            ..row(2, 7, "When does the harbor open?")
        }]);
        let reply = |seq, author, text| MsgRow {
            root_key: room.root_key(),
            thread: Some(2),
            ..row(seq, author, text)
        };
        talk.replies.replace(vec![
            reply(3, 8, "At five"),
            reply(4, 7, "And on a Sunday?"),
        ]);
        let (mut cx, view, talk) = open_on(talk, writer.answers());
        let _ = told(&mut cx);
        let asked = thread_opened_by(&mut cx, ThreadOpened::Opened);
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        routes(&mut cx, &room, None);
        framed(&mut cx, None, true);
        let button = "chat-message-m2-replies";
        let root = if touch {
            "chat-message-m2-row"
        } else {
            "chat-message-m2"
        };
        let in_room = |cx: &TestAppContext, count: &str| {
            assert!(cx.has_text(count));
            assert!(named(cx, button).contains(count));
            assert!(named(cx, root).contains(count));
        };
        in_room(&cx, "2 replies");
        assert!(says(&cx, "writing"));
        cx.simulate_click(button);
        cx.run_until_parked();
        let open = &asked.borrow()[0];
        let thread = crate::place::in_thread(&open.at.place_key(), Some(open.root));
        routes(&mut cx, &thread, None);
        cx.run_until_parked();
        let in_thread = |cx: &TestAppContext, count: &str| {
            assert_eq!(
                super::linked::says(cx, "chat-message-m2-reply-separator"),
                [count]
            );
            assert_eq!(times_listed(&view, Pane::Thread(2), ANSWER), 1);
        };
        assert!(says(&cx, "The harbor opens"));
        in_thread(&cx, "2 replies");
        let words = "The harbor opens at six";
        writer.writes(&mut cx, words);
        assert!(says(&cx, words));
        in_thread(&cx, "2 replies");

        let posted = MsgRow {
            message_id: ANSWER.into(),
            ..reply(5, 8, words)
        };
        talk.held_unlisted.borrow_mut().push(posted.clone());
        writer.ends(&mut cx, PostFate::Posted);
        in_thread(&cx, "3 replies");
        talk.held_unlisted.borrow_mut().clear();
        talk.replies.borrow_mut().push(posted);
        moved(&mut cx);
        in_thread(&cx, "3 replies");
        routes(&mut cx, &room, None);
        cx.run_until_parked();
        in_room(&cx, "3 replies");
        routes(&mut cx, &thread, None);
        cx.run_until_parked();
        talk.replies.borrow_mut()[0].deleted = true;
        moved(&mut cx);
        in_thread(&cx, "2 replies");
    }
}

#[test]
fn neither_an_abandoned_answer_nor_a_post_still_on_the_way_is_a_first_reply() {
    for touch in [false, true] {
        let mut writer = Writer::at(Some(2), "An unfinished answer");
        writer.at = Address::of(a_page());
        let (mut cx, view, _) = opened_with(writer.answers());
        cx.simulate_touch(touch);
        super::frame::framed(&mut cx, None, false);
        cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
        cx.run_until_parked();
        let line = "chat-message-m2-reply-separator";
        assert!(says(&cx, "An unfinished answer"));
        assert_eq!(super::linked::says(&cx, line), ["Thread"]);
        writer.ends(&mut cx, PostFate::BrokeOff);
        assert!(!says(&cx, "An unfinished answer"));
        assert_eq!(super::linked::says(&cx, line), ["Thread"]);

        let draft = format!("draft-{}/2", writer.at.place_key());
        let send = match touch {
            true => "send".to_owned(),
            false => format!("{draft}/send"),
        };
        cx.host().never::<Submit<conversations::Conversations>>();
        cx.simulate_input(&format!("{draft}/editor"), "On Sunday?");
        cx.simulate_click(&send);
        cx.run_until_parked();
        let post = waiting_id(&view);
        assert!(cx.find(&format!("delivery-{post}-sending")).is_some());
        assert_eq!(super::linked::says(&cx, line), ["Thread"]);
        cx.host()
            .handle::<Submit<conversations::Conversations>>(|_| {
                Err(view::host::Error::new(
                    view::methods::refusal::SESSION_LOCKED,
                    "Unlock the key",
                ))
            });
        cx.host()
            .answer_held::<Submit<conversations::Conversations>>();
        cx.run_until_parked();
        assert!(cx.has_text("Not sent"));
        assert_eq!(super::linked::says(&cx, line), ["Thread"]);
    }
}

#[test]
fn an_answer_in_a_thread_stands_in_none_of_the_rooms_own_rows() {
    let writer = Writer::at(Some(2), "Two words");
    let (_cx, view, _) = opened_with(writer.answers());
    view.read(|chat| {
        let messages = chat.messages(Pane::Timeline);
        assert!(messages.iter().all(|message| message.id != ANSWER));
        let room = chat.room.as_ref().unwrap();
        assert_eq!(room.answers.writers.len(), 1);
    });
}

#[test]
fn an_answer_heard_grows_word_by_word_and_the_chain_is_asked_nothing_as_it_does() {
    let writer = Writer::heard(None);
    let (mut cx, _view, _) = opened_with(writer.answers());
    assert!(cx.find(&answer_row()).is_none());
    hears(&mut cx, writer.begins("Two words "));
    assert!(says(&cx, "Two words"), "{:?}", cx.texts());
    let before = questions(&cx);
    hears(&mut cx, vec![grows("then ")]);
    hears(&mut cx, vec![grows("more")]);
    assert!(says(&cx, "Two words then more"), "{:?}", cx.texts());
    assert_eq!(questions(&cx), before);
}

#[test]
fn an_answer_heard_to_its_end_stands_until_its_message_is_read_however_late_that_is() {
    for (root, touch) in [
        (None, false),
        (None, true),
        (Some(2), false),
        (Some(2), true),
    ] {
        let writer = Writer::heard(root);
        let (mut cx, view, talk) = opened_with(writer.answers());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        if root.is_some() {
            reads_the_thread(&mut cx);
        }
        let pane = root.map_or(Pane::Timeline, Pane::Thread);
        let stands = |cx: &TestAppContext, when: &str| {
            let listed = times_listed(&view, pane, ANSWER);
            assert_eq!(listed, 1, "{when}, under {root:?}, touch {touch}");
            assert!(says(cx, "Two words"), "{when}: {:?}", cx.texts());
        };
        hears(&mut cx, writer.begins("Two words"));
        hears(&mut cx, ends());
        stands(&cx, "said to its end");
        writer.ends(&mut cx, PostFate::Posted);
        stands(&cx, "posted, and its message not read yet");
        let count = || view.read(|chat| chat.messages(pane)[0].reply_count);
        if root.is_some() {
            assert_eq!(count(), 0);
        }
        block_of_the_agents(&mut cx);
        stands(&cx, "another block of the agents later");
        let posted = MsgRow {
            message_id: ANSWER.into(),
            thread: root,
            ..row(4, 8, "Two words")
        };
        match root {
            Some(_) => talk.replies.borrow_mut().push(posted),
            None => talk.rows.borrow_mut().push(posted),
        }
        moved(&mut cx);
        stands(&cx, "its message read");
        if root.is_some() {
            assert_eq!(count(), 1);
        }
    }
}

#[test]
fn an_answer_stands_until_the_encrypted_message_it_became_is_open_here() {
    for touch in [false, true] {
        let writer = Writer::heard(None);
        let prepare = |cx: &mut TestAppContext| {
            writer.answers()(cx);
            sealed::opens(cx);
        };
        let (mut cx, view, talk) = sealed::on_a(touch, sealed::sealed_talk(), prepare);
        let stands = |cx: &TestAppContext, when: &str| {
            let listed = times_listed(&view, Pane::Timeline, ANSWER);
            assert_eq!(listed, 1, "{when}, touch {touch}");
            assert!(says(cx, "Two words"), "{when}: {:?}", cx.texts());
            sealed::never_says_sealed(cx);
        };
        hears(&mut cx, writer.begins("Two words"));
        hears(&mut cx, ends());
        cx.host().never::<FrameAsk>();
        talk.rows.borrow_mut().push(MsgRow {
            message_id: ANSWER.into(),
            ..sealed::sealed(3, 8)
        });
        writer.ends(&mut cx, PostFate::Posted);
        stands(&cx, "posted, and its message not read yet");
        moved(&mut cx);
        stands(&cx, "its message read, and not open yet");
        block_of_the_agents(&mut cx);
        stands(&cx, "another block of the agents later");
        sealed::answers_held(&mut cx);
        assert_eq!(times_listed(&view, Pane::Timeline, ANSWER), 1);
        assert!(cx.has_text(&sealed::words_of(3)), "{:?}", cx.texts());
        assert!(!says(&cx, "Two words"), "{:?}", cx.texts());
    }
}

#[test]
fn each_of_two_answers_of_one_reply_stands_until_its_own_message_is_read() {
    let writer = Writer::heard(None);
    let (mut cx, view, talk) = opened_with(writer.answers());
    let second = "harness-41-toolu_q";
    hears(&mut cx, writer.begins("Two words"));
    hears(&mut cx, ends());
    writer.becomes(&mut cx, ANSWER, PostFate::Posted);
    hears(&mut cx, writer.begins_as(1, "toolu_q", "And more"));
    let listed = |id: &str| times_listed(&view, Pane::Timeline, id);
    assert_eq!([listed(ANSWER), listed(second)], [1, 1]);
    talk.rows.borrow_mut().push(MsgRow {
        message_id: ANSWER.into(),
        ..row(4, 8, "Two words")
    });
    moved(&mut cx);
    assert_eq!([listed(ANSWER), listed(second)], [1, 1]);
    writer
        .fates
        .borrow_mut()
        .insert(second.into(), PostFate::Posted);
    writer.ends(&mut cx, PostFate::Posted);
    assert_eq!([listed(ANSWER), listed(second)], [1, 1]);
    talk.rows.borrow_mut().push(MsgRow {
        message_id: second.into(),
        ..row(5, 8, "And more")
    });
    moved(&mut cx);
    assert_eq!([listed(ANSWER), listed(second)], [1, 1]);
}

#[test]
fn an_answer_whose_feed_is_lost_halfway_stands_until_it_is_said_what_became_of_it() {
    let writer = Writer::heard(None);
    let (mut cx, _view, _) = opened_with(writer.answers());
    hears(&mut cx, writer.begins("Two words"));
    cx.host().stream::<FollowLane>().send(LaneHeard::Finished);
    cx.run_until_parked();
    writer.reply.set(None);
    block_of_the_agents(&mut cx);
    assert!(says(&cx, "Two words"), "{:?}", cx.texts());
    let asked = writer.asked.borrow().last().cloned().unwrap_or_default();
    let [post] = &asked[..] else {
        panic!("one answer is asked of: {asked:?}");
    };
    assert_eq!(post.message, ANSWER);
    let heard = post.heard.as_ref().map(|feed| feed.reply);
    assert_eq!(heard, Some(REPLY), "it says where it was heard");
    writer.ends(&mut cx, PostFate::BrokeOff);
    assert!(cx.find(&answer_row()).is_none(), "{:?}", cx.texts());
}

#[test]
fn an_answer_that_became_no_message_stays_gone_whatever_is_still_heard_of_its_reply() {
    for fate in NEVER_POSTED {
        let writer = Writer::heard(None);
        let (mut cx, _view, _) = opened_with(writer.answers());
        hears(&mut cx, writer.begins("It broke"));
        block_of_the_agents(&mut cx);
        assert!(cx.find(&answer_row()).is_some(), "it may land still");
        let before = looked_up(&cx);
        hears(&mut cx, ends());
        writer.becomes(&mut cx, ANSWER, fate);
        assert!(cx.find(&answer_row()).is_none(), "{:?}", cx.texts());
        hears(&mut cx, writer.begins_as(1, "toolu_q", "Two "));
        hears(&mut cx, vec![grows_in(1, "words")]);
        block_of_the_agents(&mut cx);
        assert!(says(&cx, "Two words"), "{:?}", cx.texts());
        assert!(cx.find(&answer_row()).is_none(), "it stays gone");
        assert_eq!(looked_up(&cx), before, "nobody looks for its message");
    }
}

#[test]
fn an_answer_heard_waits_for_no_account_until_it_breaks_off() {
    let writer = Writer::heard(None);
    writer.state.replace(ActivityState::Retrying);
    let limited = Some(LimitReached { until: None });
    writer.still.replace(Some(still(limited, Vec::new())));
    let (mut cx, _view, _) = opened_with(writer.answers());
    let mark = at_end(&writer.mark());
    let stands = |cx: &TestAppContext| (named(cx, &mark), cx.find(LINE).is_some());
    let waits = || ("ada · waiting for an AI account".to_owned(), true);
    assert_eq!(stands(&cx), waits());
    hears(&mut cx, writer.begins("Two words"));
    assert!(says(&cx, "Two words"), "{:?}", cx.texts());
    assert_eq!(stands(&cx), ("ada · writing".to_owned(), false));
    writer.reply.set(None);
    writer.becomes(&mut cx, ANSWER, PostFate::BrokeOff);
    assert_eq!(stands(&cx), waits());
}

#[test]
fn an_answer_begun_again_elsewhere_takes_the_place_of_the_one_that_broke_off() {
    let writer = Writer::heard(None);
    let (mut cx, _view, _) = opened_with(writer.answers());
    hears(&mut cx, writer.begins("It broke"));
    assert!(says(&cx, "It broke"), "{:?}", cx.texts());
    writer.attempt.set(1);
    block_of_the_agents(&mut cx);
    assert!(cx.find(&answer_row()).is_none(), "{:?}", cx.texts());
    hears(&mut cx, writer.begins_as(0, "toolu_again", "Two words"));
    assert!(says(&cx, "Two words"), "{:?}", cx.texts());
}

#[test]
fn an_answer_its_node_says_nothing_of_grows_with_what_the_chain_holds() {
    let writer = Writer::at(None, "Two");
    writer.reply.set(Some(REPLY));
    let (mut cx, _view, _) = opened_with(writer.answers());
    let followed = cx.host().stream::<FollowLane>();
    followed.send(LaneHeard::Opened);
    followed.send(LaneHeard::Finished);
    cx.run_until_parked();
    assert!(says(&cx, "Two"), "{:?}", cx.texts());
    writer.writes(&mut cx, "Two words");
    assert!(says(&cx, "Two words"), "{:?}", cx.texts());
}

#[test]
fn a_host_that_follows_no_lane_draws_what_the_chain_holds() {
    let writer = Writer::at(None, "Two words");
    let answers = writer.answers();
    let (cx, _view, _) = opened_with(|cx| {
        answers(cx);
        cx.host().handle::<HostMethods>(|()| {
            Ok(Hosted {
                level: view::wire::FOLLOW_LANE_LEVEL - 1,
                kinds: Vec::new(),
            })
        });
    });
    assert!(says(&cx, "Two words"), "{:?}", cx.texts());
    assert!(cx.host().requests::<FollowLane>().is_empty());
}
