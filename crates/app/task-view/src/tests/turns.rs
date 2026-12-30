//! Whose turn it is, at the head of an opened task: the owner and whoever is at it or at what it waits
//! for, each with what they do, those past the first few behind one line, who helped before, and what
//! is left once it is over.
use ::task::{Wait, WaitState};
use view::prelude::Role;

use super::*;

const TASK: u32 = 1700;
const OTHER_TASK: &str = "duck://example-0a1b2c3d/@ducktape-industries/task/1624";
const OF_THE_TASK: &str = "duck://example-0a1b2c3d/@ducktape-industries/task/1700/9";
const AGENTS: [(u64, &str); 9] = [
    (21, "tech"),
    (39, "chiikawa"),
    (56, "reviewer"),
    (66, "grace"),
    (71, "one"),
    (72, "two"),
    (73, "three"),
    (74, "four"),
    (75, "five"),
];

/// A task, what it waits for, which agents are at work on what, and who wrote in its conversation.
#[derive(Clone)]
struct Stands {
    status: Status,
    owner: Option<u64>,
    waits: Vec<Wait>,
    works: Vec<(u64, messaging_trait::Resource)>,
    spoke: &'static [u64],
}

impl Default for Stands {
    fn default() -> Self {
        Self {
            status: Status::Active,
            owner: Some(21),
            waits: Vec::new(),
            works: Vec::new(),
            spoke: &[],
        }
    }
}

fn waits_for(link: &str, awaited: Option<u64>) -> Wait {
    Wait {
        link: link.into(),
        awaited,
        state: WaitState::Waiting,
        at: at(21, NOW - HOUR),
    }
}

fn the_change() -> messaging_trait::Resource {
    messaging_trait::Resource::new(forge::PROGRAM, "change", "programs/1490")
}

fn people(cx: &TestAppContext) {
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        let users = [(15, "orthory"), (18, "eddy")].map(|(number, name)| {
            identity::Face::from(identity::Profile {
                number,
                name: name.into(),
                kind: identity::Kind::User,
            })
        });
        let agents = AGENTS.map(|(number, name)| agent(number, name));
        let every: Vec<identity::Face> = users.into_iter().chain(agents).collect();
        let found = identity::mock::found(&every, &query);
        Ok(found.unwrap_or(identity::Reply::Account(None)))
    });
}

fn at_work(cx: &TestAppContext, works: Vec<(u64, messaging_trait::Resource)>) {
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| match query {
            agents_trait::Query::Works { .. } => {
                let works = works.iter();
                let works = works.map(|(agent, at)| works_at(*agent, *agent, at.clone()));
                Ok(agents_trait::Reply::Works(agents_trait::PageRows {
                    items: works.map(|work| Open::of(&work)).collect(),
                    next: None,
                }))
            }
            agents_trait::Query::Unanswered { .. } => {
                Ok(agents_trait::Reply::Unanswered(Vec::new()))
            }
            agents_trait::Query::Turns { conversations } => {
                let turns = conversations.iter().map(|at| agents_trait::TurnNow {
                    conversation: *at,
                    tools: 3,
                    latest: "reading files".into(),
                    kind: None,
                    icon: Default::default(),
                    is_on_its_way: Default::default(),
                    computer: Default::default(),
                });
                Ok(agents_trait::Reply::Turns(turns.map(Into::into).collect()))
            }
            agents_trait::Query::Standing { .. } => {
                Ok(agents_trait::Reply::Standing(agents_trait::PageRows {
                    items: Vec::new(),
                    next: None,
                }))
            }
            other => panic!("unexpected question of agents: {other:?}"),
        });
}

fn opened(stands: Stands, touch: bool) -> TestAppContext {
    let mut cx = hosted(false);
    people(&cx);
    at_work(&cx, stands.works.clone());
    let spoke = stands.spoke;
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(move |query| match query {
            messaging_trait::Query::Speakers { .. } => Ok(speakers(spoke)),
            query => talk(query),
        });
    cx.host()
        .handle::<Asked<resource_trait::Asked>>(|query| match query {
            resource_trait::Query::Describe {
                what: Of::Object { id, .. },
            } if id == the_change().id => Ok(resource_trait::Reply::Described(Some(Described {
                at: Address::of(the_change()),
                seq: None,
                label: Some(Label {
                    title: "Op cards".into(),
                    path: forge::change_path("programs", 1490),
                }),
            }))),
            query => described(query),
        });
    cx.host()
        .handle::<Asked<::task::Task>>(move |query| match query {
            Query::Task { task: TASK } => {
                let mut task = row(TASK, "Payment words", stands.status, "", 90 * DAY);
                task.owner = stands.owner;
                Ok(Reply::Task(Some(task)))
            }
            Query::Waits { .. } => {
                let waits = stands.waits.iter().map(|wait| (TASK, wait.clone()));
                Ok(Reply::Waits(page(waits.collect())))
            }
            Query::NewestSteps { task: TASK, .. } => {
                Ok(Reply::Steps(page(vec![step(3, reviewed(), 56, 92 * DAY)])))
            }
            query => answer(query, false),
        });
    cx.open::<Tasks>();
    in_session(&mut cx, touch);
    let (width, height) = match touch {
        true => (390., 844.),
        false => (1600., 900.),
    };
    cx.simulate_resize(width, height);
    route(&mut cx, &TASK.to_string());
    assert!(shows_task(&cx));
    cx
}

fn heard(cx: &TestAppContext, account: u64) -> Option<String> {
    let turn = cx.find(&format!("turn-{account}"))?.interactivity()?;
    turn.aria.label.as_ref().map(|label| label.to_string())
}

#[test]
fn everyone_at_a_task_stands_at_its_head_with_what_they_do_its_owner_first() {
    for touch in [false, true] {
        let here = ::task::resource(TASK);
        let cx = opened(
            Stands {
                works: vec![(66, here.clone()), (21, here)],
                ..Stands::default()
            },
            touch,
        );
        reads_in_order(&cx, &["Payment words", "tech", "reading files", "grace"]);
        assert_eq!(heard(&cx, 21).as_deref(), Some("tech. reading files"));
        assert_eq!(heard(&cx, 66).as_deref(), Some("grace. reading files"));
        assert!(cx.find("task-others-at-work").is_none());
    }
}

#[test]
fn an_owner_waiting_on_a_review_stands_after_the_reviewer_at_it() {
    let mut cx = opened(
        Stands {
            status: Status::Waiting,
            waits: vec![waits_for(CHANGE, Some(56))],
            works: vec![(56, the_change())],
            ..Stands::default()
        },
        false,
    );
    reads_in_order(
        &cx,
        &[
            "reviewer",
            "Reviewing programs #1490",
            "tech",
            "Waits for reviewer",
        ],
    );
    press(&mut cx, "turn-21");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [CHANGE]);
}

#[test]
fn whoever_is_where_a_wait_is_answered_counts_only_where_it_may_be_them_it_waits_for() {
    let at_the_other = |awaited| {
        opened(
            Stands {
                status: Status::Waiting,
                waits: vec![waits_for(OTHER_TASK, awaited)],
                works: vec![(66, ::task::resource(1624))],
                ..Stands::default()
            },
            false,
        )
    };
    let anyones = at_the_other(None);
    has(
        &anyones,
        &["grace", "Working on another task", "Waits for grace"],
    );
    let eddys = at_the_other(Some(18));
    has(&eddys, &["Waits for eddy"]);
    lacks(&eddys, &["grace"]);
}

#[test]
fn past_two_beside_the_owner_the_others_at_work_are_one_line_that_opens_onto_each() {
    let here = |agent| (agent, ::task::resource(TASK));
    let mut cx = opened(
        Stands {
            works: [21, 71, 72, 73, 74, 75].map(here).to_vec(),
            ..Stands::default()
        },
        true,
    );
    has(&cx, &["tech", "one", "two", "3 more at work"]);
    lacks(&cx, &["three", "four", "five"]);
    press(&mut cx, "task-others-at-work");
    has(&cx, &["three", "four", "five"]);
    press(&mut cx, "task-others-at-work");
    lacks(&cx, &["three", "four", "five"]);
}

#[test]
fn agents_who_wrote_in_it_or_reviewed_for_it_and_are_not_at_it_helped_earlier() {
    let mut cx = opened(
        Stands {
            works: vec![(66, ::task::resource(TASK))],
            spoke: &[66, 39, 18, 21],
            ..Stands::default()
        },
        false,
    );
    has(&cx, &["chiikawa helped earlier"]);
    rows_asked(&mut cx, 1, None);
    has(&cx, &["chiikawa and reviewer helped earlier"]);
}

#[test]
fn a_task_no_one_is_at_says_how_its_owner_stands() {
    let cases = [
        (Status::Active, Some(21), "tech", "Resting"),
        (Status::Active, Some(15), "orthory", "Under way"),
        (Status::Todo, None, "No one yet", "Not started"),
        (Status::Cancelled, Some(21), "tech", "Cancelled"),
    ];
    for (status, owner, who, said) in cases {
        let stands = Stands {
            status,
            owner,
            ..Stands::default()
        };
        let cx = opened(stands, true);
        reads_in_order(&cx, &[who, said]);
    }
}

#[test]
fn a_task_that_is_over_says_when_and_is_opened_again_whoever_is_still_at_it() {
    let mut cx = opened(
        Stands {
            status: Status::Done,
            works: vec![(21, ::task::resource(TASK))],
            ..Stands::default()
        },
        true,
    );
    reads_in_order(&cx, &["tech", "Done", "9 days ago"]);
    lacks(&cx, &["reading files", "Open again"]);
    seat_as(&mut cx, 15);
    has(&cx, &["Open again"]);
}

#[test]
fn a_question_asked_in_the_task_is_answered_in_the_field_under_its_flow() {
    let stands = |link| Stands {
        status: Status::Waiting,
        waits: vec![waits_for(link, Some(18))],
        ..Stands::default()
    };
    for (link, answered_here) in [(OF_THE_TASK, true), (OTHER_TASK, false)] {
        let mut cx = opened(stands(link), true);
        seat_as(&mut cx, 18);
        has(&cx, &["Waits for your answer"]);
        assert!(embeds_the_talk(&cx));
        assert_eq!(cx.find("task-answer").is_none(), answered_here, "{link}");
        let role = match answered_here {
            true => Role::Group,
            false => Role::Link,
        };
        assert_eq!(cx.interactivity("turn-21").role, Some(role));
    }
    let of_the_task = stands(OF_THE_TASK).waits;
    let both = Stands {
        waits: [of_the_task, stands(OTHER_TASK).waits].concat(),
        ..stands(OF_THE_TASK)
    };
    let mut cx = opened(both, true);
    seat_as(&mut cx, 18);
    press(&mut cx, "task-answer");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [OTHER_TASK]);
}
