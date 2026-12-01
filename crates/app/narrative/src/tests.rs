//! The graph's rows, the reads over them, what a settled conversation is read as, and the replay
//! that applies a model's answer only to the graph it was asked of, asking afresh if it won't parse.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::awaiting::{Step, start};
use ::program::{BlobId, Env, MockHost, Sibling};
use abi::role::halo::http;
use harness::{Body, Frame, Principal, Said, Settled, ThreadRow};
use memory::harvest::{self, HarvestInput};
use memory::llm::MockLlm;
use memory::model::Graph;
use memory::projection::{self, PER_MIDPOINT_CAP, RULES, TOTAL_LEAF_CAP};
use model_wire::{Block, Event, Lane, Reply as Answered, Stop, Usage};
use serde_json::{Value, json};
use store::{PageRequest, PageResponse};

use crate::graph::{Rows, load, save};
use crate::harvest::{ACTIVATED, MARK, Replayed, answered, asked_of, batch, public_words};
use crate::{Entry, Narrative, Op, Work};

const AGENT: u64 = 21;
const NOW: u64 = 1_800_000_000;
const THREAD: u64 = 7;
const PERSON: u64 = 15;

struct Harness {
    row: ThreadRow,
    frames: Vec<Frame>,
    inherited: u64,
    read_from: Vec<u64>,
    probed: Vec<u64>,
}

type Kept = Rc<RefCell<Harness>>;

const TURNS: [(&str, &str); 2] = [
    (
        "Lisa moved to Busan last month, and her sister Mina visits her there",
        "Noted: Lisa lives in Busan now.",
    ),
    (
        "Mina works as a nurse at the Busan hospital",
        "Got it, Mina is a nurse.",
    ),
];

fn state(id: &str, distillant: &str, text: &str, alias: &str) -> Value {
    json!({
        "id": id,
        "distillants": [distillant],
        "text": text,
        "relation": "novel",
        "target": "",
        "importance": 0.8,
        "aliases": [alias],
    })
}

fn harvest_of(turn: usize) -> String {
    let ops = match turn {
        0 => json!({
            "episodes": [{"text": "Lisa moved to Busan; Mina visits her.", "tags": ["people/lisa", "people/mina"]}],
            "states": [
                state("lisa-home", "people/lisa", "Lisa lives in Busan.", "Lisa"),
                state("mina-sister", "people/mina", "Mina is Lisa's sister and visits her in Busan.", "Mina"),
            ],
        }),
        _ => json!({
            "episodes": [{"text": "Mina told of her work.", "tags": ["people/mina"]}],
            "states": [
                state("mina-work", "people/mina", "Mina works as a nurse at the Busan hospital.", "Mina"),
            ],
        }),
    };
    ops.to_string()
}

fn harvested(turns: &[(&str, &str)]) -> Graph {
    let mut graph = Graph::seed();
    for (turn, (heard, said)) in turns.iter().enumerate() {
        let input = HarvestInput::turn(heard, said);
        let answer = json!([{"type": "text", "text": harvest_of(turn)}]);
        let model = MockLlm::scripted(vec![answer]);
        harvest::run(&model, &mut graph, &input, NOW).expect("the harvest applies");
    }
    graph
}

fn env() -> Env {
    Env {
        time: NOW * 1000,
        ..MockHost::env(crate::PROGRAM)
    }
}

fn harvest_work() -> Work {
    Work::Harvest {
        from: 3,
        upto: 4,
        heard: TURNS[1].0.into(),
        said: TURNS[1].1.into(),
    }
}

fn turn_frame(seq: u64, text: &str) -> Frame {
    let body = Body::Turn {
        model: "m".into(),
        config: BlobId::Sha256([0; 32]),
        said: vec![Said::Text(text.into())],
        stop: harness::Stop::EndTurn,
        usage: harness::Usage::default(),
    };
    Frame {
        seq,
        height: seq,
        time: 0,
        body,
    }
}

fn post_frame(seq: u64, author: Principal, text: &str) -> Frame {
    let body = Body::Post {
        author,
        text: text.into(),
    };
    Frame {
        seq,
        height: seq,
        time: 0,
        body,
    }
}

fn row(frames: u64) -> ThreadRow {
    ThreadRow {
        id: THREAD,
        agent: AGENT,
        manager: 17,
        place: "j-1".into(),
        title: String::new(),
        opened: 1,
        closed: false,
        frames,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: harness::Asking::Idle,
        open_calls: 0,
        held: 0,
        sealed: 0,
        base: 1,
        tail_from: 1,
        summary: None,
        context: harness::Context::Measured(0),
        compact_before: None,
        last_height: 0,
        last_time: 0,
    }
}

fn kept(row: ThreadRow, frames: Vec<Frame>, inherited: u64) -> Kept {
    Rc::new(RefCell::new(Harness {
        row,
        frames,
        inherited,
        read_from: Vec::new(),
        probed: Vec::new(),
    }))
}

fn seated(kept: &Kept) -> MockHost {
    let host = MockHost::default();
    let kept = kept.clone();
    let answer: Sibling = Box::new(move |_, request| {
        let kept = &mut *kept.borrow_mut();
        let asked: harness::Query = abi::decode(request).expect("a harness query");
        let reply = match asked {
            harness::Query::Thread { thread } => {
                harness::Reply::Thread(Some(kept.row.clone()).filter(|row| row.id == thread))
            }
            harness::Query::Inherited { .. } => harness::Reply::Inherited(kept.inherited),
            harness::Query::FramesFrom { from, page, .. } => {
                match page.limit {
                    Some(_) => kept.probed.push(from),
                    None => kept.read_from.push(from),
                }
                let after = kept.frames.iter().filter(|frame| frame.seq >= from);
                harness::Reply::Frames(PageResponse {
                    items: after
                        .take(page.limit.unwrap_or(u64::MAX) as usize)
                        .cloned()
                        .collect(),
                    next: None,
                    height: 0,
                })
            }
            _ => panic!("narrative asks harness only Thread, Inherited and FramesFrom"),
        };
        Ok(abi::encode(&reply))
    });
    host.borrow_mut()
        .siblings
        .insert(harness::PROGRAM.into(), answer);
    host
}

fn settle(host: &MockHost) {
    let op = abi::encode(&Op::Settled(Settled { thread: THREAD }));
    match start::<Narrative>(host.exec(env()), &op) {
        Step::Done(done) => done.expect("it settles"),
        Step::Parked(_) => panic!("frames no person posted in ask no model"),
    }
}

fn mark(host: &MockHost) -> Option<u64> {
    MARK.get(&host.query(env()), &THREAD)
        .expect("the mark reads")
}

fn stored(host: &MockHost, graph: &Graph) {
    save(&host.exec(env()), AGENT, &Rows::default(), graph);
}

#[test]
fn a_saved_graph_loads_back_as_it_was() {
    let host = MockHost::default();
    let graph = harvested(&TURNS);
    assert!(!graph.leaves.is_empty(), "the mock's harvest wrote leaves");
    stored(&host, &graph);
    let (loaded, rows) = load(&host.query(env()), AGENT).expect("it loads");
    assert_eq!(rows, Rows::of(&graph));
    assert_eq!(Rows::of(&loaded), Rows::of(&graph));
}

#[test]
fn a_graph_never_stored_loads_as_the_seed() {
    let host = MockHost::default();
    let (loaded, rows) = load(&host.query(env()), AGENT).expect("it loads");
    assert_eq!(rows, Rows::default());
    assert_eq!(Rows::of(&loaded), Rows::of(&Graph::seed()));
}

#[test]
fn a_save_over_what_was_read_leaves_the_rows_of_the_new_graph() {
    let host = MockHost::default();
    let first = harvested(&TURNS[..1]);
    stored(&host, &first);
    let (mut graph, before) = load(&host.query(env()), AGENT).expect("it loads");
    let input = HarvestInput::turn(TURNS[1].0, TURNS[1].1);
    let answer = json!([{"type": "text", "text": harvest_of(1)}]);
    harvest::run(&MockLlm::scripted(vec![answer]), &mut graph, &input, NOW)
        .expect("the harvest applies");
    let forgotten = graph.leaves.keys().next().cloned().expect("a leaf");
    let _ = graph.forget(&forgotten, NOW);
    save(&host.exec(env()), AGENT, &before, &graph);
    let (loaded, _) = load(&host.query(env()), AGENT).expect("it loads");
    assert_eq!(Rows::of(&loaded), Rows::of(&graph));
    assert!(!loaded.leaves.contains_key(&forgotten));
}

#[test]
fn search_ranks_what_the_whole_graph_would() {
    let host = MockHost::default();
    let graph = harvested(&TURNS);
    stored(&host, &graph);
    for text in ["where does Lisa live", "what does Mina do", "Busan"] {
        let whole =
            projection::project_with_caps(&graph, text, NOW, PER_MIDPOINT_CAP, TOTAL_LEAF_CAP);
        let expected: Vec<(String, Vec<String>)> = whole
            .opened
            .iter()
            .filter(|opened| !opened.leaf_ids.is_empty())
            .map(|opened| (opened.distillant_id.clone(), opened.leaf_ids.clone()))
            .collect();
        let found =
            crate::read::search(&host.query(env()), AGENT, text, None, None).expect("it searches");
        let got: Vec<(String, Vec<String>)> = found
            .distillants
            .iter()
            .map(|found| {
                let leaves = found.leaves.iter().map(|leaf| leaf.id.clone()).collect();
                (found.id.clone(), leaves)
            })
            .collect();
        assert_eq!(got, expected, "{text}");
    }
}

#[test]
fn search_pages_on_from_where_the_last_page_ended() {
    let host = MockHost::default();
    let graph = harvested(&TURNS);
    stored(&host, &graph);
    let all = crate::read::search(&host.query(env()), AGENT, "Lisa Mina Busan", None, None)
        .expect("it searches");
    let every: Vec<String> = all
        .distillants
        .iter()
        .flat_map(|found| found.leaves.iter().map(|leaf| leaf.id.clone()))
        .collect();
    let first = crate::read::search(&host.query(env()), AGENT, "Lisa Mina Busan", Some(1), None)
        .expect("it searches");
    let shown: Vec<String> = first
        .distillants
        .iter()
        .flat_map(|found| found.leaves.iter().map(|leaf| leaf.id.clone()))
        .collect();
    assert_eq!(shown, every[..1]);
    let more = every.len() > 1;
    assert_eq!(first.next.is_some(), more);
}

#[test]
fn open_answers_the_roots_a_node_and_nothing_for_no_node() {
    let host = MockHost::default();
    let graph = harvested(&TURNS);
    stored(&host, &graph);
    let query = host.query(env());
    let roots = crate::read::open(&query, AGENT, "", None, None)
        .expect("it opens")
        .expect("the roots");
    let named: Vec<String> = roots
        .entries
        .iter()
        .map(|entry| match entry {
            Entry::Child { id, .. } => id.clone(),
            Entry::Leaf(leaf) => leaf.id.clone(),
        })
        .collect();
    let mut expected: Vec<String> = graph
        .distillants
        .values()
        .filter(|distillant| distillant.parents.is_empty())
        .map(|distillant| distillant.id.clone())
        .collect();
    expected.push(RULES.to_owned());
    assert_eq!(named, expected);
    let parent = graph
        .leaves
        .values()
        .find_map(|leaf| leaf.parents.first().cloned())
        .expect("a leaf under a distillant");
    let opened = crate::read::open(&query, AGENT, &parent, None, None)
        .expect("it opens")
        .expect("the node");
    let under = graph.leaves_under(&parent).len();
    let leaves = opened
        .entries
        .iter()
        .filter(|entry| matches!(entry, Entry::Leaf(_)))
        .count();
    assert_eq!(leaves, under.min(TOTAL_LEAF_CAP));
    let none = crate::read::open(&query, AGENT, "no-such-node", None, None).expect("it opens");
    assert_eq!(none, None);
}

#[test]
fn a_turn_says_its_text_and_its_chat_posts_in_public() {
    let said = vec![
        Said::Thinking {
            text: "private reasoning".into(),
            signature: "sig".into(),
        },
        Said::Text("I'll post it.".into()),
        Said::ToolUse {
            id: "1".into(),
            name: "chat_post".into(),
            input: r#"{"channel":"j-1","text":"Lisa lives in Busan."}"#.into(),
        },
        Said::ToolUse {
            id: "3".into(),
            name: "post".into(),
            input: r#"{"at":{"resource":{"program":"pages","kind":"page","id":"7"},"anchor":[]},"text":"Bo lives in Seoul."}"#.into(),
        },
        Said::ToolUse {
            id: "2".into(),
            name: "files_read".into(),
            input: r#"{"path":"/secret","text":"not said"}"#.into(),
        },
    ];
    assert_eq!(
        public_words(&said),
        "I'll post it.\nLisa lives in Busan.\nBo lives in Seoul."
    );
}

#[test]
fn an_answer_applies_only_to_the_graph_it_was_asked_of() {
    let graph = harvested(&TURNS[..1]);
    let work = harvest_work();
    let request = asked_of(&graph, &work, NOW).expect("a harvest asks");
    let text = [harvest_of(1)];
    let mut same = graph.clone();
    answered(&mut same, &work, NOW, &request, &text).expect("it applies");
    assert_ne!(Rows::of(&same), Rows::of(&graph));
    let mut moved = harvested(&TURNS);
    let refused = answered(&mut moved, &work, NOW, &request, &text);
    assert!(matches!(refused, Err(Replayed::Failed(_))), "{refused:?}");
    assert_eq!(Rows::of(&moved), Rows::of(&harvested(&TURNS)));
}

#[test]
fn an_answer_that_does_not_parse_is_asked_again_afresh() {
    let graph = harvested(&TURNS[..1]);
    let work = harvest_work();
    let request = asked_of(&graph, &work, NOW).expect("a harvest asks");
    let degenerate = "{\"episodes\": [".to_owned();
    let mut first = graph.clone();
    let once = std::slice::from_ref(&degenerate);
    let again = answered(&mut first, &work, NOW, &request, once);
    assert!(matches!(again, Err(Replayed::Again)), "{again:?}");
    assert_eq!(Rows::of(&first), Rows::of(&graph));
    let mut second = graph.clone();
    let answers = [degenerate.clone(), harvest_of(1)];
    answered(&mut second, &work, NOW, &request, &answers).expect("the fresh answer applies");
    assert_ne!(Rows::of(&second), Rows::of(&graph));
    let mut twice = graph.clone();
    let answers = [degenerate.clone(), degenerate];
    let failed = answered(&mut twice, &work, NOW, &request, &answers);
    assert!(matches!(failed, Err(Replayed::Failed(_))), "{failed:?}");
}

#[test]
fn a_batch_is_what_people_posted_and_what_the_agent_said_in_public() {
    let frames = [
        post_frame(1, Principal::Account(PERSON), "Lisa moved to Busan"),
        turn_frame(2, "Noted."),
        post_frame(3, Principal::Root, "Wait 1 is over: block 3 has come."),
        post_frame(4, Principal::Account(AGENT), "a word from another agent"),
        turn_frame(5, "Got it."),
    ];
    let person = |author: &Principal| Ok(*author == Principal::Account(PERSON));
    let found = batch(&frames, 0, person).expect("it reads");
    let (heard, said) = found.expect("a person posted");
    assert_eq!(heard, "Lisa moved to Busan");
    assert_eq!(said, "Noted.\n\nGot it.");
    let before_activation = batch(&frames, 2, person).expect("it reads");
    assert_eq!(
        before_activation, None,
        "a frame from before the Set is not read"
    );
    let agents_only = batch(&frames[1..], 0, person).expect("it reads");
    assert_eq!(
        agents_only, None,
        "no person posted, so nothing is harvested"
    );
}

#[test]
fn a_fork_is_read_from_past_the_frames_it_inherited() {
    let frames = (1..=7).map(|seq| turn_frame(seq, "words")).collect();
    let mut closed = row(7);
    closed.closed = true;
    let kept = kept(closed, frames, 5);
    let host = seated(&kept);
    settle(&host);
    assert_eq!(
        kept.borrow().read_from,
        [6],
        "the inherited frames are not read again"
    );
    assert_eq!(mark(&host), Some(8));
}

#[test]
fn a_conversation_is_read_once_and_never_past_what_harness_settled() {
    let frames = (1..=5).map(|seq| turn_frame(seq, "words")).collect();
    let kept = kept(row(5), frames, 0);
    let host = seated(&kept);
    settle(&host);
    assert_eq!(mark(&host), None, "nothing settled before it compacts");
    kept.borrow_mut().row.base = 4;
    settle(&host);
    assert_eq!(mark(&host), Some(4), "the compacted frames are read");
    kept.borrow_mut()
        .frames
        .extend((6..=7).map(|seq| turn_frame(seq, "more")));
    kept.borrow_mut().row.frames = 7;
    settle(&host);
    assert_eq!(mark(&host), Some(4), "an early Settled reads nothing new");
    kept.borrow_mut().row.closed = true;
    settle(&host);
    assert_eq!(
        mark(&host),
        Some(8),
        "a closed conversation is read to its end"
    );
    assert_eq!(kept.borrow().read_from, [1, 4]);
    let page = PageRequest {
        after: None,
        limit: None,
    };
    let queued = crate::harvest::queued(&host.query(env()), AGENT, &page).expect("it reads");
    assert!(
        queued.items.is_empty(),
        "no person posted, so nothing is queued"
    );
}

#[test]
fn a_consolidation_with_nothing_due_asks_nothing() {
    let asked = asked_of(&Graph::seed(), &Work::Consolidate, NOW);
    assert_eq!(asked.map(|request| request.prompt), None);
}

#[test]
fn the_reply_a_turn_stream_ends_in_is_its_answer() {
    let reply = Event::Reply(Answered {
        model: "m".into(),
        lane: Lane::of("anthropic", "m"),
        said: vec![Block::Text {
            text: "{\"ok\":true}".into(),
            citations: Vec::new(),
        }],
        stop: Stop::EndTurn,
        usage: Usage::default(),
        prompt: None,
        context: None,
        stop_details: None,
    });
    let opened = Event::End { index: 0 };
    let body = [model_wire::sse(&opened), model_wire::sse(&reply)].concat();
    let response = http::Response {
        status: 200,
        headers: Vec::new(),
        body: body.into_bytes(),
    };
    let answer = crate::asking::read(&response).expect("a reply");
    assert_eq!(answer.text, "{\"ok\":true}");
    let cut = http::Response {
        status: 200,
        headers: Vec::new(),
        body: model_wire::sse(&opened).into_bytes(),
    };
    assert!(crate::asking::read(&cut).is_err());
}

#[test]
fn a_job_asks_the_model_program_preferring_the_account_its_route_pins() {
    let body = BlobId::Sha256([7; 32]);
    let pinned = crate::asking::Route {
        model: "m".into(),
        service: "anthropic".into(),
        target: model_wire::Target::Pinned {
            service: "anthropic".into(),
            account: "first".into(),
        },
    };
    let model::Op::Request {
        provider,
        prefer,
        head,
        body: parts,
        delivery,
        wait,
    } = crate::asking::request(&pinned, body)
    else {
        panic!("a model request");
    };
    assert_eq!(provider, "anthropic");
    assert_eq!(prefer.as_deref(), Some("first"));
    assert_eq!(head.target, model_wire::TURN);
    assert_eq!(parts, vec![body]);
    assert!(matches!(delivery, model::Delivery::Whole));
    assert_eq!(wait, Some(harness::TURN_WAIT));
    let unpinned = crate::asking::Route {
        target: model_wire::Target::Unpinned,
        ..pinned
    };
    let model::Op::Request { prefer, .. } = crate::asking::request(&unpinned, body) else {
        panic!("a model request");
    };
    assert_eq!(prefer, None);
}

#[test]
fn a_conversation_opened_before_activation_is_first_read_from_its_first_frame_since() {
    let frames: Vec<Frame> = (1..=40)
        .filter(|seq| seq % 3 != 0)
        .map(|seq| turn_frame(seq, "words"))
        .collect();
    let mut closed = row(40);
    closed.closed = true;
    let kept = kept(closed, frames, 0);
    let host = seated(&kept);
    ACTIVATED.put(&host.exec(env()), &29);
    settle(&host);
    assert_eq!(
        kept.borrow().read_from,
        [29],
        "no page before activation is read"
    );
    let probes = kept.borrow().probed.len();
    let bound = (40f64).log2().ceil() as usize + 1;
    assert!(
        probes <= bound,
        "{probes} probes, more than the log of the span"
    );
    assert_eq!(mark(&host), Some(41));
}

#[test]
fn a_conversation_opened_since_activation_is_read_from_its_start() {
    let frames = (1..=5).map(|seq| turn_frame(seq, "words")).collect();
    let mut closed = row(5);
    closed.closed = true;
    closed.opened = 30;
    let kept = kept(closed, frames, 0);
    let host = seated(&kept);
    ACTIVATED.put(&host.exec(env()), &29);
    settle(&host);
    assert_eq!(kept.borrow().read_from, [1]);
    assert!(kept.borrow().probed.is_empty(), "nothing to look for");
}

#[test]
fn a_reply_fenced_as_a_code_block_is_read_as_what_it_fences() {
    let fenced = "```json\n{\"distillants\":[],\"episodes\":[]}\n```";
    let reply = Event::Reply(Answered {
        model: "m".into(),
        lane: Lane::of("anthropic", "m"),
        said: vec![Block::Text {
            text: fenced.into(),
            citations: Vec::new(),
        }],
        stop: Stop::EndTurn,
        usage: Usage::default(),
        prompt: None,
        context: None,
        stop_details: None,
    });
    let response = http::Response {
        status: 200,
        headers: Vec::new(),
        body: model_wire::sse(&reply).into_bytes(),
    };
    let answer = crate::asking::read(&response).expect("a reply");
    assert_eq!(answer.text, "{\"distillants\":[],\"episodes\":[]}");
    assert!(harvest::parse_ops(&answer.text).is_ok());
    assert!(
        harvest::parse_ops(fenced).is_err(),
        "the library reads raw JSON only"
    );
}

#[test]
fn a_job_asks_its_agents_provider_and_prefers_only_an_account_that_answered_on_it() {
    let route = |service: &str, account: Option<&str>| harness::Route {
        service: service.into(),
        account: account.map(Into::into),
        summary: None,
        height: 1,
    };
    let on_it = crate::asking::pinned("anthropic", Some(route("anthropic", Some("first"))));
    let model_wire::Target::Pinned { service, account } = on_it else {
        panic!("a route on the provider pins its account");
    };
    assert_eq!((service.as_str(), account.as_str()), ("anthropic", "first"));
    let before_the_pool = Some(route("anthropic.37", Some("first")));
    let unpinned = |picked| {
        let target = crate::asking::pinned("anthropic", picked);
        matches!(target, model_wire::Target::Unpinned)
    };
    assert!(unpinned(before_the_pool));
    assert!(unpinned(Some(route("anthropic", None))));
    assert!(unpinned(None));
}
