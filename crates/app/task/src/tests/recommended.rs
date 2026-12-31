//! What is recommended answering to a question a task waits on: told for as long as that very question
//! is open, refused where nobody is asked or nothing can be posted, and never told of a kept task.
use super::*;
use ::program::code;
use identity_role::mock::HostIdentity as _;

const OWN_MESSAGE: &str = "duck://net-725bcad1/@ducktape-industries/task/1104/4";

fn part(name: &str, can_be_undone: bool) -> AnswerPart {
    AnswerPart {
        name: name.into(),
        can_be_undone,
    }
}

pub(super) fn answer(words: &str) -> Recommended {
    Recommended {
        answer: words.into(),
        can_be_undone: true,
        parts: Vec::new(),
    }
}

pub(super) fn recommend(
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

pub(super) fn words_told(host: &MockHost, id: TaskId) -> Vec<(String, String)> {
    let told = told(host, &[id]).into_iter();
    told.map(|(_, told)| (told.link, told.recommended.answer))
        .collect()
}

pub(super) fn asking(link: &str) -> (MockHost, TaskId) {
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
    assert_eq!(wait_state(&host, id), None);
    assert!(told(&host, &[id]).is_empty(), "he answered");
    await_on(&host, id, MESSAGE, Some(ORTHORY)).unwrap();
    assert!(told(&host, &[id]).is_empty(), "another question");
}

#[test]
fn each_wait_keeps_its_own_answer_and_one_made_for_another_account_drops_it() {
    let (host, id) = asking(MESSAGE);
    recommend(&host, TECH, (id, MESSAGE), Some(answer("Yes"))).unwrap();
    await_also(&host, id, OWN_MESSAGE, Some(18));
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

fn answers(id: TaskId, link: &str, recommended: Recommended, takes: &[&str]) -> Op {
    Op::Answer {
        task: id,
        link: link.into(),
        recommended,
        takes: takes.iter().map(|name| (*name).into()).collect(),
    }
}

fn posts(host: &MockHost) -> Vec<Post> {
    let told = told_the_talks(host).into_iter();
    told.filter_map(|op| match op {
        messaging_trait::Op::Post(post) if post.author.is_some() => Some(post),
        _ => None,
    })
    .collect()
}

/// At the top level, for a task's conversation takes no thread (`register`).
#[test]
fn the_one_asked_gives_the_answer_with_one_op_posted_as_theirs() {
    for link in [OWN_MESSAGE.to_owned(), OWN_MESSAGE.replace("/4", "")] {
        let (host, id) = asking(&link);
        recommend(&host, TECH, (id, &link), Some(answer("Go ahead"))).unwrap();
        host.take_emitted();
        send(&host, ORTHORY, answers(id, &link, answer("Go ahead"), &[])).unwrap();
        let posted = Post {
            at: messaging_trait::Address::of(resource(id)),
            message_id: format!("task-{id}-answer-{ORTHORY}-77"),
            said: Said::Blocks(vec![messaging_trait::Block::paragraph("Go ahead")]),
            author: Some(::program::Principal::Account(ORTHORY)),
        };
        assert_eq!(posts(&host), [posted], "{link}");
    }
}

#[test]
fn nobody_gives_the_answer_as_the_one_asked() {
    let (host, id) = asking(OWN_MESSAGE);
    recommend(&host, TECH, (id, OWN_MESSAGE), Some(answer("Go ahead"))).unwrap();
    let sent = host.sent_for(ORTHORY, TECH, env());
    let give = answers(id, OWN_MESSAGE, answer("Go ahead"), &[]);
    let refused = host.refused(|| Task::execute(&host.exec(sent), give));
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn an_answer_given_says_which_parts_were_taken() {
    let (host, id) = asking(OWN_MESSAGE);
    let whole = Recommended {
        parts: vec![part("Undo", true), part("Delete the key", false)],
        ..answer("Go ahead")
    };
    recommend(&host, TECH, (id, OWN_MESSAGE), Some(whole.clone())).unwrap();
    host.take_emitted();
    let give = |takes: &[&str]| {
        let op = answers(id, OWN_MESSAGE, whole.clone(), takes);
        send(&host, ORTHORY, op)
    };
    assert_eq!(give(&[]).unwrap_err().code, code::INVALID_INPUT);
    assert_eq!(give(&["Else"]).unwrap_err().code, code::INVALID_INPUT);
    give(&["Undo"]).unwrap();
    let said = posts(&host).into_iter().map(|post| post.said);
    let lines = ["Go ahead", "✓ Undo", "✗ Delete the key"];
    let lines = lines.map(messaging_trait::Block::paragraph).to_vec();
    assert_eq!(said.collect::<Vec<_>>(), [Said::Blocks(lines)]);
}

#[test]
fn only_the_open_question_of_the_one_who_answers_is_answered_and_in_the_words_they_read() {
    let (host, id) = asking(OWN_MESSAGE);
    let give = |by: u64, link: &str, words: &str| {
        let op = answers(id, link, answer(words), &[]);
        send(&host, by, op).unwrap_err().code
    };
    assert_eq!(give(ORTHORY, OWN_MESSAGE, "Yes"), code::STALE);
    recommend(&host, TECH, (id, OWN_MESSAGE), Some(answer("Yes"))).unwrap();
    assert_eq!(give(ORTHORY, OWN_MESSAGE, "No"), code::STALE);
    assert_eq!(give(REVIEWER, OWN_MESSAGE, "Yes"), code::WRONG_STATE);
    host.take_emitted();
    announce(&host, posted(resource(id), Some(5), ORTHORY)).unwrap();
    assert_eq!(give(ORTHORY, OWN_MESSAGE, "Yes"), code::WRONG_STATE);
    assert!(posts(&host).is_empty());
    let (host, id) = asking(MESSAGE);
    recommend(&host, TECH, (id, MESSAGE), Some(answer("Yes"))).unwrap();
    let elsewhere = send(&host, ORTHORY, answers(id, MESSAGE, answer("Yes"), &[]));
    assert_eq!(elsewhere.unwrap_err().code, code::INVALID_INPUT);
}

#[test]
fn a_panel_offers_the_answer_one_press_can_give_and_no_other() {
    let pressed = |recommended: Recommended, link: &str| {
        let (host, id) = asking(link);
        recommend(&host, TECH, (id, link), Some(recommended)).unwrap();
        let row = rows(&host, ORTHORY, "own").remove(0);
        (id, row.press.0)
    };
    let (id, press) = pressed(answer("Yes"), OWN_MESSAGE);
    let press = press.unwrap();
    assert_eq!(press.says, "Yes");
    let op: Op = abi::decode(&press.op).unwrap();
    assert_eq!(op, answers(id, OWN_MESSAGE, answer("Yes"), &[]));
    let slid = Recommended {
        can_be_undone: false,
        ..answer("Yes")
    };
    let ticked = Recommended {
        parts: vec![part("Undo", true)],
        ..answer("Yes")
    };
    for other in [slid, ticked] {
        assert_eq!(pressed(other, OWN_MESSAGE).1, None);
    }
    assert_eq!(pressed(answer("Yes"), MESSAGE).1, None);
}

pub(super) fn waiting_on(host: &MockHost, account: u64) -> Vec<notifier_trait::PanelRow> {
    let of = notifier_trait::PanelsFor { account, rows: 20 };
    let env = asked_by_the_seat(env());
    let Reply::Asks(rows) = Task::query(&host.query(env), Query::Asks(of)).unwrap() else {
        panic!("Asks answers rows");
    };
    rows.iter().map(|row| row.read().unwrap()).collect()
}

#[test]
fn what_waits_on_an_account_is_each_question_whole_and_only_until_it_answered() {
    let (host, id) = asking(OWN_MESSAGE);
    let says = Op::SetNow {
        task: id,
        now: "Drawing the phone's screen meanwhile".into(),
    };
    send(&host, TECH, says).unwrap();
    recommend(&host, TECH, (id, OWN_MESSAGE), Some(answer("Yes"))).unwrap();
    asked_of(&host, 80, "look at the drafts", ORTHORY);
    let waiting = waiting_on(&host, ORTHORY);
    let [asked] = waiting.as_slice() else {
        panic!("a task of its own asks it nothing: {waiting:?}");
    };
    assert_eq!(asked.who, Some(TECH));
    assert_eq!(asked.text, "Shall I go ahead as drawn?");
    assert_eq!(
        asked.line.0,
        format!("{}\n\nThe drawing is up.", task(&host, id).title)
    );
    assert_eq!(asked.mark, notifier_trait::PanelMark::Due);
    let link = "@ducktape-industries/task/1104/4";
    assert_eq!(asked.link.as_deref(), Some(link), "where it is answered");
    let press = asked.press.0.as_ref().unwrap();
    assert_eq!(press.says, "Yes");
    assert_eq!(waiting_on(&host, TECH), []);

    announce(&host, posted(resource(id), Some(5), ORTHORY)).unwrap();
    assert_eq!(waiting_on(&host, ORTHORY), []);

    let (host, id) = asking(MESSAGE);
    let elsewhere = waiting_on(&host, ORTHORY).remove(0);
    assert_eq!(elsewhere.text, task(&host, id).title);
    let itself = "@ducktape-industries/task/1104";
    assert_eq!(
        elsewhere.link.as_deref(),
        Some(itself),
        "what its words say"
    );
    assert_eq!(elsewhere.press.0, None);
}

#[test]
fn a_readers_own_words_or_missing_words_never_offer_an_answer() {
    use notifier_trait::PanelMark;
    for (seq, mark) in [(6, PanelMark::Waits), (8, PanelMark::Due)] {
        let link = format!("duck://net-725bcad1/@ducktape-industries/task/1104/{seq}");
        let (host, id) = asking(&link);
        recommend(&host, TECH, (id, &link), Some(answer("Yes"))).unwrap();
        let row = waiting_on(&host, ORTHORY).remove(0);
        assert_eq!(row.mark, mark);
        assert_eq!(row.text, task(&host, id).title);
        assert_eq!(row.line.0, task(&host, id).now);
        assert!(row.clears.0.is_some());
        assert!(row.press.0.is_none());
        assert!(rows(&host, ORTHORY, "own")[0].press.0.is_none());
    }
    let (host, _) = asking("duck://net-725bcad1/@ducktape-industries/task/1104/7");
    assert_eq!(waiting_on(&host, ORTHORY)[0].who, Some(REVIEWER));
}
