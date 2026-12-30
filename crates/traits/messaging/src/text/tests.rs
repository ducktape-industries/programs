//! What a notice says to a person: its subject and its detail, with how the thing stands where that
//! is told.
use super::*;

const LINK: &str = "@ducktape-industries/task/2953";

fn says(subject: &str, status: Status, detail: &str, link: Option<&str>) -> String {
    notice_text(&Notice {
        kind: "told".into(),
        group: "told".into(),
        subject: subject.into(),
        link: link.map(str::to_owned),
        status,
        detail: detail.into(),
        concerns: Vec::new(),
    })
}

#[test]
fn a_note_says_its_subject_and_its_detail_and_never_the_word_for_its_status() {
    let founded = "This network's team was just set up";
    let nobody = "Nobody has asked it for anything yet.";
    let done = "task 2953 is now Done";
    let note = Status::Note;
    assert_eq!(
        says(founded, note, nobody, None),
        format!("{founded} — {nobody}")
    );
    assert_eq!(says("", note, done, Some(LINK)), format!("{done} ({LINK})"));
    assert_eq!(
        says("Edited", note, "", Some(LINK)),
        format!("Edited ({LINK})")
    );
    assert_eq!(says("", note, "", Some(LINK)), LINK);
}

#[test]
fn what_runs_and_what_ended_says_so() {
    for (status, word) in [
        (Status::Running, "running"),
        (Status::Passed, "passed"),
        (Status::Failed, "failed"),
    ] {
        let test = says("test", status, "3 of 9", None);
        assert_eq!(test, format!("test {word} — 3 of 9"));
        assert_eq!(says("", status, "", None), word);
    }
}
