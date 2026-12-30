//! The task view against a fake host: what every test of it stands on. `list`, `lines` and `waits` drive
//! the list, `opened`, `head`, `turns`, `stages` and `long` the opened task, `making` and `two_writers`
//! what a person writes, `changes` what is sent until it shows, `answers` what a press is answered
//! with, `answering` a question answered on its card, `parts` what moves alone, `narrow`, `unseen` and
//! `korean` who reads it otherwise.
use ::task::{
    BriefRow, Happened, PageRequest, PageResponse, Query, Reply, Stamp, Status, Step, TaskRow, What,
};
use abi::open::Open;
use agents_trait::Which;
use conversation::frame::{Given, ROWS, Rows, RowsAsk};
use resource_trait::{Address, Described, Label, Resource, What as Of};
use store::said::Line;
use store::standings::On;
use view::methods::{
    ChainHeads, FrameAnswer, FrameAnswering, Head, HostRoute, HostSession, HostShowing, HostTitle,
    LinkPlace, NodeStatus, Session,
};
use view::prelude::{Error, Query as Asked};
use view::testing::TestAppContext;
use view::wire::Node;

use super::*;

mod answering;
mod answers;
mod carded;
mod changes;
mod head;
mod korean;
mod lines;
mod list;
mod long;
mod making;
mod narrow;
mod open_until;
mod opened;
mod parts;
mod seen;
mod stages;
mod turns;
mod two_writers;
mod unseen;
mod waits;

const DAY: u64 = 86_400_000;
const HOUR: u64 = 3_600_000;
const NOW: u64 = 100 * DAY;
const CHAIN: &str = "example-0a1b2c3d";
const CHANGE: &str = "duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/1490";
const CHANGED: &str = "duck://example-0a1b2c3d/forge/programs/change/1669";
const PAGE_LINK: &str = "duck://example-0a1b2c3d/@ducktape-industries/pages/1796200001";
/// What keeps what is said here, whichever program that is on a network.
const TALKS: &str = "ducktape-industries/conversations";
const AWAITED: &str = "duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/1902";
const ASKED_IN: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/room-1/7";
const ASKED_FOR: &str = "Cards for every op, so that I can read what one does.";
const SAID_NOW: &str = "reading the schema";
const LONG_TASK: u32 = 1188;
const LONG_LINKS: usize = 40;
const TITLES: [&str; 13] = [
    "Op cards",
    "Op cards, as eddy reads it",
    "Op cards, on every screen",
    "halo light proof",
    "Design boards",
    "new task",
    "Board cleanup",
    "Sessions",
    "Payment words",
    "File preview",
    "Role names",
    "Old roles",
    "Old notices",
];

fn at(by: u64, time: u64) -> Stamp {
    Stamp {
        by,
        height: time / 1000,
        time,
    }
}

fn row(id: u32, title: &str, status: Status, now: &str, opened: u64) -> TaskRow {
    let finished = matches!(status, Status::Done).then(|| at(21, opened + DAY));
    TaskRow {
        id,
        title: title.into(),
        status,
        owner: Some(21),
        requester: Some(15),
        now: now.into(),
        created: at(17, opened),
        updated: at(21, NOW - 3_600_000),
        finished,
        steps: 3,
    }
}

fn step(seq: u32, what: What, by: u64, time: u64) -> Step {
    Step {
        task: 1111,
        seq,
        at: at(by, time),
        what,
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 140,
        items,
        next: None,
    }
}

fn path(program: &str, tail: &[String]) -> String {
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(program, &tail).expect("a resource has a path")
}

fn announced(link: Option<&str>, address: String, kind: &str, event: Vec<u8>) -> What {
    What::Happened {
        link: link.map(str::to_owned),
        happened: Happened::Announced {
            text: format!("{kind} at {address}"),
            address,
            kind: kind.into(),
            settles: true,
            asks: false,
            event,
        },
    }
}

fn forged(kind: &str, tail: &[String], event: &forge::Watched) -> What {
    let event = conversation::frame::encode(event);
    announced(Some(CHANGE), path(forge::PROGRAM, tail), kind, event)
}

fn reviewed() -> What {
    let review = forge::Watched::Reviewed {
        repo: "programs".into(),
        n: 1490,
        id: 4,
        verdict: forge::Verdict::Approve,
        by: messaging_trait::Principal::Account(56),
    };
    forged("reviewed", &forge::change_path("programs", 1490), &review)
}

fn listed() -> Vec<TaskRow> {
    vec![
        row(1112, "halo light proof", Status::Todo, "", 98 * DAY),
        row(1111, "Op cards", Status::Active, SAID_NOW, 90 * DAY),
        row(1105, "Design boards", Status::Done, "", 60 * DAY),
    ]
}

fn in_status(rows: Vec<TaskRow>, status: Status) -> Reply {
    let rows = rows.into_iter().filter(|row| row.status == status);
    Reply::Tasks(page(rows.collect()))
}

fn counted(empty: bool) -> Reply {
    let counts = [
        (Status::Todo, 1),
        (Status::Active, 1),
        (Status::Waiting, 0),
        (Status::Done, 1180),
        (Status::Cancelled, 41),
    ];
    let counts = counts.map(|(status, count)| (status, if empty { 0 } else { count }));
    Reply::Counts(counts.to_vec())
}

fn answer(query: Query, empty: bool) -> Result<Reply, Error> {
    match query {
        Query::NewestInStatus { .. } if empty => Ok(Reply::Tasks(page(Vec::new()))),
        Query::NewestInStatus { status, .. } => Ok(in_status(listed(), status)),
        Query::Counts => Ok(counted(empty)),
        Query::AwaitedBy { .. } => Ok(Reply::Tasks(page(Vec::new()))),
        Query::Recommendations { .. } => Ok(Reply::Recommendations(page(Vec::new()))),
        Query::KeptOpen { .. } => Ok(Reply::KeptOpen(page(Vec::new()))),
        Query::Holds { .. } => Ok(Reply::Holds(page(Vec::new()))),
        Query::Numbered { tasks, .. } => {
            let rows = listed().into_iter().filter(|row| tasks.contains(&row.id));
            Ok(Reply::Tasks(page(rows.collect())))
        }
        Query::Task { task: 1111 } => Ok(Reply::Task(Some(row(
            1111,
            "Op cards",
            Status::Active,
            SAID_NOW,
            90 * DAY,
        )))),
        Query::Task { task: LONG_TASK } => Ok(Reply::Task(Some(row(
            LONG_TASK,
            "Many links",
            Status::Active,
            "",
            90 * DAY,
        )))),
        Query::Task { .. } => Ok(Reply::Task(None)),
        Query::KindedLinks { task: 1111, .. } => Ok(Reply::KindedLinks(page(vec![
            (ASKED_IN.into(), None),
            (PAGE_LINK.into(), Some("Specification".into())),
            (CHANGE.into(), None),
            (CHANGED.into(), Some("Related change".into())),
        ]))),
        Query::KindedLinks {
            task: LONG_TASK, ..
        } => Ok(Reply::KindedLinks(page(
            (0..LONG_LINKS)
                .map(|n| (format!("{CHANGE}{n}"), None))
                .collect(),
        ))),
        Query::KindedLinks { .. } => Ok(Reply::KindedLinks(page(Vec::new()))),
        Query::Brief { task: 1111 } => Ok(Reply::Brief(Some(BriefRow {
            text: "Ops read as cards".into(),
            at: at(15, 90 * DAY),
        }))),
        Query::Brief { .. } => Ok(Reply::Brief(None)),
        Query::Stages { .. } => Ok(Reply::Stages(None)),
        Query::Participants { .. } => Ok(Reply::Accounts(page(vec![15, 17, 21]))),
        Query::FinishedBetween { from, .. } => {
            let finished = [(1105, Status::Done, NOW - 3 * HOUR)];
            let finished = finished.into_iter().filter(|(.., time)| *time >= from);
            Ok(Reply::FinishedAt(page(finished.collect())))
        }
        Query::Search { text, .. } => {
            let holds = |row: &TaskRow| row.id.to_string() == text || row.title.contains(&text);
            let found = listed().into_iter().filter(holds);
            Ok(Reply::Tasks(page(found.collect())))
        }
        Query::LinkStamps { task: 1111, .. } => Ok(Reply::LinkStamps(page(vec![
            (ASKED_IN.into(), Some(at(17, 90 * DAY))),
            (PAGE_LINK.into(), Some(at(21, 91 * DAY))),
        ]))),
        Query::LinkStamps { .. } => Ok(Reply::LinkStamps(page(Vec::new()))),
        Query::LinkSaid(asked) => {
            let at_1111 = asked.path == ["1111"];
            let said = at_1111.then(|| said_at(1, SAID_NOW, 91 * DAY));
            Ok(Reply::LinkSaid(page(said.into_iter().collect())))
        }
        Query::NewestSteps {
            task: 1111,
            page: PageRequest { after: None, .. },
        } => Ok(Reply::Steps(PageResponse {
            height: 140,
            items: vec![
                step(8, said(11, Some(9)), 17, 93 * DAY),
                step(
                    7,
                    What::Note("Cards read their schema".into()),
                    21,
                    92 * DAY,
                ),
                step(
                    6,
                    checked(forge::CheckState::Failed, "tests.toml#crates"),
                    37,
                    92 * DAY,
                ),
                step(
                    5,
                    checked(forge::CheckState::Passed, "interfaces.toml#schema"),
                    37,
                    92 * DAY,
                ),
                step(4, said(9, None), 15, 92 * DAY),
                step(3, reviewed(), 56, 92 * DAY),
            ],
            next: Some(vec![3]),
        })),
        Query::NewestSteps { task: 1111, .. } => Ok(Reply::Steps(page(vec![
            step(2, What::Status(Status::Active), 21, 91 * DAY),
            step(1, What::Now(SAID_NOW.into()), 21, 91 * DAY),
            step(0, What::Opened("Op cards".into()), 17, 90 * DAY),
        ]))),
        Query::NewestSteps { .. } => Ok(Reply::Steps(page(Vec::new()))),
        other => panic!("unexpected task query: {other:?}"),
    }
}

fn said_at(seq: u64, words: &str, time: u64) -> Open<Line> {
    Open::of(&Line {
        seq,
        by: 21,
        time,
        text: words.into(),
    })
}

fn checked(state: forge::CheckState, context: &str) -> What {
    let status = forge::Watched::Status {
        repo: "programs".into(),
        commit: "dd75c25e1f04".into(),
        status: forge::CommitStatus {
            reporter: messaging_trait::Principal::Account(37),
            context: context.into(),
            state,
            url: None,
            height: 1,
        },
    };
    let tail = forge::check_path("programs", "dd75c25e1f04", context);
    forged("checked", &tail, &status)
}

fn said(seq: u64, thread: Option<u64>) -> What {
    let posted = messaging_trait::Posted {
        resource: ::task::resource(1111),
        seq,
        message_id: "m".into(),
        author: messaging_trait::Principal::Account(17),
        thread,
        mentions: Vec::new(),
        notice: false,
    };
    let room = messaging_trait::Address::of(::task::resource(1111));
    let tail = messaging_trait::link::path(&room, thread);
    let address = path(TALKS, &tail);
    let event = conversation::frame::encode(&posted);
    announced(None, address, messaging_trait::POSTED_KIND, event)
}

fn agent(number: u64, name: &str) -> identity::Face {
    identity::Face::from(identity::Profile {
        number,
        name: name.into(),
        kind: identity::Kind::Program {
            manager: 15,
            category: identity::Category::Agent,
            standing: identity::Standing::Active,
            script: Some(identity::Script {
                calls: agents_trait::NAME.into(),
                config: format!("/home/{name}/agent.toml"),
            }),
        },
    })
}

const PEOPLE: [(u64, &str); 5] = [
    (15, "orthory"),
    (17, "chief"),
    (18, "eddy"),
    (21, "tech"),
    (56, "reviewer"),
];

fn named(cx: &TestAppContext) {
    pictured(cx, None);
}

fn pictured(cx: &TestAppContext, avatar: Option<abi::BlobId>) {
    wearing(cx, avatar, &[]);
}

fn wearing(cx: &TestAppContext, avatar: Option<abi::BlobId>, looks: &[identity::Shown]) {
    let looks: Vec<_> = looks.iter().map(abi::open::Open::of).collect();
    cx.host().handle::<Asked<identity::Identity>>(move |query| {
        let faces = PEOPLE.map(|(number, name)| identity::Face {
            avatar,
            looks: abi::open::Later(looks.clone()),
            ..identity::Face::from(identity::Profile {
                number,
                name: name.into(),
                kind: identity::Kind::User,
            })
        });
        let found = identity::mock::found(&faces, &query);
        Ok(found.unwrap_or(identity::Reply::Account(None)))
    });
}

fn hosted(empty: bool) -> TestAppContext {
    let cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| answer(query, empty));
    answer_the_host(&cx);
    told_by_forge(&cx);
    sessions_of_1111(&cx);
    talked_in(&cx);
    cx
}

fn session(conversation: u64, agent: u64) -> agents_trait::Standing {
    agents_trait::Standing {
        conversation,
        agent,
        is_at_work: false,
        moved: Some(NOW),
        waits_on: None,
        model: None,
    }
}

fn at_1111() -> agents_trait::Work {
    works_at(41, 21, ::task::resource(1111))
}

fn works_at(
    conversation: u64,
    agent: u64,
    resource: messaging_trait::Resource,
) -> agents_trait::Work {
    agents_trait::Work {
        conversation,
        agent,
        at: Some(agents_trait::Stood {
            at: messaging_trait::Address::of(resource),
            is_a_room: false,
        }),
        topic: None,
        asked: None,
    }
}

fn sessions_of_1111(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(|query| match query {
            agents_trait::Query::Standing { of, .. } => {
                let here = messaging_trait::Address::in_thread(::task::resource(1111), None);
                let working = agents_trait::Standing {
                    is_at_work: true,
                    ..session(41, 21)
                };
                let waiting = agents_trait::Standing {
                    waits_on: Some(On::Link(AWAITED.to_owned())),
                    ..session(42, 56)
                };
                let resting = agents_trait::Standing {
                    waits_on: Some(On::Account(18)),
                    ..session(43, 17)
                };
                let items = match of == Which::At(here) {
                    true => vec![working, waiting, resting],
                    false => Vec::new(),
                };
                Ok(agents_trait::Reply::Standing(agents_trait::PageRows {
                    items: items.iter().map(Open::of).collect(),
                    next: None,
                }))
            }
            agents_trait::Query::Works { .. } => {
                Ok(agents_trait::Reply::Works(agents_trait::PageRows {
                    items: vec![Open::of(&at_1111())],
                    next: None,
                }))
            }
            agents_trait::Query::Unanswered { .. } => {
                Ok(agents_trait::Reply::Unanswered(Vec::new()))
            }
            agents_trait::Query::Turns { conversations } => Ok(agents_trait::Reply::Turns(
                (conversations.contains(&41))
                    .then(|| agents_trait::TurnNow {
                        conversation: 41,
                        tools: 3,
                        latest: "committing code".into(),
                        kind: None,
                        icon: Default::default(),
                        is_on_its_way: Default::default(),
                        computer: Default::default(),
                    })
                    .map(Into::into)
                    .into_iter()
                    .collect(),
            )),
            other => panic!("unexpected question of agents: {other:?}"),
        });
}

fn message(seq: u64) -> messaging_trait::Message {
    use messaging_trait::{Block, Message, Notice, Principal};
    let notice = || Notice {
        kind: "task".into(),
        group: "status".into(),
        subject: String::new(),
        link: None,
        status: messaging_trait::message::Status::Note,
        detail: "marked done".into(),
        concerns: Vec::new(),
    };
    let (by, said) = match seq {
        7 => (15, ASKED_FOR),
        _ => (17, "What does the card say?"),
    };
    Message {
        seq,
        time: 90 * DAY - HOUR,
        blocks: match seq {
            621 | 622 => vec![Block::Notice(notice())],
            _ => vec![Block::paragraph(said)],
        },
        replies: u64::from(seq == 622),
        ..Message::by(Principal::Account(by))
    }
}

fn talk(query: messaging_trait::Query) -> Result<messaging_trait::Reply, Error> {
    use messaging_trait::{Query, Reply};
    Ok(match query {
        Query::Messages {
            around: Some(seq), ..
        } => Reply::Messages(spoken(vec![message(seq)])),
        Query::Speakers { .. } => speakers(&[]),
        other => panic!("unexpected question of what was said: {other:?}"),
    })
}

/// What the programs of the things a task names say of them: the room it was asked in, and the
/// message there.
fn described(query: resource_trait::Query) -> Result<resource_trait::Reply, Error> {
    let resource_trait::Query::Describe { what } = query else {
        panic!("unexpected question of a thing's program: {query:?}");
    };
    let named = match what {
        Of::Object { kind, id, .. } => {
            let at = Address::of(Resource::new("", &kind, &id));
            Some((at, None, Some(called("Op cards", id))))
        }
        Of::Link { tail } if tail == ["room-1", "7"] => {
            let room = Resource::new("ducktape-industries/chat", "room", "room-1");
            Some((Address::of(room), Some(7), None))
        }
        Of::Link { tail } => {
            let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
            messaging_trait::link::of(&tail).map(|(at, seq)| (at, seq, None))
        }
    };
    let described = named.map(|(at, seq, label)| Described { at, seq, label });
    Ok(resource_trait::Reply::Described(described))
}

fn called(title: &str, id: String) -> Label {
    Label {
        title: title.into(),
        path: vec![id],
    }
}

fn spoken<T>(items: Vec<T>) -> messaging_trait::PageResponse<T> {
    messaging_trait::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn speakers(newest_first: &[u64]) -> messaging_trait::Reply {
    let by_first = newest_first.iter().rev().zip(1..);
    let speakers = by_first.map(|(account, first)| messaging_trait::Speaker {
        who: messaging_trait::Principal::Account(*account),
        first,
    });
    messaging_trait::Reply::Speakers(messaging_trait::PageRows {
        items: speakers.collect(),
        next: None,
    })
}

fn talked_in(cx: &TestAppContext) {
    cx.host().handle::<Asked<messaging_trait::Asked>>(talk);
    cx.host().fills(messaging_trait::NAME, Some(TALKS));
    cx.host().handle::<Asked<resource_trait::Asked>>(described);
}

fn told_by_forge(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<forge::Forge>>(|query| match query {
            forge::Query::Review {
                repo,
                n: 1490,
                id: 4,
            } if repo == "programs" => Ok(forge::Reply::Review {
                height: 140,
                review: forge::Review {
                    id: 4,
                    author: forge::Principal::Account(56),
                    height: 92,
                    time: 92 * DAY,
                    draft: forge::ReviewDraft {
                        commit_oid: "dd75c25e1f04".into(),
                        base_oid: None,
                        verdict: forge::Verdict::Approve,
                        body: "Cards read the schema the program declares.\nNo copy of it is kept."
                            .into(),
                        comments: Vec::new(),
                    },
                },
            }),
            other => panic!("unexpected forge query: {other:?}"),
        });
}

fn opened_with(empty: bool, touch: bool) -> TestAppContext {
    let mut cx = hosted(empty);
    cx.open::<Tasks>();
    in_session(&mut cx, touch);
    cx
}

fn in_session(cx: &mut TestAppContext, touch: bool) {
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    head_at(cx, NOW);
    cx.simulate_touch(touch);
    cx.run_until_parked();
}

fn head_at(cx: &mut TestAppContext, time: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        time,
        ..Head::default()
    });
    cx.run_until_parked();
}

fn answer_the_host(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<programs_contract::Contract>>(|query| match query {
            programs_contract::Query::Program(_) => Ok(programs_contract::Reply::Program {
                height: 1,
                entry: None,
            }),
            programs_contract::Query::Renames(_) => {
                Ok(programs_contract::Reply::Renames(Vec::new()))
            }
            programs_contract::Query::Views { .. } => Ok(view::testing::no_view_alone()),
            other => panic!("unexpected programs query: {other:?}"),
        });
    cx.host().handle::<FrameAnswer>(|_| Ok(()));
    let status = NodeStatus {
        block_time_ms: 1_000,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, NOW);
}

fn routed(touch: bool, route: &str) -> TestAppContext {
    let mut cx = opened_with(false, touch);
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn route(cx: &mut TestAppContext, to: &str) {
    cx.host().stream::<HostRoute>().send(to.into());
    cx.run_until_parked();
}

fn details(cx: &mut TestAppContext) {
    press(cx, "task-details-open");
}

fn seat_as(cx: &mut TestAppContext, account: u64) {
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "example#0a1b2c3d".into(),
        account: Some(account),
        ..Session::default()
    });
    cx.run_until_parked();
}

fn embeds_the_talk(cx: &TestAppContext) -> bool {
    cx.find("task-talk-frame").is_some()
}

fn last_step(cx: &TestAppContext) -> Option<view::methods::Navigation> {
    cx.host().requests::<view::methods::HostNavigate>().pop()
}

fn reads_of(cx: &TestAppContext, read: impl Fn(&Query) -> bool) -> usize {
    let asked = cx.host().requests::<Asked<::task::Task>>();
    asked.iter().filter(|query| read(query)).count()
}

fn status_reads(cx: &TestAppContext, word: Status) -> usize {
    reads_of(
        cx,
        |query| matches!(query, Query::NewestInStatus { status, .. } if *status == word),
    )
}

fn listed_rows(cx: &TestAppContext) -> Vec<String> {
    (cx.texts().into_iter())
        .filter(|text| TITLES.contains(&text.as_str()))
        .collect()
}

fn has(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn reads_in_order(cx: &TestAppContext, texts: &[&str]) {
    let shown = cx.texts();
    let place = |text: &&str| shown.iter().position(|said| said == text);
    let places: Vec<Option<usize>> = texts.iter().map(place).collect();
    assert!(places.iter().all(Option::is_some), "{shown:?}");
    assert!(places.is_sorted(), "{shown:?}");
}

fn lacks(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(!cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn talk_given(cx: &TestAppContext) -> Given {
    let view::wire::Node::Embed {
        given, body: true, ..
    } = cx.node("task-talk-frame")
    else {
        panic!("the conversation is no embed");
    };
    conversation::frame::decode::<Given>(given).expect("the conversation is handed a given")
}

fn answered(cx: &TestAppContext, ask: u64) -> Vec<u8> {
    let answers = cx.host().requests::<FrameAnswer>();
    let found = answers.into_iter().find(|answer| answer.ask == ask);
    let FrameAnswering { body, .. } = found.unwrap_or_else(|| panic!("ask {ask} unanswered"));
    body
}

fn ask_for_rows(cx: &mut TestAppContext, ask: u64, asked: &RowsAsk) {
    let body = conversation::frame::encode(asked);
    cx.simulate_frame_ask("task-talk-frame", Some(ask), ROWS, body);
    cx.run_until_parked();
}

fn rows_answered(cx: &mut TestAppContext, ask: u64, asked: RowsAsk) -> Rows {
    ask_for_rows(cx, ask, &asked);
    conversation::frame::decode::<Rows>(&answered(cx, ask)).expect("rows decode")
}

fn rows_asked(cx: &mut TestAppContext, ask: u64, after: Option<Vec<u8>>) -> Rows {
    let asked = RowsAsk {
        since: None,
        after,
        limit: 20,
    };
    rows_answered(cx, ask, asked)
}

fn holds(node: &Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

fn talk_link(cx: &TestAppContext) -> String {
    let view::wire::Node::Embed { link, .. } = cx.node("task-talk-frame") else {
        panic!("the conversation is no embed");
    };
    link.clone()
}

fn shows_task(cx: &TestAppContext) -> bool {
    cx.find("task-title").is_some()
}

/// What the last frame drew anew, by id; an entity has none.
fn parts_drawn(cx: &mut TestAppContext) -> Vec<String> {
    let mut lowered = cx.memos_lowered();
    lowered.retain(|part| !part.starts_with("entity "));
    lowered
}
