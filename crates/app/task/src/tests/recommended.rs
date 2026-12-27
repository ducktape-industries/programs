//! What is recommended answering to a question a task waits on: told for as long as that very question
//! is open, refused where nobody is asked or nothing can be posted, and never told of a kept task.
use super::*;

const OWN_MESSAGE: &str = "duck://net-725bcad1/@ducktape-industries/task/1104/4";

fn part(name: &str, can_be_undone: bool) -> AnswerPart {
    AnswerPart {
        name: name.into(),
        can_be_undone,
    }
}

fn answer(words: &str) -> Recommended {
    Recommended {
        answer: words.into(),
        can_be_undone: true,
        parts: Vec::new(),
    }
}

fn recommend(
    host: &MockHost,
    by: u64,
    (id, link): (TaskId, &str),
    recommended: Option<Recommended>,
) -> Result<(), Error> {
    let stands = told(host, &[id]).into_iter().map(|(_, told)| told);
    let over = stands
        .filter(|told| told.link == link)
        .map(|told| told.recommended)
        .next();
    let op = Op::Recommend {
        task: id,
        link: link.into(),
        recommended,
        over,
    };
    send(host, by, op)
}

fn told(host: &MockHost, tasks: &[TaskId]) -> Vec<(TaskId, Recommendation)> {
    let asked = Query::Recommendations {
        tasks: tasks.to_vec(),
        page: page(),
    };
    let Reply::Recommendations(listed) = ask(host, asked) else {
        panic!("recommendations");
    };
    let read = |(id, told): (TaskId, abi::open::Open<Recommendation>)| (id, told.read().unwrap());
    listed.items.into_iter().map(read).collect()
}

fn words_told(host: &MockHost, id: TaskId) -> Vec<(String, String)> {
    let told = told(host, &[id]).into_iter();
    told.map(|(_, told)| (told.link, told.recommended.answer))
        .collect()
}

fn asking(link: &str) -> (MockHost, TaskId) {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MESSAGE);
    await_on(&host, id, link, Some(ORTHORY)).unwrap();
    (host, id)
}

#[test]
fn an_answer_is_told_until_the_one_asked_answers_and_not_of_the_next_question_there() {
    let (host, id) = asking(MESSAGE);
    assert!(told(&host, &[id]).is_empty());
    let steps = task(&host, id).steps;
    let ticked = Recommended {
        answer: " Go ahead ".into(),
        can_be_undone: false,
        parts: vec![part(" Undo ", true), part("Delete the key", false)],
    };
    recommend(&host, TECH, (id, MESSAGE), Some(ticked)).unwrap();
    let kept = Recommendation {
        link: MESSAGE.into(),
        recommended: Recommended {
            answer: "Go ahead".into(),
            can_be_undone: false,
            parts: vec![part("Undo", true), part("Delete the key", false)],
        },
        at: Stamp {
            by: TECH,
            height: 77,
            time: 1_800_000_000_000,
        },
    };
    assert_eq!(told(&host, &[1, id]), [(id, kept)]);
    assert_eq!(task(&host, id).steps, steps, "it is no step");
    announce(&host, posted(general(), Some(3), ORTHORY)).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Telling));
    assert!(told(&host, &[id]).is_empty(), "he answered");
    answer_tell(&host, Outcome::Applied { output: vec![] });
    await_on(&host, id, MESSAGE, Some(ORTHORY)).unwrap();
    assert!(told(&host, &[id]).is_empty(), "another question");
}

#[test]
fn each_wait_keeps_its_own_answer_and_one_made_for_another_account_drops_it() {
    let (host, id) = asking(MESSAGE);
    recommend(&host, TECH, (id, MESSAGE), Some(answer("Yes"))).unwrap();
    await_also(&host, id, OWN_MESSAGE, Some(ORTHORY));
    recommend(&host, TECH, (id, OWN_MESSAGE), Some(answer("No"))).unwrap();
    let both = [(MESSAGE, "Yes"), (OWN_MESSAGE, "No")];
    let both = both.map(|(link, words)| (link.to_owned(), words.to_owned()));
    assert_eq!(words_told(&host, id), both);
    await_also(&host, id, MESSAGE, Some(REVIEWER));
    assert_eq!(words_told(&host, id), both[1..]);
    let go_on = Op::SetStatus {
        task: id,
        status: Status::Active,
    };
    send(&host, TECH, go_on).unwrap();
    assert!(
        crate::state::RECOMMENDED
            .all(&host.query(env()))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_answer_is_written_over_and_taken_back_and_the_same_words_write_nothing() {
    let (host, id) = asking(MESSAGE);
    recommend(&host, TECH, (id, MESSAGE), Some(answer("Yes"))).unwrap();
    recommend(&host, REVIEWER, (id, MESSAGE), Some(answer("Yes"))).unwrap();
    assert_eq!(told(&host, &[id])[0].1.at.by, TECH);
    recommend(&host, REVIEWER, (id, MESSAGE), Some(answer("No"))).unwrap();
    assert_eq!(told(&host, &[id])[0].1.at.by, REVIEWER);
    recommend(&host, TECH, (id, MESSAGE), None).unwrap();
    assert!(told(&host, &[id]).is_empty());
    recommend(&host, TECH, (id, MESSAGE), None).unwrap();
}

#[test]
fn an_answer_nobody_could_press_is_refused() {
    let (host, id) = asking(MESSAGE);
    let refused = |recommended: Recommended, at: &str| {
        recommend(&host, TECH, (id, at), Some(recommended)).unwrap_err()
    };
    let halves = |one: &str, other: &str| Recommended {
        parts: vec![part(one, true), part(other, true)],
        ..answer("Yes")
    };
    refused(answer("Yes"), OWN_MESSAGE);
    refused(answer(" "), MESSAGE);
    refused(halves("Undo", " "), MESSAGE);
    refused(halves("Undo", " Undo"), MESSAGE);
    await_also(&host, id, CHANGE, None);
    refused(answer("Yes"), CHANGE);
    await_also(&host, id, CHANGE, Some(ORTHORY));
    open(&host, "another task").unwrap();
    await_also(&host, id, OTHER_TASK, Some(ORTHORY));
    for unheard in [CHANGE, OTHER_TASK] {
        let refused = refused(answer("Yes"), unheard);
        assert!(refused.message.contains("would not hear"), "{unheard}");
    }
    assert!(told(&host, &[id]).is_empty());
    assert!(recommend(&host, TECH, (1199, MESSAGE), None).is_err());
}

#[test]
fn what_is_posted_says_the_answer_and_every_part_taken_or_not() {
    let whole = Recommended {
        parts: vec![part("Undo", true), part("Delete the key", false)],
        ..answer("Go ahead")
    };
    assert_eq!(
        whole.answered(|part| part.can_be_undone),
        ["Go ahead", "✓ Undo", "✗ Delete the key"]
    );
    assert_eq!(answer("Yes").answered(|_| true), ["Yes"]);
}
