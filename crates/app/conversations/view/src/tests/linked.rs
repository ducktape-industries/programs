//! How linked work stands against the fake host: on a link's card, and at a thread's foot over its
//! reply field, read from the programs' own answers and whoever runs the agents, on a wide pane and a phone.
use std::collections::BTreeSet;

use super::*;
use ::store::standings::{LinkStandings, On, Stage, Standing, Standings, Tone};
use agents_trait::mock::{Mark as Working, turned};
use agents_trait::{ActivityState, Now, Which, Work};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations::{Block, Mark, Span};
use program::preview::LinkAction;
use view::methods::{
    BlobGet, BlobSection, Call, Change, Changes, NamedQuery, SectionAsk, Sectioned,
};
use view::pictures::blob_get_id;

pub(super) const TASK: &str = "ducktape-industries/task";
const TASK_CODE: abi::BlobId = abi::BlobId::Sha256([1; 32]);
const CONVERSATIONS_CODE: abi::BlobId = abi::BlobId::Sha256([2; 32]);
pub(super) const NOW: u64 = 1_800_000_000_000;
const MINUTE: u64 = 60_000;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Nothing {
    Nothing,
}

#[allow(clippy::enum_variant_names)]
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asked {
    LinkPreviews(::store::labels::LinkPreviews),
    LinkStandings(LinkStandings),
    LinkActions { path: Vec<String>, reader: u64 },
}

#[allow(clippy::enum_variant_names)]
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answered {
    LinkPreviews(::store::labels::Labels),
    LinkStandings(Standings),
    LinkActions(Vec<LinkAction>),
}

struct Tasks;

impl program::Program for Tasks {
    const NAME: &'static str = TASK;
    type Op = Nothing;
    type Query = Asked;
    type Reply = Answered;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, asked: Asked) -> Result<Answered, program::Error> {
        Ok(Works::default().answer(asked))
    }
}

/// The tasks the fake network holds and who works at each.
#[derive(Clone, Default)]
pub(super) struct Works {
    pub(super) standings: Rc<RefCell<Vec<(u64, Standing)>>>,
    pub(super) offers: Rc<RefCell<Vec<u64>>>,
    offers_refused: Rc<std::cell::Cell<bool>>,
    pub(super) there: Rc<RefCell<Vec<(u64, Work)>>>,
    /// What each does now. One not named here last moved a minute ago.
    pub(super) now: Rc<RefCell<Vec<Now>>>,
    pub(super) marks: Rc<RefCell<Vec<Working>>>,
    /// What each conversation at work is on.
    pub(super) works: Rc<RefCell<Vec<Work>>>,
    /// What is said here, where the network runs what says the words of a linked message.
    pub(super) talk: Rc<RefCell<Option<Talk>>>,
    agents_refuse: Rc<RefCell<Option<String>>>,
    agents_hold: Rc<RefCell<Option<String>>>,
    /// Why no AI account answers what is asked, while none does.
    pub(super) still: Rc<RefCell<Option<harness_provider_trait::Standstill>>>,
}

pub(super) fn task(n: u64) -> String {
    ducklink::mint(&session().chain_id, TASK, &[&n.to_string()]).expect("a task's link")
}

pub(super) fn standing(stage: Stage, minutes_ago: u64) -> Standing {
    Standing {
        stage,
        since: NOW - minutes_ago * MINUTE,
    }
}

pub(super) fn done() -> Stage {
    Stage::Over {
        word: "Done".into(),
        tone: Tone::Good,
    }
}

pub(super) fn bound(is_at_work: bool, waits_on: Option<On>) -> Work {
    Work {
        is_at_work,
        rests_since: (!is_at_work).then_some(NOW - MINUTE),
        waits_on,
        ..Work::of(8, 41)
    }
}

pub(super) fn linking(row: MsgRow, link: &str) -> MsgRow {
    MsgRow {
        blocks: vec![Block::Paragraph(vec![Span {
            text: link.into(),
            marks: vec![Mark::Link(link.into())],
        }])],
        text: link.into(),
        ..row
    }
}

impl Works {
    fn agents(&self) -> Agents {
        let there = self.there.borrow();
        let marks = self.marks.borrow().clone();
        let mut now = self.now.borrow().clone();
        let at_work = there.iter().filter(|(_, work)| work.is_at_work);
        let at_work = at_work.map(|(_, work)| work.conversation);
        for conversation in at_work.chain(marks.iter().map(|mark| mark.conversation)) {
            if now.iter().all(|now| now.conversation != conversation) {
                now.push(Now::of(conversation, ActivityState::Preparing));
            }
        }
        let is_answered = self.still.borrow().is_none();
        for one in &mut now {
            one.moved.get_or_insert(NOW - MINUTE);
            one.unanswered = (!is_answered).then(|| PROVIDER.into());
        }
        let mut works = self.works.borrow().clone();
        for (_, held) in there.iter() {
            let is_told = |work: &&mut Work| work.conversation == held.conversation;
            match works.iter_mut().find(is_told) {
                Some(work) => {
                    let on = work.clone();
                    *work = Work {
                        held_for: on.held_for,
                        topic: on.topic,
                        asked: on.asked,
                        ..held.clone()
                    };
                }
                None => works.push(held.clone()),
            }
        }
        Agents {
            marks,
            works,
            linked: (there.iter())
                .map(|(n, work)| (task(*n), work.conversation))
                .collect(),
            now,
        }
    }

    fn answer(&self, asked: Asked) -> Answered {
        match asked {
            Asked::LinkPreviews(ask) => Answered::LinkPreviews(::store::labels::Labels {
                height: 1,
                items: (ask.paths.into_iter())
                    .map(|path| {
                        let title = format!("Task {}", path.join("/"));
                        (path, Some(title))
                    })
                    .collect(),
                next: None,
            }),
            Asked::LinkActions { path, reader } => {
                assert_eq!(reader, 7, "asked for the reader");
                let offers = self.offers.borrow();
                let offered = offers.iter().filter(|n| path == [n.to_string()]);
                let offered = offered.map(|_| LinkAction {
                    label: "Approve".into(),
                    sends: Vec::new(),
                });
                Answered::LinkActions(offered.collect())
            }
            Asked::LinkStandings(ask) => Answered::LinkStandings(Standings {
                height: 1,
                items: (ask.paths.into_iter())
                    .map(|path| {
                        let standings = self.standings.borrow();
                        let named = standings.iter().find(|(n, _)| path == [n.to_string()]);
                        let standing = named.map(|(_, standing)| standing.clone());
                        (path, standing)
                    })
                    .collect(),
                next: None,
            }),
        }
    }

    pub(super) fn serve(&self, cx: &mut TestAppContext) {
        let talk = self.talk.borrow().clone();
        let previews = talk.is_some();
        if let Some(talk) = talk {
            tells_what_is_said(cx, talk);
        }
        cx.host().handle::<Ask<resource_trait::Asked>>(is_called);
        cx.host()
            .handle::<Ask<programs_role::Contract>>(move |query| match query {
                programs_role::Query::Program(name) => {
                    let code = match name.as_str() {
                        TASK => Some(TASK_CODE),
                        conversations::PROGRAM if previews => Some(CONVERSATIONS_CODE),
                        _ => None,
                    };
                    let entry = code.map(|code| programs_role::Entry {
                        code,
                        program: name,
                        params: Vec::new(),
                    });
                    Ok(programs_role::Reply::Program { height: 1, entry })
                }
                programs_role::Query::Names { names, .. } => {
                    Ok(programs_role::mock::held(names, None))
                }
                query => panic!("unexpected programs query: {query:?}"),
            });
        cx.host().handle::<BlobSection>(|asked: SectionAsk| {
            let interface = match asked.id == blob_get_id(&CONVERSATIONS_CODE) {
                true => program::schema::interface::<::conversations::Conversations>(),
                false => program::schema::interface::<Tasks>(),
            };
            Ok(Some(Sectioned {
                section: Some(borsh::to_vec(&interface).expect("a schema's bytes")),
            }))
        });
        let works = self.clone();
        cx.host().handle::<NamedQuery>(move |call: Call| {
            let asked = abi::decode(&call.body).expect("a question of links");
            match asked {
                Asked::LinkActions { .. } if works.offers_refused.get() => {
                    Err(view::host::Error::new("unavailable", "the node is away"))
                }
                asked => Ok(abi::encode(&works.answer(asked))),
            }
        });
        cx.host().handle::<Ask<files::Files>>(|asked| match asked {
            files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
            query => panic!("unexpected files question: {query:?}"),
        });
        let still = self.still.clone();
        cx.host()
            .handle::<Ask<harness_provider_trait::Asked>>(move |asked| {
                Ok(provider_said(asked, still.borrow().clone()))
            });
        let works = self.clone();
        cx.host()
            .handle_or_hold::<Ask<agents_trait::Asked>>(move |asked| {
                if let agents_trait::Query::At {
                    which: Which::Link(link),
                    ..
                } = &asked
                {
                    if works.agents_hold.borrow().as_ref() == Some(link) {
                        return None;
                    }
                    if works.agents_refuse.borrow().as_ref() == Some(link) {
                        return Some(Err(view::host::Error::new(
                            "unsupported",
                            "no such query here",
                        )));
                    }
                }
                let answer = works.agents().answer(&asked);
                Some(Ok(answer.unwrap_or_else(|| {
                    panic!("unexpected question of agents: {asked:?}")
                })))
            });
    }
}

/// The conversations' program tells any other what is said here, by the trait.
fn tells_what_is_said(cx: &TestAppContext, talk: Talk) {
    use messaging_trait::{Message, PageResponse, Query, Reply};
    cx.host()
        .fills(messaging_trait::NAME, Some(conversations::PROGRAM));
    cx.host()
        .handle::<Ask<messaging_trait::Asked>>(move |asked| {
            let Query::Messages {
                at,
                around: Some(seq),
                ..
            } = asked
            else {
                panic!("unexpected question of what is said: {asked:?}");
            };
            let stands_at = talk.stands_at.borrow();
            let is_there = stands_at.as_ref().is_none_or(|stands_at| *stands_at == at);
            let row = talk.message(seq).filter(|_| is_there);
            let said = row.map(|row| Message {
                message_id: row.message_id,
                at,
                seq,
                time: row.time,
                blocks: row.blocks,
                replies: row.reply_count,
                ..Message::by(row.author)
            });
            Ok(Reply::Messages(PageResponse {
                height: 1,
                items: said.into_iter().collect(),
                next: None,
            }))
        });
}

/// A task by its number; nothing else here has a name of its own.
fn is_called(asked: resource_trait::Query) -> Result<resource_trait::Reply, view::host::Error> {
    use resource_trait::{Address, Described, Label, Query, Reply, Resource, What};
    let Query::Describe {
        what: What::Object { kind, id, .. },
    } = asked
    else {
        panic!("unexpected question of a thing: {asked:?}");
    };
    let described = (kind == "task").then(|| Described {
        at: Address::of(Resource::new(TASK, &kind, &id)),
        seq: None,
        label: Some(Label {
            title: format!("Task {id}"),
            path: vec![id.clone()],
        }),
    });
    Ok(Reply::Described(described))
}

pub(super) fn ada_the_agent() -> identity::Account {
    let mut ada = person(8, "ada");
    ada.card.avatar = Some(files::BlobId::Sha256([8; 32]));
    ada.control = identity::Control::Program {
        manager: 7,
        category: identity::Category::Agent,
        life: identity::Life::Active { keys: Vec::new() },
        script: None,
    };
    ada
}

fn a_thread_linking(tasks: &[u64], works: &Works) -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    for (index, n) in tasks.iter().enumerate() {
        let reply = MsgRow {
            thread: Some(2),
            ..row(10 + index as u64, 8, "")
        };
        talk.replies.borrow_mut().push(linking(reply, &task(*n)));
    }
    open_linking(talk, works)
}

fn open_linking(talk: Talk, works: &Works) -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = open_on(talk, |cx| {
        works.serve(cx);
        roster(cx, vec![person(7, "eddy"), ada_the_agent()]);
        cx.host()
            .handle::<BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nada".to_vec())));
    });
    let route = conversations::link::path(&Address::of(a_page()), None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.host()
        .stream::<view::methods::ChainHeads>()
        .send(view::methods::Head {
            time: NOW,
            ..Default::default()
        });
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        chat.settle_shown_links(cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click("chat-message-m2-replies");
    cx.run_until_parked();
    (cx, view, talk)
}

const FOOT: &str = "chat-thread-2-foot";

pub(super) fn foot_says(cx: &TestAppContext) -> Vec<String> {
    says(cx, FOOT)
}

pub(super) fn says(cx: &TestAppContext, key: &str) -> Vec<String> {
    let mut said = Vec::new();
    let mut nodes = vec![cx.node(key)];
    while let Some(node) = nodes.pop() {
        said.extend(node.text().map(str::to_owned));
        let under_a_photo = matches!(node, view::wire::Node::Image { .. });
        if !under_a_photo {
            nodes.extend(node.children().iter().rev());
        }
    }
    said
}

fn foot_shows_a_photo(cx: &TestAppContext) -> bool {
    fn shows(node: &view::wire::Node) -> bool {
        matches!(node, view::wire::Node::Image { fallback: true, .. })
            || node.children().iter().any(shows)
    }
    shows(cx.node(FOOT))
}

#[test]
fn a_threads_foot_says_who_works_at_the_task_it_links_until_the_task_is_over() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 30))]);
    works.there.replace(vec![(7, bound(true, None))]);
    let (cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(foot_says(&cx)[..], ["ada · thinking", "Task 7", "1m"]);
    assert!(
        foot_shows_a_photo(&cx),
        "ada's, as beside a message of hers"
    );
    assert!(cx.find("chat-thread-2-foot-fold").is_none());

    works.standings.replace(vec![(7, standing(done(), 0))]);
    let (cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert!(cx.find(FOOT).is_none(), "nothing is left unfinished");
    assert!(cx.has_text("Done"), "its card says it is over");
}

#[test]
fn a_count_the_foot_does_not_say_draws_nothing_and_the_next_tool_does() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 30))]);
    works.there.replace(vec![(7, bound(true, None))]);
    let used = |tools, latest: &str| vec![turned(41, tools, latest)];
    works.now.replace(used(1, "reading code"));
    let (mut cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(foot_says(&cx)[0], "ada · reading code");
    let node = cx.host().stand::<agents_trait::Asked>();
    let block = |cx: &mut TestAppContext| {
        node.moved();
        cx.run_until_parked();
    };
    let drawn = cx.renders();
    for tools in 2..5 {
        works.now.replace(used(tools, "reading code"));
        block(&mut cx);
        assert_eq!(cx.renders(), drawn, "a count said nowhere drew");
    }
    works.now.replace(used(5, "committing code"));
    block(&mut cx);
    assert_eq!(foot_says(&cx)[0], "ada · committing code");
}

fn washes(cx: &TestAppContext) -> Vec<String> {
    let mut found = Vec::new();
    let mut nodes = vec![cx.root()];
    while let Some(node) = nodes.pop() {
        let key = node.key().filter(|key| key.starts_with("washed-"));
        found.extend(key.map(str::to_owned));
        nodes.extend(node.children());
    }
    found
}

#[test]
fn a_card_washes_when_its_task_stands_another_way_and_at_no_tool_its_agent_takes_up() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 30))]);
    works.there.replace(vec![(7, bound(true, None))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(washes(&cx).len(), 0, "a card first shown stands still");
    let node = cx.host().stand::<agents_trait::Asked>();
    works.now.replace(vec![turned(41, 1, "committing code")]);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("ada · committing code"));
    assert_eq!(washes(&cx).len(), 0, "another tool is no news");

    let wait = On::Words("the review".into());
    works.there.replace(vec![(7, bound(false, Some(wait)))]);
    node.moved();
    cx.run_until_parked();
    assert!(cx.has_text("Waiting on"));
    let washed = washes(&cx);
    assert!(!washed.is_empty(), "the card turns to what holds the task");
    works.now.replace(Vec::new());
    node.moved();
    cx.run_until_parked();
    assert_eq!(washes(&cx), washed, "one turn washes once");
}

#[test]
fn an_agent_that_moves_is_asked_about_again_at_its_own_link_alone() {
    let works = Works::default();
    let under_way = |n| (n, standing(Stage::UnderWay, 5));
    works.standings.replace((6..9).map(under_way).collect());
    works.there.replace(vec![(7, bound(true, None))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[6, 7, 8], &works);
    let node = cx.host().stand::<agents_trait::Asked>();
    let wait = On::Words("the review".into());
    works.there.replace(vec![(7, bound(false, Some(wait)))]);
    let asked: Vec<String> = (node.moved().into_iter())
        .filter_map(|asked| match asked {
            agents_trait::Query::At {
                which: Which::Link(link),
                ..
            } => Some(link),
            _ => None,
        })
        .collect();
    assert_eq!(asked, [task(7)]);
    cx.run_until_parked();
    assert!(cx.has_text("Waiting on"), "{:?}", cx.texts());
}

#[test]
fn a_task_begun_that_nobody_works_at_says_it_stopped() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    let (cx, _view, _talk) = a_thread_linking(&[7], &works);
    let said = foot_says(&cx);
    assert!(said.contains(&"Stopped".to_owned()), "{said:?}");
}

#[test]
fn one_refusal_leaves_the_other_cards_their_own_answers() {
    let works = Works::default();
    let under_way = |n| (n, standing(Stage::UnderWay, 5));
    works.standings.replace((6..9).map(under_way).collect());
    works.there.replace(vec![(7, bound(true, None))]);
    works.agents_refuse.replace(Some(task(6)));
    let (cx, _view, _talk) = a_thread_linking(&[6, 7, 8], &works);
    let words = |index| says(&cx, &format!("{}-open", card(index)));
    assert_eq!(words(1)[..2], ["Task 7", "ada · thinking"]);
    assert_eq!(words(2)[..2], ["Task 8", "Stopped"]);
    assert_eq!(words(0)[..2], ["Task 6", "Status unavailable"]);
}

#[test]
fn a_new_card_waits_for_its_own_answer_without_hiding_the_one_already_shown() {
    let works = Works::default();
    let under_way = |n| (n, standing(Stage::UnderWay, 5));
    works.standings.replace((6..8).map(under_way).collect());
    works.there.replace(vec![(7, bound(true, None))]);
    works.agents_hold.replace(Some(task(7)));
    let talk = Talk::new();
    talk.rows
        .borrow_mut()
        .push(linking(row(4, 8, ""), &task(6)));
    let reply = MsgRow {
        thread: Some(2),
        ..row(10, 8, "")
    };
    talk.replies.borrow_mut().push(linking(reply, &task(7)));
    let (mut cx, _view, _talk) = open_linking(talk, &works);
    let old = "chat-message-m4-block-0-embed-0-open";
    let new = &format!("{}-open", card(0));
    assert_eq!(says(&cx, old)[..2], ["Task 6", "Stopped"]);
    assert!(says(&cx, new).iter().all(|word| word.trim().is_empty()));
    works.agents_hold.take();
    cx.host().answer_held::<Ask<agents_trait::Asked>>();
    cx.run_until_parked();
    assert_eq!(says(&cx, new)[..2], ["Task 7", "ada · thinking"]);
}

#[test]
fn a_task_under_way_with_no_answer_is_not_said_to_have_stopped() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    works.agents_refuse.replace(Some(task(7)));
    let (cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert!(cx.has_text("Task 7"));
    assert!(!cx.has_text("Stopped"), "{:?}", cx.texts());
    assert!(cx.find(FOOT).is_none());
    assert!(cx.has_text("Status unavailable"));
}

#[test]
fn an_idle_agents_wait_for_a_persons_answer_names_the_person() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    works
        .there
        .replace(vec![(7, bound(false, Some(On::Account(7))))]);
    let (cx, _view, _talk) = a_thread_linking(&[7], &works);
    let said = foot_says(&cx);
    assert!(said.contains(&"eddy".to_owned()), "{said:?}");
}

#[test]
fn a_task_that_waits_on_a_link_is_said_by_what_that_link_is_called() {
    let works = Works::default();
    let on = On::Link(task(8));
    works
        .standings
        .replace(vec![(7, standing(Stage::Waiting { on }, 5))]);
    let (mut cx, view, _talk) = a_thread_linking(&[7], &works);
    let line = cx.update(&view, |chat, _, _| {
        chat.linked_line(&task(7)).expect("a standing")
    });
    assert_eq!(line.words(), "Waiting on Task 8");
    let said = foot_says(&cx);
    assert!(said.contains(&"Task 8".to_owned()), "{said:?}");
}

#[test]
fn several_works_draw_as_one_line_the_one_waiting_on_the_reader_first_and_unfold() {
    let works = Works::default();
    works.standings.replace(vec![
        (6, standing(Stage::UnderWay, 1)),
        (7, standing(Stage::Waiting { on: On::Account(7) }, 90)),
        (8, standing(done(), 0)),
        (9, standing(Stage::UnderWay, 3)),
    ]);
    let (mut cx, _view, _talk) = a_thread_linking(&[6, 7, 8, 9], &works);
    let said = foot_says(&cx);
    assert!(said.contains(&"Task 7".to_owned()), "{said:?}");
    assert!(said.contains(&"+2".to_owned()), "{said:?}");
    assert!(!said.contains(&"Task 6".to_owned()), "{said:?}");

    cx.simulate_click("chat-thread-2-foot-fold");
    cx.run_until_parked();
    let titles = |cx: &TestAppContext| -> Vec<String> {
        let said = foot_says(cx).into_iter();
        said.filter(|said| said.starts_with("Task")).collect()
    };
    assert_eq!(titles(&cx), ["Task 7", "Task 6", "Task 9"]);
    new_code_takes_over(&mut cx);
    assert_eq!(titles(&cx), ["Task 7", "Task 6", "Task 9"]);

    cx.simulate_click("chat-thread-2-foot-fold");
    cx.run_until_parked();
    assert!(cx.find("chat-thread-2-foot-1").is_none());
}

#[test]
fn a_card_says_in_place_of_its_link_how_what_it_links_stands() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    works.there.replace(vec![(7, bound(true, None))]);
    let (mut cx, view, _talk) = a_thread_linking(&[7], &works);
    let line = cx.update(&view, |chat, _, _| {
        chat.linked_line(&task(7)).expect("a standing")
    });
    assert_eq!(line.words(), "ada · thinking");
    let drawn = cx.texts();
    let said = drawn.iter().filter(|text| text.contains("ada · thinking"));
    assert_eq!(said.count(), 2, "on the card and at the foot: {drawn:?}");
}

#[test]
fn a_block_that_moves_only_how_long_ago_draws_those_words_alone() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    works.there.replace(vec![(7, bound(true, None))]);
    let (mut cx, view, _talk) = a_thread_linking(&[7], &works);
    let ago = |cx: &TestAppContext, says: &str| {
        let texts = cx.texts();
        texts.iter().filter(|text| *text == says).count()
    };
    assert_eq!(ago(&cx, "1m"), 2, "{:?}", cx.texts());
    let rooms = view.read(|chat| chat.rooms_shown.clone());
    cx.memo_checks(false);
    cx.host()
        .stream::<view::methods::ChainHeads>()
        .send(view::methods::Head {
            time: NOW + MINUTE,
            ..Default::default()
        });
    cx.run_until_parked();
    assert_eq!((ago(&cx, "1m"), ago(&cx, "2m")), (0, 2), "{:?}", cx.texts());
    let drawn = cx.memos_lowered_for();
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(drawn.iter().all(|age| age.starts_with("ago:")), "{drawn:?}");
    let composer = format!("draft-{}/box", Address::of(a_page()).place_key());

    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert!(
        parts::draws(&mut cx, &composer),
        "{:?}",
        cx.memos_lowered_for()
    );
    let shown = view.read(|chat| chat.rooms_shown.clone());
    assert!(Rc::ptr_eq(&rooms, &shown), "nothing a link reads as moved");
}

#[test]
fn on_a_phone_the_foot_stands_over_the_reply_field_of_an_open_thread() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    works.there.replace(vec![(7, bound(true, None))]);
    let talk = Talk::new();
    let reply = MsgRow {
        thread: Some(2),
        ..row(10, 8, "")
    };
    talk.replies.borrow_mut().push(linking(reply, &task(7)));
    let (mut cx, _view, _talk) = open_on(talk, |cx| works.serve(cx));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
    cx.run_until_parked();
    let said = foot_says(&cx);
    assert!(said.contains(&"ada · thinking".to_owned()), "{said:?}");
}

#[test]
fn pressing_a_line_of_the_foot_opens_its_work() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[7], &works);
    cx.host().handle::<view::methods::LinkVisit>(|_| Ok(()));
    cx.simulate_click("chat-thread-2-foot-0");
    cx.run_until_parked();
    let opened = cx.host().visited(view::methods::LinkPlace::Beside);
    assert_eq!(opened.len(), 1, "{opened:?}");
}

pub(super) fn waits_on(account: u64) -> Standing {
    standing(
        Stage::Waiting {
            on: On::Account(account),
        },
        5,
    )
}

fn card(index: u64) -> String {
    format!("chat-message-m{}-block-0-embed-0", 10 + index)
}

fn stands_whole(cx: &TestAppContext, index: u64) -> Option<bool> {
    let card = card(index);
    cx.find(&card)?;
    let whole = matches!(cx.node(&card), view::wire::Node::Embed { flows: true, .. });
    Some(whole)
}

fn tasks_write(cx: &TestAppContext) {
    let change = Change {
        height: 9,
        keys: Vec::new(),
    };
    cx.host().stream::<Changes<Tasks>>().send(Some(change));
}

pub(super) fn tasks_wrote(cx: &mut TestAppContext) {
    tasks_write(cx);
    cx.run_until_parked();
}

#[test]
fn a_card_that_waits_for_the_readers_answer_opens_whole_by_itself() {
    let works = Works::default();
    works.offers.replace(vec![6, 8]);
    works
        .standings
        .replace(vec![(6, waits_on(7)), (7, waits_on(7)), (8, waits_on(8))]);
    let (cx, _view, _talk) = a_thread_linking(&[6, 7, 8], &works);
    assert_eq!(stands_whole(&cx, 0), Some(true));
    assert_eq!(stands_whole(&cx, 1), None, "its program offers no answer");
    assert_eq!(stands_whole(&cx, 2), None, "it waits on another");
}

#[test]
fn one_of_several_accounts_waited_on_is_waited_on() {
    let works = Works::default();
    works.offers.replace(vec![7]);
    let on = On::Accounts(vec![8, 7]);
    let standing = standing(Stage::Waiting { on }, 5);
    works.standings.replace(vec![(7, standing)]);
    let (mut cx, view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(stands_whole(&cx, 0), Some(true));
    let line = cx.update(&view, |chat, _, _| {
        chat.linked_line(&task(7)).expect("a standing")
    });
    assert_eq!(line.words(), "Waiting on ada, eddy");
}

#[test]
fn an_answer_moves_no_card_and_a_later_one_comes_folded() {
    let works = Works::default();
    works.offers.replace(vec![7, 8]);
    let stand = |seventh, eighth| {
        works.standings.replace(vec![(7, seventh), (8, eighth)]);
    };
    stand(waits_on(7), waits_on(8));
    let (mut cx, view, _talk) = a_thread_linking(&[7, 8], &works);
    let keys = |view: &Entity<Conversation>| {
        view.read(|chat| chat.drawn(Pane::Thread(2)).borrow().keys.clone())
    };
    let before = keys(&view);
    stand(waits_on(7), waits_on(7));
    tasks_wrote(&mut cx);
    assert_eq!(stands_whole(&cx, 0), Some(true));
    assert_eq!(stands_whole(&cx, 1), None, "the first wants its answer");

    stand(standing(done(), 0), waits_on(7));
    tasks_wrote(&mut cx);
    assert_eq!(stands_whole(&cx, 0), Some(true), "answered, it stays");
    assert_eq!(stands_whole(&cx, 1), None, "and the other does not open");
    assert_eq!(keys(&view), before, "the list's rows are the same ones");

    cx.simulate_click(&format!("{}-unfold", card(1)));
    cx.run_until_parked();
    assert_eq!(stands_whole(&cx, 1), Some(true), "one press opens it whole");
}

#[test]
fn how_a_linked_thing_stands_draws_the_card_and_the_foot_that_say_it() {
    let works = Works::default();
    let under_way = |minutes| standing(Stage::UnderWay, minutes);
    works
        .standings
        .replace(vec![(7, under_way(5)), (8, under_way(5))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[7, 8], &works);
    cx.drawn_until_parked();
    works
        .standings
        .replace(vec![(7, standing(done(), 0)), (8, under_way(5))]);
    tasks_write(&cx);
    let drawn = cx.drawn_until_parked();
    assert!(cx.has_text("Done"), "{:?}", cx.texts());
    let its_age = "ago".to_owned();
    let its_own = BTreeSet::from([format!("{}-link", card(0)), FOOT.to_owned(), its_age]);
    assert_eq!(drawn, its_own, "{:?}", cx.memos_lowered_for());
}

#[test]
fn the_readers_own_fold_wins() {
    let works = Works::default();
    works.offers.replace(vec![7, 8]);
    works
        .standings
        .replace(vec![(7, waits_on(7)), (8, waits_on(7))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[7, 8], &works);
    assert_eq!(stands_whole(&cx, 0), Some(true));
    assert_eq!(stands_whole(&cx, 1), Some(true), "both waited at the start");
    let unfold = format!("{}-unfold", card(0));
    cx.simulate_click(&unfold);
    cx.run_until_parked();
    assert_eq!(stands_whole(&cx, 0), None);
    tasks_wrote(&mut cx);
    assert_eq!(stands_whole(&cx, 0), None);
    assert_eq!(stands_whole(&cx, 1), Some(true));
    cx.simulate_click(&unfold);
    cx.run_until_parked();
    assert_eq!(stands_whole(&cx, 0), Some(true));
}

#[test]
fn a_thing_already_over_is_folded_and_opens_as_any_card_does() {
    let works = Works::default();
    works.offers.replace(vec![7]);
    works.standings.replace(vec![(7, standing(done(), 5))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(stands_whole(&cx, 0), None);
    cx.simulate_click(&format!("{}-unfold", card(0)));
    cx.run_until_parked();
    assert_eq!(stands_whole(&cx, 0), Some(false));
}

#[test]
fn the_readers_fold_outlives_the_threads_rows() {
    let works = Works::default();
    works.offers.replace(vec![7]);
    works.standings.replace(vec![(7, waits_on(7))]);
    let (mut cx, view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(stands_whole(&cx, 0), Some(true));
    cx.simulate_click(&format!("{}-unfold", card(0)));
    cx.run_until_parked();
    assert_eq!(stands_whole(&cx, 0), None);
    for _ in ["closed", "opened again"] {
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
    }
    assert!(cx.has_text("Task 7"), "{:?}", cx.texts());
    assert_eq!(stands_whole(&cx, 0), None);
}

fn new_code_takes_over(cx: &mut TestAppContext) {
    let state = cx.snapshot().expect("the view hands its state over");
    let view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn what_the_reader_opened_and_folded_stays_so_as_new_code_takes_over() {
    let works = Works::default();
    works.offers.replace(vec![8]);
    works
        .standings
        .replace(vec![(7, standing(done(), 5)), (8, waits_on(7))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[7, 8], &works);
    let stand = |cx: &TestAppContext| [0, 1].map(|index| stands_whole(cx, index));
    assert_eq!(stand(&cx), [None, Some(true)]);
    for index in [0, 1] {
        cx.simulate_click(&format!("{}-unfold", card(index)));
        cx.run_until_parked();
    }
    assert_eq!(stand(&cx), [Some(false), None]);
    new_code_takes_over(&mut cx);
    assert!(cx.has_text("Task 8"), "{:?}", cx.texts());
    assert_eq!(stand(&cx), [Some(false), None]);
}

#[test]
fn a_card_the_reader_opened_holds_a_later_one_folded_too() {
    let works = Works::default();
    works.offers.replace(vec![6, 7, 8]);
    let stand = |sixth, seventh, eighth| {
        let standings = vec![(6, sixth), (7, seventh), (8, eighth)];
        works.standings.replace(standings);
    };
    stand(waits_on(7), waits_on(8), waits_on(8));
    let (mut cx, _view, _talk) = a_thread_linking(&[6, 7, 8], &works);
    stand(waits_on(7), waits_on(7), waits_on(8));
    tasks_wrote(&mut cx);
    assert_eq!(stands_whole(&cx, 1), None);
    cx.simulate_click(&format!("{}-unfold", card(1)));
    cx.run_until_parked();
    stand(standing(done(), 0), waits_on(7), waits_on(7));
    tasks_wrote(&mut cx);
    assert_eq!(stands_whole(&cx, 1), Some(true));
    assert_eq!(stands_whole(&cx, 2), None, "the opened one waits");
    stand(standing(done(), 0), standing(done(), 0), waits_on(8));
    tasks_wrote(&mut cx);
    new_code_takes_over(&mut cx);
    assert!(stands_whole(&cx, 1).is_some(), "answered, it stays");
}

#[test]
fn an_offer_that_did_not_read_is_asked_again_once_its_program_changes() {
    let works = Works::default();
    works.offers.replace(vec![7]);
    works.offers_refused.set(true);
    works.standings.replace(vec![(7, waits_on(7))]);
    let (mut cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(stands_whole(&cx, 0), None);
    works.offers_refused.set(false);
    tasks_wrote(&mut cx);
    assert_eq!(stands_whole(&cx, 0), Some(true));
}

#[test]
fn a_link_reads_as_where_it_leads_until_its_program_names_it_and_its_card_as_nothing() {
    let works = Works::default();
    works.standings.replace(vec![(56, standing(done(), 0))]);
    let talk = Talk::new();
    talk.rows
        .borrow_mut()
        .push(linking(row(4, 8, ""), &task(56)));
    let (mut cx, view, _talk) = open_on(talk, |cx| {
        works.serve(cx);
        roster(cx, vec![person(7, "eddy"), ada_the_agent()]);
        cx.host()
            .handle::<BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nada".to_vec())));
        cx.host().never::<NamedQuery>();
    });
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        chat.settle_shown_links(cx);
        cx.notify();
    });
    cx.run_until_parked();
    let texts = cx.texts().join("\n");
    assert!(texts.contains("Task · 56"), "{texts}");
    assert!(!texts.contains("duck://"), "{texts}");
    let card = "chat-message-m4-block-0-embed-0";
    let said = |cx: &TestAppContext| -> Vec<String> {
        let words = says(cx, &format!("{card}-open"));
        words.into_iter().filter(|said| said != "\u{a0}").collect()
    };
    assert_eq!(said(&cx), Vec::<String>::new());
    works.serve(&mut cx);
    cx.host().answer_held::<NamedQuery>();
    cx.run_until_parked();
    assert_eq!(said(&cx)[..2], ["Task 56", "Done"]);
}

/// The view of a program whose manifest names it and says what it is for.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct NowsScreen;

impl View for NowsScreen {
    const NAME: &'static str = "Now";
    const DESCRIPTION: &'static str = "Who works here at this moment.";
}

impl Render for NowsScreen {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn now() -> String {
    const PROGRAM: &str = "ducktape-industries/subscriptions";
    ducklink::mint(&session().chain_id, PROGRAM, &["now"]).expect("a screen's link")
}

/// A room of this one message, on a network that runs Now, which answers nothing of its links. The
/// sections of its code are held.
fn a_room_that_says(message: MsgRow) -> TestAppContext {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(message);
    let (mut cx, view, _talk) = open_on(talk, |cx| {
        Works::default().serve(cx);
        cx.host().handle::<Ask<programs_role::Contract>>(|query| {
            let programs_role::Query::Program(program) = query else {
                panic!("unexpected programs query: {query:?}")
            };
            let entry = Some(programs_role::Entry {
                code: TASK_CODE,
                program,
                params: Vec::new(),
            });
            Ok(programs_role::Reply::Program { height: 1, entry })
        });
        cx.host().never::<BlobSection>();
    });
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        chat.settle_shown_links(cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx
}

fn nows_code_is_read(cx: &mut TestAppContext) {
    const LEN: usize = view::manifest_len::<NowsScreen>();
    cx.host().handle::<BlobSection>(|asked: SectionAsk| {
        let manifest = view::manifest_bytes::<NowsScreen, LEN>().to_vec();
        let is_asked_for = asked.name == view::wire::manifest::MANIFEST_SECTION;
        let section = is_asked_for.then_some(manifest);
        Ok(Some(Sectioned { section }))
    });
    cx.host().answer_held::<BlobSection>();
    cx.run_until_parked();
}

#[test]
fn a_card_for_a_programs_screen_says_the_name_the_sidebar_shows_and_no_program_or_path() {
    let mut cx = a_room_that_says(linking(row(4, 8, ""), &now()));
    nows_code_is_read(&mut cx);
    let card = says(&cx, "chat-message-m4-block-0-embed-0-open");
    assert_eq!(card, ["Now", "Who works here at this moment."]);
    let texts = cx.texts().join("\n");
    assert!(!texts.contains("Subscriptions"), "{texts}");
}

#[test]
fn a_message_drawn_before_a_screen_in_its_words_has_a_name_is_drawn_again_with_it() {
    let mut message = linking(row(4, 8, ""), &now());
    let Block::Paragraph(spans) = &mut message.blocks[0] else {
        panic!("a paragraph")
    };
    let words = |text: &str| Span {
        text: text.into(),
        marks: Vec::new(),
    };
    spans.insert(0, words("Look at "));
    spans.push(words(" first"));
    let mut cx = a_room_that_says(message);
    let texts = cx.texts().join("\n");
    assert!(
        texts.contains("Look at Subscriptions · now first"),
        "{texts}"
    );
    nows_code_is_read(&mut cx);
    let texts = cx.texts().join("\n");
    assert!(texts.contains("Look at Now first"), "{texts}");
}
