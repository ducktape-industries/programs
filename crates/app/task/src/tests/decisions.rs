//! The old clients still decode. Nobody can answer an old question or open one beside a decision.
use super::*;

pub(super) fn asking(link: &str) -> (MockHost, TaskId) {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MESSAGE);
    await_on(&host, id, link, Some(ORTHORY)).unwrap();
    (host, id)
}

pub(super) fn waiting_on(host: &MockHost, account: u64) -> Vec<notifier_trait::PanelRow> {
    let of = notifier_trait::PanelsFor { account, rows: 20 };
    let env = asked_by_the_seat(env());
    let Reply::Asks(rows) = Task::query(&host.query(env), Query::Asks(of)).unwrap() else {
        panic!("Asks answers rows");
    };
    rows.iter().map(|row| row.read().unwrap()).collect()
}

const OWN: &str = "duck://net-725bcad1/@ducktape-industries/task/1104";
const SEAT: &str = "o/requests";
const REQUEST: &str = "duck://net-725bcad1/@o/requests/43";

fn with_requests(host: &MockHost, op: Op) -> Result<(), Error> {
    let mut env = env().signed(b"key-21".to_vec(), Some(TECH));
    env.roles = MockHost::roles_and(env.roles, abi::role::APPROVALS, SEAT);
    host.attempt(|| Task::execute(&host.exec(env), op))
}

#[test]
fn ask_at_the_role_and_await_only_its_link() {
    let (host, task) = asking(CHANGE);
    let own = format!("{OWN}/4");
    let other = format!("{OTHER_TASK}/4");
    for link in [MESSAGE, OWN, &own, &other] {
        let no_role = await_on(&host, task, link, Some(ORTHORY)).unwrap_err();
        assert!(no_role.message.contains("Hold"), "{no_role:?}");
        let link = link.into();
        let refused = with_requests(
            &host,
            Op::AwaitAlso {
                task,
                link,
                awaited: Some(ORTHORY),
            },
        )
        .unwrap_err();
        assert!(
            refused.message.contains(SEAT) && refused.message.contains("ask_decision"),
            "{refused:?}"
        );
    }
    let duplicate = Op::Await {
        task,
        link: REQUEST.into(),
        awaited: Some(ORTHORY),
    };
    assert!(
        with_requests(&host, duplicate)
            .unwrap_err()
            .message
            .contains("without awaited")
    );
    assert_eq!(
        waited_on(&host, task),
        [(CHANGE.into(), WaitState::Waiting)]
    );
    let review = waiting_on(&host, ORTHORY).remove(0);
    assert!(review.press.0.is_none());
    assert!(review.clears.0.is_some());
}

#[test]
#[allow(deprecated)]
fn old_words_are_never_offered_or_accepted() {
    let (host, task) = asking(CHANGE);
    let link = CHANGE.to_owned();
    let recommended = Recommended {
        answer: "Yes".into(),
        can_be_undone: true,
        parts: Vec::new(),
    };
    let retired = [
        Op::AwaitInstead {
            task,
            link: MESSAGE.into(),
            awaited: ORTHORY,
            instead_of: vec![link.clone()],
        },
        Op::Recommend {
            task,
            link: link.clone(),
            recommended: Some(recommended.clone()),
            over: None,
        },
        Op::Answer {
            task,
            link,
            recommended,
            takes: Vec::new(),
        },
    ];
    for op in retired {
        assert!(with_requests(&host, op).is_err());
    }
    let Reply::Recommendations(answers) = ask(
        &host,
        Query::Recommendations {
            tasks: vec![task],
            page: page(),
        },
    ) else {
        panic!("recommendations")
    };
    assert!(answers.items.is_empty() && answers.next.is_none());
    assert_eq!(
        waited_on(&host, task),
        [(CHANGE.into(), WaitState::Waiting)]
    );
}

#[test]
fn old_questions_end_unanswered_once_without_losing_the_review_or_a_hold() {
    let (host, id) = asking(CHANGE);
    let held = Op::Hold {
        task: id,
        link: NEXT_MESSAGE.into(),
        until: ORTHORY,
    };
    send(&host, TECH, held).unwrap();
    host.take_emitted();
    let walk =
        || host.attempt(|| crate::waits::retire_questions(&host.exec(env()), &page()).map(|_| ()));
    let old = old_question();
    host.attempt(|| {
        crate::state::MORE_WAITS.put(&host.exec(env()), &(id, 2), &old);
        Ok(())
    })
    .unwrap();
    walk().unwrap();
    let still = [CHANGE, NEXT_MESSAGE].map(|l| (l.to_owned(), WaitState::Waiting));
    assert_eq!(waited_on(&host, id), still);
    assert_eq!(task(&host, id).status, Status::Waiting);
    let said = told_in_words(&host);
    assert!(
        said.contains(MESSAGE) && said.contains("not an answer"),
        "{said}"
    );
    let before = task(&host, id).steps;
    walk().unwrap();
    assert_eq!(before, task(&host, id).steps);
    assert_eq!(waiting_on(&host, ORTHORY).len(), 1);
}

fn old_question() -> crate::state::WaitRow {
    crate::state::WaitRow {
        link: MESSAGE.into(),
        awaited: Some(ORTHORY),
        state: WaitState::Waiting,
        at: Stamp {
            by: TECH,
            height: 70,
            time: 1,
        },
        holds: abi::open::Later(false),
    }
}

#[test]
fn retiring_the_last_question_returns_the_task_to_its_owner_without_an_answer() {
    let (host, id) = asking(CHANGE);
    host.take_emitted();
    host.attempt(|| {
        let ctx = host.exec(env());
        crate::state::WAITS.put(&ctx, &id, &old_question());
        crate::waits::retire_questions(&ctx, &page()).map(drop)
    })
    .unwrap();
    assert_eq!(task(&host, id).status, Status::Active);
    assert!(waited_on(&host, id).is_empty());
    assert!(waiting_on(&host, ORTHORY).is_empty());
    let said = told_in_words(&host);
    assert!(
        said.contains(MESSAGE) && said.contains("not an answer"),
        "{said}"
    );
}
