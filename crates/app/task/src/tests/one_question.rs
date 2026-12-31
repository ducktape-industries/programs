//! A task has one question open for a person at a time: a second one is refused however it is asked, and goes in as
//! one with the first, in its place. What waits for an act of theirs stands beside it, and each list has both.
use super::recommended::{answer, asking, recommend, waiting_on, words_told};
use super::*;
use ::program::code;

const FIRST: &str = "duck://net-725bcad1/@ducktape-industries/task/1104/4";
const BOTH: &str = "duck://net-725bcad1/@ducktape-industries/task/1104/5";

fn instead(id: TaskId, link: &str, instead_of: &[&str]) -> Op {
    Op::AwaitInstead {
        task: id,
        link: link.into(),
        awaited: ORTHORY,
        instead_of: instead_of.iter().map(|link| (*link).to_owned()).collect(),
    }
}

fn standing(link: &str) -> (String, WaitState) {
    (link.to_owned(), WaitState::Waiting)
}

#[test]
fn a_second_question_to_a_person_is_refused_however_it_is_asked_and_says_what_to_send() {
    for first in [FIRST, MESSAGE] {
        let (host, id) = asking(first);
        recommend(&host, TECH, (id, first), Some(answer("Yes"))).unwrap();
        await_also(&host, id, CHANGE, None);
        for second in [BOTH, NEXT_MESSAGE] {
            let also = Op::AwaitAlso {
                task: id,
                link: second.into(),
                awaited: Some(ORTHORY),
            };
            let alone = await_on(&host, id, second, Some(ORTHORY));
            for refused in [alone, send(&host, TECH, also)] {
                let refused = refused.unwrap_err();
                assert_eq!(refused.code, code::WRONG_STATE);
                assert!(refused.message.contains("await_instead"), "{refused:?}");
                assert!(refused.message.contains(first), "{refused:?}");
            }
        }
        assert_eq!(waited_on(&host, id), [standing(first), standing(CHANGE)]);
        assert_eq!(words_told(&host, id), [(first.into(), "Yes".into())]);
    }
}

#[test]
fn an_agent_and_another_person_are_asked_beside_it() {
    let (host, id) = asking(FIRST);
    await_also(&host, id, BOTH, Some(18));
    for link in [NEXT_MESSAGE, MESSAGE] {
        await_also(&host, id, link, Some(REVIEWER));
    }
    let all = [FIRST, BOTH, NEXT_MESSAGE, MESSAGE].map(standing);
    assert_eq!(waited_on(&host, id), all);
}

#[test]
fn one_question_takes_the_place_of_the_open_one_in_one_act_and_every_other_wait_stays() {
    let (host, id) = asking(FIRST);
    recommend(&host, TECH, (id, FIRST), Some(answer("Yes"))).unwrap();
    await_also(&host, id, CHANGE, None);
    await_also(&host, id, NEXT_MESSAGE, Some(REVIEWER));
    send(&host, TECH, instead(id, BOTH, &[FIRST])).unwrap();
    let left = [CHANGE, NEXT_MESSAGE, BOTH].map(standing);
    assert_eq!(waited_on(&host, id), left);
    let awaits = What::Awaits {
        link: BOTH.into(),
        awaited: Some(ORTHORY),
    };
    assert_eq!(last(&host, id), awaits);
    assert_eq!(words_told(&host, id), [], "it answered the one before");
    let listed = waiting_on(&host, ORTHORY);
    let [asked] = listed.as_slice() else {
        panic!("one question: {listed:?}");
    };
    assert_eq!(asked.text, "Shall I go ahead as drawn, and share it?");
    assert_eq!(asked.line.0, task(&host, id).title);
    assert_eq!(waiting_on(&host, REVIEWER).len(), 1);
}

#[test]
fn a_question_that_is_over_or_asks_someone_else_or_is_an_act_is_not_taken_back() {
    let (host, id) = asking(FIRST);
    await_also(&host, id, CHANGE, Some(ORTHORY));
    await_also(&host, id, NEXT_MESSAGE, Some(REVIEWER));
    let refused = |named: &[&str]| {
        let refused = send(&host, TECH, instead(id, BOTH, named));
        refused.unwrap_err().code
    };
    assert_eq!(refused(&[]), code::INVALID_INPUT);
    for other in [CHANGE, NEXT_MESSAGE, BOTH] {
        assert_eq!(refused(&[FIRST, other]), code::STALE, "{other}");
    }
    announce(&host, posted(resource(id), None, ORTHORY)).unwrap();
    assert_eq!(refused(&[FIRST]), code::STALE, "answered meanwhile");
    await_also(&host, id, BOTH, Some(ORTHORY));
}

#[test]
fn a_replacement_cannot_erase_a_wait_at_its_destination_or_move_the_question_to_an_act() {
    let (host, id) = asking(FIRST);
    await_also(&host, id, MESSAGE, Some(18));
    recommend(&host, TECH, (id, MESSAGE), Some(answer("No"))).unwrap();
    for link in [CHANGE, MESSAGE, FIRST] {
        let refused = send(&host, TECH, instead(id, link, &[FIRST])).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{link}");
    }
    assert_eq!(waited_on(&host, id), [standing(FIRST), standing(MESSAGE)]);
    assert_eq!(words_told(&host, id), [(MESSAGE.into(), "No".into())]);
}

#[test]
fn two_questions_an_older_build_left_go_into_one_together_and_never_one_alone() {
    let (host, id) = asking(FIRST);
    let older = crate::state::WaitRow {
        link: MESSAGE.into(),
        awaited: Some(ORTHORY),
        state: WaitState::Waiting,
        at: Stamp {
            by: TECH,
            height: 70,
            time: 1,
        },
        holds: abi::open::Later(false),
    };
    host.attempt(|| {
        crate::state::MORE_WAITS.put(&host.exec(env()), &(id, 1), &older);
        Ok(())
    })
    .unwrap();
    assert_eq!(waiting_on(&host, ORTHORY).len(), 2, "neither is hidden");
    let alone = send(&host, TECH, instead(id, BOTH, &[FIRST])).unwrap_err();
    assert_eq!(alone.code, code::WRONG_STATE);
    assert!(alone.message.contains(MESSAGE), "{alone:?}");
    send(&host, TECH, instead(id, BOTH, &[FIRST, MESSAGE])).unwrap();
    assert_eq!(waited_on(&host, id), [standing(BOTH)]);
}

#[test]
fn what_waits_for_an_act_stands_beside_a_question_and_each_list_has_and_counts_both() {
    let (host, id) = asking(FIRST);
    await_also(&host, id, CHANGE, Some(ORTHORY));
    await_also(&host, id, OTHER_CHANGE, Some(ORTHORY));
    let title = task(&host, id).title;
    let all = [title.as_str(); 3];
    let listed = waiting_on(&host, ORTHORY);
    let texts: Vec<&str> = listed.iter().map(|row| row.text.as_str()).collect();
    assert_eq!(texts.iter().filter(|text| **text == title).count(), 2);
    assert!(texts.contains(&"Shall I go ahead as drawn?"));
    let (count, lines) = panel(&host, ORTHORY, "own");
    assert_eq!(count.as_deref(), Some("3"));
    let texts: Vec<&str> = lines.iter().map(|(_, text, _)| text.as_str()).collect();
    assert_eq!(texts, all);
    let awaiting = Query::AwaitedBy {
        account: ORTHORY,
        page: page(),
    };
    assert_eq!(ids(ask(&host, awaiting)), [id], "the task once");
}

#[test]
fn a_question_is_told_in_its_words_but_for_one_in_another_tasks_conversation() {
    let talk =
        "duck://net-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/task/task";
    let (host, _) = asking(&format!("{talk}/1104/4"));
    assert_eq!(
        waiting_on(&host, ORTHORY)[0].text,
        "Shall I go ahead as drawn?"
    );
    let (host, id) = asking(FIRST);
    let elsewhere = format!("{talk}/1105/4");
    let refused = await_on(&host, id, &elsewhere, Some(ORTHORY)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let (host, id) = asking(&elsewhere);
    let row = waiting_on(&host, ORTHORY).remove(0);
    assert_eq!(row.text, task(&host, id).title);
    assert_eq!(row.line.0, task(&host, id).now);
}
