//! The action kept at the head and what the frame is told of each session, wait and helper.
use ::task::{Wait, WaitState};
use conversation::frame::Rests;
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
    sessions: Vec<Work>,
    spoke: &'static [u64],
}

impl Default for Stands {
    fn default() -> Self {
        Self {
            status: Status::Active,
            owner: Some(21),
            waits: Vec::new(),
            works: Vec::new(),
            sessions: Vec::new(),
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

pub(super) fn people(cx: &TestAppContext) {
    cx.host().handle::<Asked<identity_role::Contract>>(|query| {
        let users = [(15, "orthory"), (18, "eddy")].map(|(number, name)| {
            identity_role::Known::from(identity_role::Profile {
                number,
                name: name.into(),
                kind: identity_role::Kind::User,
            })
        });
        let agents = AGENTS.map(|(number, name)| agent(number, name));
        let every: Vec<identity_role::Known> = users.into_iter().chain(agents).collect();
        let found = identity_role::mock::found(&every, &query);
        Ok(found.unwrap_or(identity_role::Reply::Account(None)))
    });
}

fn at_work(cx: &TestAppContext, works: Vec<(u64, messaging_trait::Resource)>, sessions: Vec<Work>) {
    let on = works.iter();
    let on = on.map(|(agent, at)| works_at(*agent, *agent, at.clone()));
    let agents = Agents {
        linked: sessions
            .iter()
            .map(|row| (crate::task_link(CHAIN, TASK).unwrap(), row.conversation))
            .collect(),
        works: on.chain(sessions).collect(),
        now: (works.iter())
            .map(|(agent, _)| turned(*agent, 3, "reading files"))
            .collect(),
        ..Agents::default()
    };
    agents_are_at(cx, move || agents.clone());
}

fn opened(stands: Stands, touch: bool) -> TestAppContext {
    let mut cx = hosted(false);
    people(&cx);
    with_standings(&cx);
    at_work(&cx, stands.works.clone(), stands.sessions.clone());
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

fn end(cx: &TestAppContext) -> conversation::frame::AtTheEnd {
    talk_given(cx).at_the_end.expect("work at the end")
}

#[test]
fn an_unread_agent_never_takes_a_row_above_the_conversation() {
    for now in ["", SAID_NOW] {
        let mut cx = opened_with(false, true);
        cx.host().never::<Asked<identity_role::Contract>>();
        cx.host()
            .handle::<Asked<::task::Task>>(move |query| match query {
                Query::Task { task: TASK } => {
                    let mut task = row(TASK, "Payment words", Status::Active, now, 90 * DAY);
                    task.owner = Some(75);
                    Ok(Reply::Task(Some(task)))
                }
                query => answer(query, false),
            });
        route(&mut cx, &TASK.to_string());
        assert!(cx.find("task-turns").is_none());
        assert!(cx.find("task-now").is_none());
        press(&mut cx, "task-summary");
        assert!(cx.find("task-turns").is_none());
        assert_eq!(cx.find("task-now").is_some(), !now.is_empty());
        people(&cx);
        cx.host().answer_held::<Asked<identity_role::Contract>>();
        cx.run_until_parked();
        assert!(cx.find("task-turns").is_none());
        assert_eq!(end(&cx).first.unwrap().agent, 75);
        assert_eq!(cx.interactivity("task-summary").aria.expanded, Some(true));
    }
}

#[test]
fn the_frame_gets_all_the_sessions_and_who_leads_but_no_copy_of_any_turn() {
    for touch in [false, true] {
        let here = |agent| (agent, ::task::resource(TASK));
        let agents = [21, 71, 72, 73, 74, 75];
        let mut cx = opened(
            Stands {
                works: agents.map(here).to_vec(),
                ..Stands::default()
            },
            touch,
        );
        let work = end(&cx);
        assert_eq!(work.conversations, agents);
        assert_eq!(work.first.as_ref().unwrap().agent, 21);
        assert!(cx.find("task-turns").is_none());
        press(&mut cx, "task-summary");
        assert_eq!(end(&cx), work);
        assert!(cx.find("task-turns").is_none());
    }
}

#[test]
fn a_wait_names_the_other_session_only_where_it_may_answer_and_keeps_the_owner_first() {
    let at = |awaited| {
        opened(
            Stands {
                status: Status::Waiting,
                waits: vec![waits_for(CHANGE, awaited)],
                works: vec![(56, the_change())],
                ..Stands::default()
            },
            true,
        )
    };
    for awaited in [None, Some(56)] {
        let cx = at(awaited);
        let work = end(&cx);
        assert_eq!(work.conversations, [56]);
        let first = work.first.unwrap();
        assert_eq!(first.agent, 21);
        let rests = first.rests.unwrap();
        assert_eq!(rests.said, "Waits for reviewer");
        assert_eq!(rests.since, Some(NOW - HOUR));
        assert_eq!(rests.opens.as_deref(), Some(CHANGE));
    }
    let eddys = end(&at(Some(18)));
    assert!(eddys.conversations.is_empty());
    assert_eq!(eddys.first.unwrap().rests.unwrap().said, "Waits for eddy");
}

#[test]
fn who_reviewed_or_wrote_on_an_ended_task_comes_with_where_they_did() {
    let mut cx = opened(
        Stands {
            status: Status::Done,
            works: vec![(66, ::task::resource(TASK))],
            spoke: &[39, 18, 21],
            ..Stands::default()
        },
        false,
    );
    assert!(end(&cx).finished);
    assert!(end(&cx).conversations.is_empty());
    assert!(end(&cx).first.is_none());
    assert_eq!(end(&cx).helped.len(), 1);
    rows_asked(&mut cx, 1, None);
    let helpers = end(&cx).helped;
    assert_eq!(helpers.len(), 2);
    assert_eq!(helpers[0].agent, 56);
    assert_eq!(helpers[0].opens, CHANGE);
    assert_eq!(helpers[1].agent, 39);
    assert!(helpers[1].opens.ends_with("/1700/3"), "{helpers:?}");
}

#[test]
fn a_task_no_one_is_at_says_how_its_owner_stands() {
    let cases = [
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
    assert!(cx.find("task-answer").is_some());
    press(&mut cx, "task-summary");
    assert!(!holds(cx.node("task-summary-body"), "task-answer"));
    press(&mut cx, "task-answer");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [OTHER_TASK]);
}

#[test]
fn what_brings_the_owner_back_is_said_in_place_of_a_rest() {
    for touch in [false, true] {
        let cases = [
            (None, "Stopped", None),
            (
                Some(On::Words("2026-12-31 23:15 UTC".into())),
                "Waiting on 2026-12-31 23:15 UTC",
                None,
            ),
            (Some(On::Account(18)), "Waiting on eddy", None),
            (
                Some(On::Link(AWAITED.into())),
                "Waiting on Forge · programs/change/1902",
                Some(AWAITED),
            ),
        ];
        for (waits_on, said, opens) in cases {
            let row = Work {
                waits_on,
                ..session_for(TASK, 11675, 21)
            };
            let stands = Stands {
                sessions: vec![row],
                ..Stands::default()
            };
            let mut cx = opened(stands, touch);
            press(&mut cx, "task-summary");
            let idle = end(&cx).first.unwrap().rests.unwrap();
            assert_eq!(idle.said, said);
            assert_eq!(idle.since, Some(NOW));
            assert_eq!(idle.opens.as_deref(), opens);
        }
    }
}

fn booked() -> Work {
    Work {
        rests_since: Some(1_798_738_200_000),
        waits_on: Some(On::Words("2026-12-31 17:50 UTC".into())),
        booked_for: abi::open::Later(Some(1_798_739_400_000)),
        ..session_for(TASK, 11675, 21)
    }
}

#[test]
fn the_end_of_a_wait_is_on_the_same_clock_as_its_start() {
    for touch in [false, true] {
        let stands = Stands {
            sessions: vec![booked()],
            ..Stands::default()
        };
        let mut cx = opened(stands, touch);
        press(&mut cx, "task-summary");
        cx.simulate_locale(&["ko-KR"]);
        cx.simulate_offset(540);
        cx.run_until_parked();
        let idle = end(&cx).first.unwrap().rests.unwrap();
        assert_eq!(idle.said, "오전 2:50까지 기다리는 중");
        assert_eq!(idle.since, booked().rests_since);
        assert_eq!(idle.opens, None);
        cx.simulate_offset(375);
        cx.run_until_parked();
        let idle = end(&cx).first.unwrap().rests.unwrap();
        assert_eq!(idle.said, "2027년 1월 1일 오전 12:05까지 기다리는 중");
    }
}

#[test]
fn a_task_wait_comes_before_a_booking_and_one_working_session_rules_out_a_stop() {
    let booked = booked();
    let mut stands = Stands {
        sessions: vec![session_for(TASK, 30, 21), booked],
        ..Stands::default()
    };
    let first = |stands| end(&opened(stands, true)).first.unwrap().rests;
    assert_eq!(first(stands.clone()).unwrap().said, "Waiting until 5:50 PM");
    stands.works.push((56, ::task::resource(TASK)));
    assert!(first(stands.clone()).is_none());
    stands.works.clear();
    stands.status = Status::Waiting;
    stands.waits.push(waits_for(CHANGE, Some(56)));
    let rests = first(stands).unwrap();
    assert_eq!(rests.said, "Waits for reviewer");
    assert_eq!(rests.opens.as_deref(), Some(CHANGE));
    assert!(first(Stands::default()).is_none());
}

#[test]
fn the_owner_has_its_line_before_it_is_known_what_to_say_there() {
    for touch in [false, true] {
        let mut cx = opened(Stands::default(), touch);
        route(&mut cx, "");
        cx.host()
            .handle_or_hold::<Asked<agents_trait::Asked>>(|_| None);
        route(&mut cx, &TASK.to_string());
        let first = end(&cx).first.expect("whose work it is stands in the task");
        assert_eq!(first.agent, 21);
        assert_eq!(first.rests, Some(Rests::default()));
        at_work(&cx, Vec::new(), vec![booked()]);
        cx.host().answer_held::<Asked<agents_trait::Asked>>();
        cx.run_until_parked();
        let rests = end(&cx).first.unwrap().rests.unwrap();
        assert_eq!(rests.said, "Waiting until 5:50 PM");
    }
    let page = messaging_trait::Resource::new("ducktape-industries/pages", "page", "7");
    let on_a_page = Stands {
        sessions: vec![Work {
            is_at_work: false,
            rests_since: Some(NOW),
            ..works_at(11, 21, page)
        }],
        ..Stands::default()
    };
    let first = end(&opened(on_a_page, true)).first.unwrap();
    assert_eq!(first.rests, None, "a page has no standing to wait for");
    let works = Stands {
        works: vec![(21, ::task::resource(TASK))],
        ..Stands::default()
    };
    let first = end(&opened(works, true)).first.unwrap();
    assert_eq!(first.rests, Some(Rests::default()));
}

#[test]
fn a_linked_session_waits_as_its_own_task_does_at_the_foot_and_stops_no_row() {
    for touch in [false, true] {
        let mut cx = hosted(false);
        people(&cx);
        with_standings(&cx);
        agents_are_at(&cx, || Agents {
            linked: vec![(crate::task_link(CHAIN, 1111).unwrap(), 11956)],
            works: vec![session_for(3302, 11956, 21)],
            ..Agents::default()
        });
        cx.open::<Tasks>();
        in_session(&mut cx, touch);
        let waiting = "Waiting on Forge · programs/change/1902";
        has(&cx, &["Op cards", SAID_NOW]);
        lacks(&cx, &["Stopped"]);
        press(&mut cx, "task-1111");
        let idle = end(&cx).first.unwrap().rests.unwrap();
        assert_eq!(idle.said, waiting);
        assert_eq!(idle.since, Some(NOW - HOUR));
        assert_eq!(idle.opens.as_deref(), Some(AWAITED));
    }
}
