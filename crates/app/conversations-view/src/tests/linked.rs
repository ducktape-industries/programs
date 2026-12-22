//! How linked work stands against the fake host: on a link's card, and at a thread's foot over its
//! reply field, read from the programs' own answers and harness's, on a wide pane and a phone.
use super::*;
use ::store::standings::{LinkStandings, On, Stage, Standing, Standings, Tone};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations::{Block, Mark, Span};
use harness::{Asking, BoundConversation, WaitFor};
use view::methods::{BlobSection, Call, NamedQuery, Sectioned};

const TASK: &str = "ducktape-industries/task";
const NOW: u64 = 1_800_000_000_000;
const MINUTE: u64 = 60_000;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Nothing {
    Nothing,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asked {
    LinkPreviews(::store::labels::LinkPreviews),
    LinkStandings(LinkStandings),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answered {
    LinkPreviews(::store::labels::Labels),
    LinkStandings(Standings),
}

struct Tasks;

impl program::Program for Tasks {
    const NAME: &'static str = TASK;
    type Op = Nothing;
    type Query = Asked;
    type Reply = Answered;

    fn query(_: &program::QueryCtx, asked: Asked) -> Result<Answered, program::Error> {
        Ok(Works::default().answer(asked))
    }
}

/// The tasks the fake network holds and who works at each.
#[derive(Clone, Default)]
struct Works {
    standings: Rc<RefCell<Vec<(u64, Standing)>>>,
    there: Rc<RefCell<Vec<(u64, BoundConversation)>>>,
    turns: Rc<RefCell<Vec<harness::WorkingTurn>>>,
    harness_refuses: Rc<std::cell::Cell<bool>>,
}

fn task(n: u64) -> String {
    ducklink::mint(&session().chain_id, TASK, &[&n.to_string()]).expect("a task's link")
}

fn standing(stage: Stage, minutes_ago: u64) -> Standing {
    Standing {
        stage,
        since: NOW - minutes_ago * MINUTE,
    }
}

fn done() -> Stage {
    Stage::Over {
        word: "Done".into(),
        tone: Tone::Good,
    }
}

fn bound(asking: Asking, waiting: Option<WaitFor>) -> BoundConversation {
    BoundConversation {
        conversation: 41,
        agent: 8,
        asking,
        opened: 0,
        last_time: NOW - MINUTE,
        kept: None,
        waiting,
    }
}

fn linking(row: MsgRow, link: &str) -> MsgRow {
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

    fn serve(&self, cx: &mut TestAppContext) {
        cx.host()
            .handle::<Ask<programs::Programs>>(|query| match query {
                programs::Query::Program(name) => {
                    let runs = name == TASK;
                    let entry = runs.then(|| programs::Entry {
                        code: abi::BlobId::Sha256([1; 32]),
                        program: name,
                        params: Vec::new(),
                    });
                    Ok(programs::Reply::Program { height: 1, entry })
                }
                query => panic!("unexpected programs query: {query:?}"),
            });
        cx.host().handle::<BlobSection>(|_| {
            let interface = program::schema::interface::<Tasks>();
            Ok(Some(Sectioned {
                section: Some(borsh::to_vec(&interface).expect("a schema's bytes")),
            }))
        });
        let works = self.clone();
        cx.host().handle::<NamedQuery>(move |call: Call| {
            let asked = abi::decode(&call.body).expect("a question of links");
            Ok(abi::encode(&works.answer(asked)))
        });
        let there = self.there.clone();
        let turns = self.turns.clone();
        let refuses = self.harness_refuses.clone();
        cx.host()
            .handle::<Ask<harness::Harness>>(move |asked| match asked {
                harness::Query::PostDetails { .. } => Ok(harness::Reply::PostDetails(empty())),
                harness::Query::Marks { .. } => Ok(harness::Reply::Marks(empty())),
                harness::Query::WorkingTurns { .. } => {
                    Ok(harness::Reply::WorkingTurns(turns.borrow().clone()))
                }
                harness::Query::StandingAt { .. } if refuses.get() => Err(view::host::Error::new(
                    "unsupported",
                    "this harness has no such query",
                )),
                harness::Query::StandingAt { links, .. } => {
                    Ok(harness::Reply::StandingAt(harness::PageResponse {
                        height: 1,
                        items: (there.borrow().iter())
                            .map(|(n, row)| (task(*n), row.clone()))
                            .filter(|(link, _)| links.contains(link))
                            .collect(),
                        next: None,
                    }))
                }
                query => panic!("unexpected harness question: {query:?}"),
            });
    }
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
    let (mut cx, view, talk) = open_on(talk, |cx| works.serve(cx));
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
        chat.toggle_thread(2, cx);
    });
    cx.run_until_parked();
    (cx, view, talk)
}

const FOOT: &str = "chat-thread-2-foot";

fn foot_says(cx: &TestAppContext) -> Vec<String> {
    let mut said = Vec::new();
    let mut nodes = vec![cx.node(FOOT)];
    while let Some(node) = nodes.pop() {
        said.extend(node.text().map(str::to_owned));
        nodes.extend(node.children().iter().rev());
    }
    said
}

#[test]
fn a_threads_foot_says_who_works_at_the_task_it_links_until_the_task_is_over() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 30))]);
    works.there.replace(vec![(7, bound(Asking::Running, None))]);
    let (cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(foot_says(&cx)[..], ["A", "ada · thinking", "Task 7", "1m"]);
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
    works.there.replace(vec![(7, bound(Asking::Running, None))]);
    let used = |tools, latest: &str| {
        vec![harness::WorkingTurn {
            conversation: 41,
            tools,
            latest: latest.into(),
        }]
    };
    works.turns.replace(used(1, "reading code"));
    let (mut cx, _view, _talk) = a_thread_linking(&[7], &works);
    assert_eq!(foot_says(&cx)[1], "ada · reading code");
    let block = |cx: &mut TestAppContext| {
        cx.host()
            .stream::<view::methods::Changes<harness::Harness>>()
            .send(None);
        cx.run_until_parked();
    };
    let drawn = cx.renders();
    for tools in 2..5 {
        works.turns.replace(used(tools, "reading code"));
        block(&mut cx);
        assert_eq!(cx.renders(), drawn, "a count said nowhere drew");
    }
    works.turns.replace(used(5, "committing code"));
    block(&mut cx);
    assert_eq!(foot_says(&cx)[1], "ada · committing code");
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
fn a_task_under_way_says_nothing_where_harness_has_not_said_who_is_there() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    works.harness_refuses.set(true);
    let (cx, view, _talk) = a_thread_linking(&[7], &works);
    assert!(cx.has_text("Task 7"));
    assert!(!cx.has_text("Stopped"), "{:?}", cx.texts());
    assert!(cx.find(FOOT).is_none());
    view.read(|chat| assert_eq!(chat.linked_line(&task(7)), None));
}

#[test]
fn an_idle_agents_wait_for_a_persons_answer_names_the_person() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    let wait = WaitFor::Message {
        channel: "dm-7-8".into(),
        from: Some(7),
        mentions_me: false,
    };
    works
        .there
        .replace(vec![(7, bound(Asking::Idle, Some(wait)))]);
    let (cx, _view, _talk) = a_thread_linking(&[7], &works);
    let said = foot_says(&cx);
    assert!(said.contains(&"eddy’s answer".to_owned()), "{said:?}");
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
    let titles: Vec<String> = (foot_says(&cx).into_iter())
        .filter(|said| said.starts_with("Task"))
        .collect();
    assert_eq!(titles, ["Task 7", "Task 6", "Task 9"]);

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
    works.there.replace(vec![(7, bound(Asking::Running, None))]);
    let (cx, view, _talk) = a_thread_linking(&[7], &works);
    let line = view.read(|chat| chat.linked_line(&task(7)).expect("a standing"));
    assert_eq!(line.words(), "ada · thinking");
    let drawn = cx.texts();
    let said = drawn.iter().filter(|text| text.contains("ada · thinking"));
    assert_eq!(said.count(), 2, "on the card and at the foot: {drawn:?}");
}

#[test]
fn on_a_phone_the_foot_stands_over_the_reply_field_of_an_open_thread() {
    let works = Works::default();
    works
        .standings
        .replace(vec![(7, standing(Stage::UnderWay, 5))]);
    works.there.replace(vec![(7, bound(Asking::Running, None))]);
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
    cx.host().handle::<view::methods::LinkPane>(|_| Ok(()));
    cx.simulate_click("chat-thread-2-foot-0");
    cx.run_until_parked();
    let opened = cx.host().requests::<view::methods::LinkPane>();
    assert_eq!(opened.len(), 1, "{opened:?}");
}
