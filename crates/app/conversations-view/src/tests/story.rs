//! An agent's part told as a story against the fake host, on a wide window and on a phone: at work,
//! writing, answered, opened, waiting and stopped, read once however it goes on, and beside a
//! harness that does not tell it.
use super::*;
use crate::Pane;
use abi::open::{Later, Open};
use harness::{
    ActivityState, Asked, Draft, Gist, GistPart, GistTold, Place, PostDetails, PostFacts, PostFate,
    Principal as By, Query, Reply, Since, Stretch, ToolKind, TurnNow, WaitFor,
};
use std::collections::BTreeMap;
use view::methods::{Framing, FramingGiven, LinkPlace};

const ANSWER: &str = "harness-41-answer";
const EIGHT_IN_THE_MORNING: u64 = 1_800_000_000_000;

fn at_minute(minute: u64) -> u64 {
    EIGHT_IN_THE_MORNING + minute * 60_000
}

fn said(seq: u64, author: u64, minute: u64, text: &str) -> MsgRow {
    MsgRow {
        time: at_minute(minute),
        ..row(seq, author, text)
    }
}

fn answered(seq: u64, message: &str, minute: u64, text: &str) -> MsgRow {
    MsgRow {
        message_id: message.into(),
        ..said(seq, 8, minute, text)
    }
}

/// What the fake harness knows of the agent's conversations, and what it was asked of them.
#[derive(Default)]
struct Works {
    state: Option<ActivityState>,
    doing: Option<(&'static str, ToolKind)>,
    frames: BTreeMap<u64, Vec<Gist>>,
    draft: Option<&'static str>,
    may_give_way: bool,
    waits: Option<WaitFor>,
    tells_nothing: bool,
    stretches: Vec<Stretch>,
    read_on_from: Vec<u64>,
}

#[derive(Clone, Default)]
struct Agent(Rc<RefCell<Works>>);

fn asks() -> GistTold {
    GistTold::Asked(Asked {
        by: By::Account(7),
        name: Some("eddy".into()),
        at: None,
        text: "Relink it".into(),
        answered_at: Vec::new(),
    })
}

fn part(call: &str) -> GistPart {
    GistPart {
        call: call.into(),
        nth: 0,
    }
}

fn does(call: &str, doing: &str) -> GistTold {
    GistTold::Called {
        part: part(call),
        doing: doing.into(),
        kind: Some(ToolKind::Looks),
    }
}

fn back(call: &str, links: Vec<String>) -> GistTold {
    GistTold::CameBack {
        call: call.into(),
        links,
    }
}

fn refused(call: &str) -> GistTold {
    GistTold::Refused {
        call: call.into(),
        parts: Vec::new(),
    }
}

/// The call whose end this tells.
fn ended(told: &Open<GistTold>) -> Option<String> {
    match told.read()? {
        GistTold::CameBack { call, .. } | GistTold::Refused { call, .. } => Some(call),
        _ => None,
    }
}

fn makes(gist: &Gist, call: &str) -> bool {
    let mut told = gist.told.iter().filter_map(Open::read);
    told.any(|told| matches!(told, GistTold::Called { part, .. } if part.call == call))
}

fn posts(message: &str) -> Vec<GistTold> {
    vec![GistTold::Posted {
        part: part(message),
        message: message.into(),
        at: None,
        linked: Vec::new(),
        text: "Both are sent.".into(),
    }]
}

fn posting(gist: &Gist, message: &str) -> bool {
    let mut told = gist.told.iter().filter_map(Open::read);
    told.any(|told| matches!(told, GistTold::Posted { message: posted, .. } if posted == message))
}

impl Works {
    fn frame(&mut self, conversation: u64, minute: u64, told: Vec<GistTold>) {
        let frames = self.frames.entry(conversation).or_default();
        frames.push(Gist {
            seq: frames.len() as u64 + 1,
            time: at_minute(minute),
            told: told.iter().map(Open::of).collect(),
        });
    }

    fn author(&self, message: &str) -> Option<(u64, &Gist)> {
        self.frames.iter().find_map(|(conversation, frames)| {
            let made = frames.iter().find(|gist| posting(gist, message))?;
            Some((*conversation, made))
        })
    }

    fn between(&self, stretch: &Stretch) -> Vec<Gist> {
        let newest = match &stretch.to {
            Some(message) => self.author(message).map_or(0, |(_, made)| made.seq),
            None => u64::MAX,
        };
        let since = |gist: &&Gist| match &stretch.since {
            Since::Time(time) => gist.time >= *time,
            Since::Post(message) => match self.author(message) {
                Some((by, made)) if by == stretch.thread => gist.seq >= made.seq,
                Some((_, made)) => gist.time >= made.time,
                None => false,
            },
        };
        let frames = self.frames.get(&stretch.thread).into_iter().flatten();
        let later = frames.clone().filter(|gist| gist.seq > newest);
        let ends: Vec<_> = (later.flat_map(|gist| &gist.told))
            .filter_map(|told| Some((ended(told)?, told)))
            .collect();
        let within = frames.filter(|gist| gist.seq <= newest).filter(since);
        let to_date = |gist: &Gist| {
            let mut gist = gist.clone();
            let its = ends.iter().filter(|(call, _)| makes(&gist, call));
            let its: Vec<_> = its.map(|(_, told)| (*told).clone()).collect();
            gist.told.extend(its);
            gist
        };
        let mut within: Vec<Gist> = within.map(to_date).collect();
        within.reverse();
        within
    }

    fn details(&self, message: String) -> Option<PostDetails> {
        let (conversation, _) = self.author(&message)?;
        Some(PostDetails {
            facts: PostFacts {
                message,
                conversation,
                bound: Some(here()),
                current: true,
                topic: None,
                turn: None,
            },
            thinking: None,
        })
    }

    fn answer(&mut self, asked: Query) -> Result<Reply, view::host::Error> {
        let untold = || view::host::Error::new("unsupported", "this harness has no such query");
        Ok(match asked {
            Query::Marks { .. } => Reply::Marks(harness::PageResponse {
                items: self.state.clone().map(mark).into_iter().collect(),
                ..empty()
            }),
            Query::WaitsOnProvider { .. } => Reply::WaitsOnProvider(Vec::new()),
            Query::TurnsNow { .. } => Reply::TurnsNow(
                (self.doing.iter())
                    .map(|(doing, kind)| {
                        Open::of(&TurnNow {
                            conversation: 41,
                            tools: 1,
                            latest: (*doing).into(),
                            kind: Some(*kind),
                            icon: Default::default(),
                            is_on_its_way: Default::default(),
                        })
                    })
                    .collect(),
            ),
            Query::Drafts { held } => {
                let held = held.iter().find(|held| held.message.is_some());
                let from = held.map_or(0, |held| held.bytes as usize);
                let draft = self.draft.map(|text| {
                    Open::of(&Draft {
                        conversation: 41,
                        place: here(),
                        message: ANSWER.into(),
                        from: from as u64,
                        text: text[from..].to_owned(),
                        may_give_way: Later(self.may_give_way),
                    })
                });
                Reply::Drafts(draft.into_iter().collect())
            }
            Query::PostFates { posts } => {
                let fates = posts.iter().map(|post| match self.author(&post.message) {
                    Some(_) => PostFate::Posted,
                    None => PostFate::Forms,
                });
                Reply::PostFates(fates.map(|fate| Open::of(&fate)).collect())
            }
            Query::PostDetails { messages, .. } => {
                let details = messages.into_iter().filter_map(|id| self.details(id));
                Reply::PostDetails(page(details.collect()))
            }
            Query::LiveFeeds { .. } => Reply::LiveFeeds(Vec::new()),
            Query::StandingAt { .. } => Reply::StandingAt(empty()),
            Query::StandingOf { .. } => Reply::BoundHere(page(vec![harness::BoundConversation {
                conversation: 41,
                agent: 8,
                asking: harness::Asking::Idle,
                opened: 0,
                last_time: at_minute(3),
                kept: None,
                waiting: self.waits.clone(),
            }])),
            Query::GistsBetween { .. } | Query::Gists { .. } if self.tells_nothing => {
                return Err(untold());
            }
            Query::GistsBetween { stretches, .. } => {
                let told = (0u32..).zip(&stretches).flat_map(|(nth, stretch)| {
                    let gists = self.between(stretch).into_iter();
                    gists.map(move |gist| (nth, Open::of(&gist)))
                });
                let items = told.collect();
                self.stretches.extend(stretches);
                Reply::GistsBetween(harness::PageRows { items, next: None })
            }
            Query::Gists { thread, from, .. } => {
                self.read_on_from.push(from);
                let frames = self.frames.get(&thread).into_iter().flatten();
                let on = frames.filter(|gist| gist.seq >= from);
                Reply::Gists(page(on.map(Open::of).collect()))
            }
            query => panic!("unexpected harness question: {query:?}"),
        })
    }
}

fn here() -> Place {
    Place::Part {
        at: at(),
        root: None,
    }
}

fn mark(state: ActivityState) -> harness::Mark {
    harness::Mark {
        conversation: 41,
        agent: 8,
        place: here(),
        state,
    }
}

fn row_at_work(state: ActivityState) -> String {
    format!("chat-work-{}", working_view::mark_key(&mark(state)))
}

fn chip(state: ActivityState) -> String {
    format!("chat-working-{}", working_view::mark_key(&mark(state)))
}

fn says(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().concat().contains(text)
}

fn of_answer(message: &str, part: &str) -> String {
    format!("chat-message-{message}-{part}")
}

fn made_card(message: &str, at: usize) -> String {
    of_answer(message, &format!("made-{at}-card"))
}

struct Seen {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
    agent: Agent,
}

impl Agent {
    fn at_work(state: ActivityState, frames: Vec<(u64, Vec<GistTold>)>) -> Agent {
        let agent = Agent::default();
        {
            let mut works = agent.0.borrow_mut();
            works.state = Some(state);
            for (minute, told) in frames {
                works.frame(41, minute, told);
            }
        }
        agent
    }

    fn seen(&self, rows: Vec<MsgRow>, phone: bool) -> Seen {
        self.seen_in(rows, phone, true)
    }

    fn seen_in(&self, rows: Vec<MsgRow>, phone: bool, story: bool) -> Seen {
        let talk = Talk::new();
        talk.rows.replace(rows);
        let works = self.0.clone();
        let (mut cx, view, talk) = open_on(talk, move |cx| {
            linked::Works::default().serve(cx);
            debug::with_agent(cx);
            cx.host()
                .handle::<Ask<harness::Harness>>(move |asked| works.borrow_mut().answer(asked));
        });
        cx.update(&view, |chat, _, _| chat.host_draws_embeds = true);
        cx.simulate_touch(phone);
        if phone {
            cx.simulate_resize(390., 640.);
        }
        let given = conversations::frame::Given {
            story,
            ..Default::default()
        };
        cx.host().stream::<FramingGiven>().send(Framing {
            given: conversations::frame::encode(&given),
            ..Framing::default()
        });
        cx.run_until_parked();
        Seen {
            cx,
            view,
            talk,
            agent: self.clone(),
        }
    }
}

impl Seen {
    fn goes_on(&mut self, then: impl FnOnce(&mut Works)) {
        then(&mut self.agent.0.borrow_mut());
        self.cx.host().stand::<harness::Harness>().moved();
        self.cx.run_until_parked();
    }

    fn lists(&mut self, row: MsgRow) {
        self.talk.rows.borrow_mut().push(row);
        moved(&mut self.cx);
    }

    fn presses(&mut self, id: &str) {
        self.cx.simulate_click(id);
        self.cx.run_until_parked();
    }

    fn says(&self, text: &str) {
        assert!(says(&self.cx, text), "{text}: {:?}", self.cx.texts());
    }

    fn never_says(&self, text: &str) {
        assert!(!says(&self.cx, text), "{text}: {:?}", self.cx.texts());
    }

    fn shows(&self, id: &str) -> bool {
        self.cx.find(id).is_some()
    }
}

fn asked() -> Vec<MsgRow> {
    vec![said(1, 7, 0, "Relink it")]
}

fn its_steps() -> Vec<(u64, Vec<GistTold>)> {
    vec![
        (0, vec![asks()]),
        (1, vec![does("a", "reading code")]),
        (1, vec![back("a", Vec::new())]),
        (2, vec![does("b", "searching code")]),
        (2, vec![back("b", Vec::new())]),
    ]
}

#[test]
fn an_agent_at_work_says_since_when_and_its_steps_with_the_one_under_way_last() {
    for phone in [false, true] {
        let agent = Agent::at_work(ActivityState::Tools, its_steps());
        agent.0.borrow_mut().doing = Some(("running a build", ToolKind::Runs));
        let mut seen = agent.seen(asked(), phone);
        let row = row_at_work(ActivityState::Tools);
        assert!(seen.shows(&row) && !seen.shows(&chip(ActivityState::Tools)));
        for text in [
            "ada",
            "Working since 8:00 AM",
            "Reading code",
            "Searching code",
            "Running a build",
        ] {
            seen.says(text);
        }
        seen.goes_on(|works| {
            works.frame(41, 3, vec![does("c", "searching code")]);
            works.frame(41, 3, vec![back("c", Vec::new())]);
            works.state = Some(ActivityState::Preparing);
        });
        seen.says("Searching code, 2 times");
        seen.says("Thinking");
        let read = agent.0.borrow().stretches.len();
        seen.goes_on(|works| {
            works.frame(41, 4, vec![does("d", "reading pages")]);
            works.frame(41, 4, vec![back("d", Vec::new())]);
        });
        seen.says("Reading pages");
        seen.presses(&format!("{row}-steps"));
        let opened = seen.cx.host().visited(LinkPlace::Beside);
        assert!(opened[0].ends_with("41"), "{opened:?}");
        let works = agent.0.borrow();
        let whole = works.stretches.len();
        assert_eq!(whole, read, "it is followed on from what was read");
        assert!(works.read_on_from.iter().all(|from| *from >= 6));
        assert_eq!(works.read_on_from.last(), Some(&8));
    }
}

#[test]
fn just_asked_it_says_it_is_at_work_before_it_took_a_step() {
    let frames = vec![(0, vec![asks()])];
    let agent = Agent::at_work(ActivityState::Preparing, frames);
    let seen = agent.seen(asked(), false);
    seen.says("Working since 8:00 AM");
    seen.says("Thinking");
}

#[test]
fn the_steps_fold_over_the_answer_as_it_is_written_and_stay_once_it_is_posted() {
    for phone in [false, true] {
        let agent = Agent::at_work(ActivityState::Tools, its_steps());
        let mut seen = agent.seen(asked(), phone);
        seen.goes_on(|works| {
            works.state = Some(ActivityState::Answering);
            works.draft = Some("Both are");
        });
        assert!(seen.shows(&of_answer(ANSWER, "row")));
        for text in ["Writing", "2 steps in 2 minutes", "Both are"] {
            seen.says(text);
        }
        assert!(!seen.shows(&row_at_work(ActivityState::Answering)));
        seen.never_says("Working since");

        seen.talk
            .rows
            .borrow_mut()
            .push(answered(2, ANSWER, 4, "Both are sent."));
        seen.goes_on(|works| {
            works.frame(41, 4, posts(ANSWER));
            (works.state, works.draft) = (None, None);
        });
        moved(&mut seen.cx);
        seen.says("2 steps in 4 minutes");
        seen.says("Both are sent.");
        seen.never_says("Writing");
        seen.never_says("Reading code");
        seen.presses(&of_answer(ANSWER, "steps"));
        seen.says("Reading code");
        seen.says("Searching code");
        seen.presses(&of_answer(ANSWER, "log"));
        let opened = seen.cx.host().visited(LinkPlace::Beside);
        assert!(opened[0].ends_with("41"), "{opened:?}");
        seen.presses(&of_answer(ANSWER, "steps"));
        seen.never_says("Reading code");
    }
}

#[test]
fn words_that_may_give_way_stay_through_a_step_under_what_the_step_does() {
    for phone in [false, true] {
        let agent = Agent::at_work(ActivityState::Answering, its_steps());
        {
            let mut works = agent.0.borrow_mut();
            works.draft = Some("I look there");
            works.may_give_way = true;
            works.doing = Some(("running a build", ToolKind::Runs));
        }
        let mut seen = agent.seen(asked(), phone);
        for text in ["Writing", "2 steps in 2 minutes", "I look there"] {
            seen.says(text);
        }
        seen.goes_on(|works| works.state = Some(ActivityState::Tools));
        for text in ["Running a build", "2 steps in 2 minutes", "I look there"] {
            seen.says(text);
        }
        seen.never_says("Writing");
        assert!(!seen.shows(&row_at_work(ActivityState::Tools)));
    }
}

#[test]
fn what_it_made_on_the_way_stands_as_cards_and_the_ones_past_three_fold() {
    for phone in [false, true] {
        let made: Vec<String> = (1..=5).map(linked::task).collect();
        let agent = Agent::default();
        {
            let mut works = agent.0.borrow_mut();
            works.frame(41, 0, vec![asks()]);
            works.frame(41, 1, vec![does("a", "opening tasks")]);
            works.frame(41, 1, vec![back("a", made)]);
            works.frame(41, 2, posts(ANSWER));
        }
        let rows = vec![
            said(1, 7, 0, "Open them"),
            linked::linking(answered(2, ANSWER, 2, ""), &linked::task(1)),
        ];
        let mut seen = agent.seen(rows, phone);
        let card = |at: usize| made_card(ANSWER, at);
        assert!(seen.shows(&card(2)) && !seen.shows(&card(3)));
        for at in 0..3 {
            let link = of_answer(ANSWER, &format!("made-{at}-link"));
            let link = seen.cx.style(&link);
            assert_eq!(link.size.width, Some(design::widths::DETAIL.into()));
        }
        seen.says("Task 2");
        seen.says("Show 1 more");
        seen.presses(&of_answer(ANSWER, "made"));
        assert!(seen.shows(&card(3)));
        assert!(!seen.shows(&card(4)), "the one its words link is there");
        seen.never_says("Show 1 more");
    }
}

#[test]
fn a_task_that_links_the_ask_stands_there_until_the_answer_shows_it_among_what_it_made() {
    for phone in [false, true] {
        let frames = vec![
            (0, vec![asks()]),
            (1, vec![does("a", "opening a task")]),
            (1, vec![back("a", vec![linked::task(1)])]),
        ];
        let agent = Agent::at_work(ActivityState::Preparing, frames);
        let mut seen = agent.seen(asked(), phone);
        seen.talk.linking.replace(vec![conversations::Linking {
            root: 1,
            seq: 1,
            link: linked::task(1),
        }]);
        moved(&mut seen.cx);
        let under_the_ask = format!("chat-message-m1-linking-{}-unfold", linked::task(1));
        assert!(seen.shows(&under_the_ask));
        seen.lists(answered(2, ANSWER, 2, "It is open."));
        seen.goes_on(|works| {
            works.frame(41, 2, posts(ANSWER));
            works.state = None;
        });
        assert!(seen.shows(&made_card(ANSWER, 0)));
        assert!(!seen.shows(&under_the_ask), "it is carded once");
    }
}

#[test]
fn each_post_keeps_the_steps_taken_since_what_came_before_it() {
    let agent = Agent::default();
    {
        let mut works = agent.0.borrow_mut();
        works.frame(40, 0, vec![asks()]);
        works.frame(40, 1, vec![does("a", "reading code")]);
        works.frame(40, 2, posts("first"));
        works.frame(41, 3, vec![does("b", "searching code")]);
        works.frame(41, 4, vec![does("c", "running a build")]);
        works.frame(41, 5, posts("second"));
    }
    let mut seen = agent.seen(
        vec![
            said(1, 7, 0, "Relink it"),
            answered(2, "first", 2, "On it."),
            answered(3, "second", 5, "Both are sent."),
        ],
        false,
    );
    seen.says("1 step in 2 minutes");
    seen.says("2 steps in 3 minutes");
    let asked = [
        Stretch {
            thread: 41,
            since: Since::Post("first".into()),
            to: Some("second".into()),
        },
        Stretch {
            thread: 40,
            since: Since::Time(at_minute(0)),
            to: Some("first".into()),
        },
    ];
    assert_eq!(agent.0.borrow().stretches, asked);
    seen.lists(said(4, 7, 6, "Thanks"));
    seen.goes_on(|_| {});
    assert_eq!(
        agent.0.borrow().stretches,
        asked,
        "what led to a post never changes, so it is read once"
    );
    seen.view
        .read(|chat| assert_eq!(chat.messages(Pane::Timeline).len(), 4));
}

#[test]
fn a_post_or_an_ask_elsewhere_cuts_no_step_from_the_work_nor_from_its_answer() {
    for phone in [false, true] {
        let frames = vec![
            (0, vec![asks()]),
            (1, vec![does("a", "reading code")]),
            (1, vec![back("a", Vec::new())]),
            (2, posts("a question in another room")),
            (3, vec![asks()]),
            (3, vec![does("b", "searching code")]),
            (3, vec![back("b", Vec::new())]),
        ];
        let agent = Agent::at_work(ActivityState::Preparing, frames);
        let mut seen = agent.seen(asked(), phone);
        for text in ["Working since 8:00 AM", "Reading code", "Searching code"] {
            seen.says(text);
        }
        seen.lists(answered(2, ANSWER, 5, "Both are sent."));
        seen.goes_on(|works| {
            works.frame(41, 5, posts(ANSWER));
            works.state = None;
        });
        seen.says("2 steps in 5 minutes");
        let reopened = agent.seen(seen.talk.rows.borrow().clone(), phone);
        reopened.says("2 steps in 5 minutes");
    }
}

#[test]
fn opened_at_work_after_it_posted_that_post_keeps_the_steps_before_it() {
    for phone in [false, true] {
        let mut frames = its_steps();
        frames.insert(3, (2, posts("first")));
        let agent = Agent::at_work(ActivityState::Preparing, frames);
        let rows = vec![
            said(1, 7, 0, "Relink it"),
            answered(2, "first", 2, "On it."),
        ];
        let mut seen = agent.seen(rows, phone);
        for text in [
            "1 step in 2 minutes",
            "Working since 8:02 AM",
            "Searching code",
        ] {
            seen.says(text);
        }
        seen.never_says("Reading code");
        seen.goes_on(|works| works.state = None);
        seen.says("1 step in 2 minutes");
    }
}

/// An answer posted in the turn that also opens a task and makes a call that will be refused, both
/// still running.
fn answered_beside_two_calls() -> (Agent, Vec<MsgRow>) {
    let mut turn = vec![does("t", "opening a task"), does("w", "writing a file")];
    turn.extend(posts(ANSWER));
    let frames = vec![(0, vec![asks()]), (1, turn)];
    let agent = Agent::at_work(ActivityState::Tools, frames);
    let rows = vec![
        said(1, 7, 0, "Open it"),
        answered(2, ANSWER, 1, "It is open."),
    ];
    (agent, rows)
}

#[test]
fn a_call_that_ends_after_the_answer_it_was_made_beside_counts_as_it_ended() {
    for phone in [false, true] {
        let (agent, rows) = answered_beside_two_calls();
        let card = made_card(ANSWER, 0);
        let mut seen = agent.seen(rows.clone(), phone);
        seen.says("2 steps in 1 minute");
        assert!(!seen.shows(&card));
        seen.goes_on(|works| {
            works.frame(41, 2, vec![back("t", vec![linked::task(1)])]);
            works.frame(41, 2, vec![refused("w")]);
        });
        assert!(seen.shows(&card));
        seen.says("1 step in 1 minute");
        let read = agent.0.borrow().stretches.len();
        seen.goes_on(|works| works.state = None);
        assert!(seen.shows(&card));
        assert_eq!(agent.0.borrow().stretches.len(), read, "each has ended");
        let reopened = agent.seen(rows, phone);
        assert!(reopened.shows(&card));
        reopened.says("1 step in 1 minute");
    }
}

#[test]
fn an_answer_whose_calls_had_not_ended_is_read_again_once_its_agent_rests() {
    let (agent, rows) = answered_beside_two_calls();
    let mut seen = agent.seen(rows, false);
    seen.goes_on(|works| {
        works.frame(41, 2, vec![back("t", vec![linked::task(1)])]);
        works.frame(41, 2, vec![refused("w")]);
        works.state = None;
    });
    assert!(seen.shows(&made_card(ANSWER, 0)));
    seen.says("1 step in 1 minute");
}

#[test]
fn an_answer_that_took_no_step_stands_as_any_message_does() {
    let agent = Agent::default();
    {
        let mut works = agent.0.borrow_mut();
        works.frame(41, 0, vec![asks()]);
        works.frame(41, 0, posts(ANSWER));
    }
    let rows = vec![said(1, 7, 0, "Hi"), answered(2, ANSWER, 0, "Hello.")];
    let seen = agent.seen(rows, false);
    seen.says("Hello.");
    assert!(!seen.shows(&of_answer(ANSWER, "steps")));
}

#[test]
fn waiting_it_says_on_what_and_folds_what_it_did() {
    let agent = Agent::at_work(ActivityState::Waiting, its_steps());
    agent.0.borrow_mut().waits = Some(WaitFor::File {
        path: "/shared/runs/report.txt".into(),
    });
    let mut seen = agent.seen(asked(), false);
    seen.says("Waiting on ");
    seen.says("report.txt");
    seen.says("2 steps in 2 minutes");
    seen.never_says("Working since");
    seen.never_says("Reading code");
    let row = row_at_work(ActivityState::Waiting);
    seen.presses(&format!("{row}-steps"));
    seen.says("Reading code");
}

#[test]
fn stopped_it_says_why_and_a_press_asks_its_model_again() {
    for phone in [false, true] {
        let agent = Agent::at_work(ActivityState::Stopped, its_steps());
        let mut seen = agent.seen(asked(), phone);
        for text in [
            "Stopped",
            "2 steps in 2 minutes",
            "The model did not answer.",
        ] {
            seen.says(text);
        }
        seen.cx
            .host()
            .refuse::<Submit<harness::Harness>>("wrong_state", "it is not stopped");
        let again = format!("{}-again", row_at_work(ActivityState::Stopped));
        seen.presses(&again);
        seen.presses(&again);
        let sent = seen.cx.host().requests::<Submit<harness::Harness>>();
        let retry = harness::Op::Retry { thread: 41 };
        assert_eq!(sent, [retry.clone(), retry], "a refused one asks again");
        seen.cx
            .host()
            .handle::<Submit<harness::Harness>>(|_| Ok(view::testing::applied(Vec::new())));
        seen.presses(&again);
        seen.goes_on(|works| works.state = Some(ActivityState::Preparing));
        seen.never_says("Stopped");
        seen.says("Working since 8:00 AM");
    }
}

#[test]
fn beside_a_harness_that_does_not_tell_it_the_marks_stand_as_before() {
    let agent = Agent::at_work(ActivityState::Tools, its_steps());
    {
        let mut works = agent.0.borrow_mut();
        works.tells_nothing = true;
        works.frame(41, 3, posts("first"));
    }
    let rows = vec![
        said(1, 7, 0, "Relink it"),
        answered(2, "first", 3, "On it."),
    ];
    let seen = agent.seen(rows, false);
    assert!(seen.shows(&chip(ActivityState::Tools)));
    assert!(!seen.shows(&row_at_work(ActivityState::Tools)));
    assert!(!seen.shows(&of_answer("first", "steps")));
    seen.says("On it.");
}

#[test]
fn a_frame_that_does_not_ask_for_the_story_draws_the_marks_and_reads_no_frame() {
    let agent = Agent::at_work(ActivityState::Tools, its_steps());
    let seen = agent.seen_in(asked(), false, false);
    assert!(seen.shows(&chip(ActivityState::Tools)));
    assert!(!seen.shows(&row_at_work(ActivityState::Tools)));
    let works = agent.0.borrow();
    assert!(works.stretches.is_empty() && works.read_on_from.is_empty());
}
