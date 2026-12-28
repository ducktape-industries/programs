//! What keeps a task open: refused to finish while the link's own program says its end is to come,
//! free once it came, once nothing says so any more, and once whoever set it is revoked.
use super::*;
use ::program::code;
use store::ends::WaitEnd;

const CHANGE: &str = "duck://net-725bcad1/@ducktape-industries/forge/programs/change/2400";

fn forge_says(host: &MockHost, end: Option<WaitEnd>) {
    let answers = move |env: Env, asked: &[u8]| match abi::decode(asked) {
        Ok(forge::Query::LinkEnds(ask)) => {
            let said = ending(ask, end.clone());
            Ok(abi::encode(&forge::Reply::LinkEnds(said)))
        }
        _ => forge_answers(env, asked),
    };
    let mut held = host.borrow_mut();
    held.siblings
        .insert(forge::PROGRAM.into(), Box::new(answers));
}

fn keep(host: &MockHost, by: u64, id: TaskId, until: Option<&str>) -> Result<(), Error> {
    let until = until.map(str::to_owned);
    send(host, by, Op::KeepOpen { task: id, until })
}

fn finish(host: &MockHost, by: u64, id: TaskId, status: Status) -> Result<(), Error> {
    send(host, by, Op::SetStatus { task: id, status })
}

fn kept_by(host: &MockHost, id: TaskId) -> Option<(u64, String)> {
    let asked = Query::KeptOpen {
        tasks: vec![1, id],
        page: page(),
    };
    let Reply::KeptOpen(listed) = ask(host, asked) else {
        panic!("what keeps tasks open");
    };
    let (told, kept) = listed.items.into_iter().next()?;
    assert_eq!(told, id);
    let kept = kept.read().unwrap();
    Some((kept.at.by, kept.until))
}

fn kept_until_the_change() -> (MockHost, TaskId) {
    let host = host_numbered_from(1104);
    forge_says(&host, Some(WaitEnd::Comes));
    open(&host, "Merging takes 20 minutes again").unwrap();
    keep(&host, REVIEWER, 1104, Some(CHANGE)).unwrap();
    (host, 1104)
}

#[test]
fn it_is_not_finished_before_the_link_is_over_by_anyone_and_then_is() {
    let (host, id) = kept_until_the_change();
    assert_eq!(kept_by(&host, id), Some((REVIEWER, CHANGE.to_owned())));
    let before = task(&host, id);
    for by in [TECH, ORTHORY, REVIEWER] {
        for status in [Status::Done, Status::Cancelled] {
            let refused = finish(&host, by, id, status).unwrap_err();
            assert_eq!(refused.code, code::WRONG_STATE);
            assert!(refused.message.contains(CHANGE), "{}", refused.message);
        }
    }
    assert_eq!(task(&host, id), before);
    finish(&host, TECH, id, Status::Waiting).unwrap();
    let text = "merged".to_owned();
    forge_says(&host, Some(WaitEnd::Came { text }));
    assert_eq!(kept_by(&host, id), None);
    finish(&host, TECH, id, Status::Done).unwrap();
    forge_says(&host, Some(WaitEnd::Comes));
    finish(&host, TECH, id, Status::Active).unwrap();
    assert_eq!(kept_by(&host, id), None, "it was let go for good");
}

#[test]
fn a_program_that_says_nothing_of_its_links_keeps_no_task() {
    let (host, id) = kept_until_the_change();
    forge_says(&host, None);
    assert_eq!(kept_by(&host, id), None);
    finish(&host, TECH, id, Status::Cancelled).unwrap();
}

fn forge_refuses(host: &MockHost) {
    let answers = move |env: Env, asked: &[u8]| match abi::decode(asked) {
        Ok(forge::Query::LinkEnds(_)) => Err(::program::invalid("no such query")),
        _ => forge_answers(env, asked),
    };
    let mut held = host.borrow_mut();
    held.siblings
        .insert(forge::PROGRAM.into(), Box::new(answers));
}

#[test]
fn a_program_that_refuses_the_question_traps_no_task() {
    let (host, id) = kept_until_the_change();
    forge_refuses(&host);
    assert_eq!(kept_by(&host, id), None);
    keep(&host, REVIEWER, id, None).unwrap();
    forge_says(&host, Some(WaitEnd::Comes));
    assert_eq!(kept_by(&host, id), None, "it was lifted, not only unheard");
    keep(&host, REVIEWER, id, Some(CHANGE)).unwrap();
    forge_refuses(&host);
    finish(&host, TECH, id, Status::Done).unwrap();
}

#[test]
fn it_is_lifted_by_whoever_set_it_or_asked_for_the_task_and_nobody_else() {
    let (host, id) = kept_until_the_change();
    let refused = keep(&host, TECH, id, None).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    keep(&host, TECH, id, Some(CHANGE)).unwrap();
    assert_eq!(kept_by(&host, id), Some((REVIEWER, CHANGE.to_owned())));
    let requester = task(&host, id).requester.unwrap();
    keep(&host, requester, id, None).unwrap();
    assert_eq!(kept_by(&host, id), None);
    keep(&host, TECH, id, Some(CHANGE)).unwrap();
    keep(&host, TECH, id, None).unwrap();
    finish(&host, REVIEWER, id, Status::Done).unwrap();
}

#[test]
fn what_a_revoked_account_set_keeps_nothing() {
    let (host, id) = kept_until_the_change();
    let answers = |_: Env, asked: &[u8]| {
        if let Ok(identity_contract::Query::Standings { accounts }) = abi::decode(asked) {
            let revoked = Some(identity_contract::Standing::Revoked);
            let standings = accounts.iter().map(|_| revoked).collect();
            return Ok(abi::encode(&identity_contract::Reply::Standings(standings)));
        }
        identity_contract::mock::identity_role(&roster(), asked)
    };
    host.borrow_mut()
        .siblings
        .insert(identity_contract::PROGRAM.into(), Box::new(answers));
    assert_eq!(kept_by(&host, id), None);
    finish(&host, TECH, id, Status::Done).unwrap();
}

#[test]
fn only_what_is_still_to_come_keeps_a_task_and_only_an_open_one() {
    let host = host_numbered_from(1104);
    open(&host, "Merging takes 20 minutes again").unwrap();
    let text = "merged".to_owned();
    forge_says(&host, Some(WaitEnd::Came { text }));
    keep(&host, TECH, 1104, Some(CHANGE)).unwrap_err();
    keep(&host, TECH, 1104, Some("somewhere")).unwrap_err();
    keep(&host, TECH, 1104, Some(ROOM)).unwrap_err();
    let steps = task(&host, 1104).steps;
    forge_says(&host, Some(WaitEnd::Comes));
    keep(&host, TECH, 1104, Some(CHANGE)).unwrap();
    assert_eq!(task(&host, 1104).steps, steps, "it is no step");
    keep(&host, TECH, 1104, None).unwrap();
    finish(&host, TECH, 1104, Status::Done).unwrap();
    let refused = keep(&host, TECH, 1104, Some(CHANGE)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}
