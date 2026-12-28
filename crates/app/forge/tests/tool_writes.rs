//! What the forge_* tools write past a plain commit: a branch put back as it was, a name that is no
//! branch, and a comment at a line of a change.
use crate::common;
use common::sandbox::roles_with_checks;
use common::*;

use forge::tool::{
    ChangeArgs, CommentArgs, CommitArgs, CopyArg, FileArg, ToolOp, ToolQuery, ToolSaid,
};
use forge::{LineComment, PageRequest, Side, Verdict};
use serde_json::Value;

const REPO: &str = "orchard";

fn file(path: &str, content: &str) -> FileArg {
    FileArg {
        path: path.into(),
        content: Some(content.into()),
        source: None,
        executable: None,
        edits: None,
        copy: None,
        blob: None,
    }
}

fn as_it_was(at: &str) -> FileArg {
    let whole = CopyArg {
        repo: None,
        rev: Some(at.into()),
        path: String::new(),
    };
    FileArg {
        content: None,
        copy: Some(whole),
        ..file("", "")
    }
}

fn commit(files: Vec<FileArg>, branch: Option<&str>) -> Op {
    Op::Tool(ToolOp::Commit(CommitArgs {
        repo: REPO.into(),
        branch: branch.map(str::to_owned),
        from: None,
        merge: None,
        files,
        remove: None,
        message: "Work".into(),
        base: None,
        snapshot: None,
    }))
}

fn answered(sandbox: &MemorySandbox, op: &Op) -> Value {
    let output = act(sandbox, OWNER, op).unwrap();
    let said: ToolSaid = abi::decode(&output).unwrap();
    serde_json::from_str(&said.json).unwrap()
}

fn made(sandbox: &MemorySandbox, op: &Op) -> String {
    answered(sandbox, op)["commit"].as_str().unwrap().to_owned()
}

fn held_at(sandbox: &MemorySandbox, commit: &str) -> Vec<(Vec<u8>, String)> {
    let asked = Query::Tree {
        repo: REPO.into(),
        at: commit.into(),
        path: Vec::new(),
        page: PageRequest::first(50),
    };
    match abi::decode::<Reply>(&ask(sandbox, &asked).unwrap()).unwrap() {
        Reply::Tree { page, .. } => {
            let entries = page.items.into_iter();
            entries.map(|entry| (entry.name, entry.oid)).collect()
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_branch_is_put_back_whole_as_it_was_at_a_commit() {
    let sandbox = founded_under_ownership();
    let first = [
        file("trees.txt", "pears\n"),
        file("sheds/tools.txt", "saw\n"),
    ];
    let before = made(&sandbox, &commit(first.to_vec(), None));
    let next = [file("trees.txt", "none\n"), file("extra.txt", "more\n")];
    let after = made(&sandbox, &commit(next.to_vec(), None));
    assert_ne!(held_at(&sandbox, &after), held_at(&sandbox, &before));

    let undone = made(&sandbox, &commit(vec![as_it_was(&before)], None));

    assert_eq!(held_at(&sandbox, &undone), held_at(&sandbox, &before));
}

#[test]
fn a_commit_onto_a_tag_is_refused_with_the_op_that_makes_one() {
    let sandbox = founded_under_ownership();
    let at = made(&sandbox, &commit(vec![file("trees.txt", "pears\n")], None));

    let onto_a_tag = commit(vec![file(".keep", "")], Some("refs/tags/v1.0"));
    let refused = act(&sandbox, OWNER, &onto_a_tag).unwrap_err().message;

    let marks = r#"{"receive": {"repo": "orchard", "pack": null, "shallow": [], "refs": [{"name": {"utf8": "refs/tags/v1.0"}, "old": null, "new": "<the commit's full id>"}]}}"#;
    assert!(refused.contains(marks), "{refused}");
    assert_eq!(held_at(&sandbox, &at).len(), 1);
}

#[test]
fn a_commit_that_changes_no_file_is_refused_with_the_op_that_marks_the_commit_it_repeats() {
    let sandbox = founded_under_ownership();
    let at = made(&sandbox, &commit(vec![file("trees.txt", "pears\n")], None));
    let same = || vec![file("trees.txt", "pears\n")];

    let refused = act(&sandbox, OWNER, &commit(same(), Some("v1.0"))).unwrap_err();
    let marks = format!(
        r#"{{"receive": {{"repo": "orchard", "pack": null, "shallow": [], "refs": [{{"name": {{"utf8": "refs/tags/v1.0"}}, "old": null, "new": "{at}"}}]}}}}"#
    );
    assert!(refused.message.contains(&marks), "{refused}");

    let refused = act(&sandbox, OWNER, &commit(same(), None)).unwrap_err();
    assert!(refused.message.contains("changes nothing"), "{refused}");
}

#[test]
fn a_commit_of_a_workflow_file_says_that_nothing_starts_it_until_checks_are_turned_on() {
    let sandbox = founded_on(MemorySandbox::as_founded_networks_are(roles_with_checks()));
    let workflow = |name: &str| commit(vec![file(&format!(".forge/workflows/{name}"), "\n")], None);
    assert!(answered(&sandbox, &workflow("tests.toml"))["checks"].is_null());

    sandbox.checks_are_off();
    let said = answered(&sandbox, &workflow("release.toml"));
    let turns_it_on = r#"{"enroll": {"repo": "orchard", "change": null}}"#;
    let checks = said["checks"].as_str().unwrap();
    assert!(checks.contains(turns_it_on), "{said}");
    let code = commit(vec![file("trees.txt", "pears\n")], None);
    assert!(answered(&sandbox, &code)["checks"].is_null());
}

fn proposed(branch: &str) -> Op {
    Op::Tool(ToolOp::ChangeOpen {
        repo: REPO.into(),
        from: branch.into(),
        into: "main".into(),
        title: "More trees".into(),
        body: None,
        reviewers: None,
    })
}

fn comment(path: Option<&str>, line: Option<&str>) -> Op {
    Op::Tool(ToolOp::Comment(CommentArgs {
        repo: REPO.into(),
        number: 1,
        body: "These are quinces.".into(),
        path: path.map(str::to_owned),
        line: line.map(str::to_owned),
    }))
}

fn newest_review(sandbox: &MemorySandbox) -> forge::ReviewDraft {
    let asked = Query::Change {
        repo: REPO.into(),
        n: 1,
        page: PageRequest::first(50),
    };
    match abi::decode::<Reply>(&ask(sandbox, &asked).unwrap()).unwrap() {
        Reply::Change { mut reviews, .. } => reviews.items.pop().expect("a review stands").draft,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_comment_stands_on_its_change_or_at_the_line_it_names() {
    let sandbox = founded_under_ownership();
    made(&sandbox, &commit(vec![file("trees.txt", "pears\n")], None));
    let more = vec![file("trees.txt", "pears\n\nquinces\n\npears\n")];
    made(&sandbox, &commit(more, Some("more")));
    act(&sandbox, OWNER, &proposed("more")).unwrap();

    act(&sandbox, OWNER, &comment(None, None)).unwrap();
    let whole = newest_review(&sandbox);
    assert_eq!(whole.body, "These are quinces.");
    assert!(whole.comments.is_empty());

    act(
        &sandbox,
        OWNER,
        &comment(Some("trees.txt"), Some("quinces")),
    )
    .unwrap();
    let at_the_line = newest_review(&sandbox);
    assert_eq!(at_the_line.verdict, Verdict::Comment);
    assert_eq!(at_the_line.body, "");
    let there = LineComment {
        path: b"trees.txt".to_vec(),
        side: Side::New,
        line: 3,
        body: "These are quinces.".into(),
    };
    assert_eq!(at_the_line.comments, [there]);

    let half = act(&sandbox, OWNER, &comment(Some("trees.txt"), None)).unwrap_err();
    assert!(
        half.message.contains("both the file's path and the line"),
        "{half}"
    );

    let twice = act(&sandbox, OWNER, &comment(Some("trees.txt"), Some("pears"))).unwrap_err();
    assert!(twice.message.contains("at lines 1, 5"), "{twice}");
    let last = comment(Some("trees.txt"), Some("quinces\n\npears\n"));
    act(&sandbox, OWNER, &last).unwrap();
    assert_eq!(newest_review(&sandbox).comments[0].line, 5);

    let nowhere = act(&sandbox, OWNER, &comment(Some("trees.txt"), Some("plums"))).unwrap_err();
    assert!(nowhere.message.contains("holds no line"), "{nowhere}");
}

#[test]
fn a_commit_that_makes_its_repository_says_who_reads_it() {
    let sandbox = founded_under_ownership();
    let first = answered(&sandbox, &commit(vec![file("trees.txt", "pears\n")], None));
    let created = first["created"].as_str().unwrap();
    assert!(
        created.contains("everyone on this network reads it"),
        "{created}"
    );
    let next = answered(&sandbox, &commit(vec![file("trees.txt", "none\n")], None));
    assert_eq!(next.get("created"), None);
}

#[test]
fn a_change_read_by_its_tool_says_how_its_checks_stand_whoever_reported_them() {
    let sandbox = founded_under_ownership();
    made(&sandbox, &commit(vec![file("trees.txt", "pears\n")], None));
    let more = vec![file("trees.txt", "pears\nquinces\n")];
    let head = made(&sandbox, &commit(more, Some("more")));
    let mut asked_of_one = proposed("more");
    if let Op::Tool(ToolOp::ChangeOpen { reviewers, .. }) = &mut asked_of_one {
        *reviewers = Some(vec![12]);
    }
    act(&sandbox, OWNER, &asked_of_one).unwrap();
    let asked = change_shown(&sandbox)["reviewers"].clone();
    assert_eq!(asked.as_array().map(Vec::len), Some(1), "{asked}");
    assert_eq!(checks_shown(&sandbox), serde_json::json!([]));

    let runs = Op::Status {
        repo: REPO.into(),
        commit: head,
        context: "tests".into(),
        state: forge::CheckState::Pending,
        url: None,
    };
    act(&sandbox, OWNER, &runs).unwrap();
    let shown = checks_shown(&sandbox);
    assert_eq!(shown[0]["context"], "tests");
    assert_eq!(shown[0]["state"], "pending");
}

fn checks_shown(sandbox: &MemorySandbox) -> Value {
    change_shown(sandbox)["checks"].clone()
}

fn change_shown(sandbox: &MemorySandbox) -> Value {
    let read = Query::Tool(ToolQuery::Change(ChangeArgs {
        repo: REPO.into(),
        number: 1,
        cursor: None,
        limit: None,
        whole: None,
    }));
    let reply = abi::decode(&ask(sandbox, &read).unwrap()).unwrap();
    let Reply::Tool { json, .. } = reply else {
        panic!("a tool answers its text")
    };
    serde_json::from_str(&json).unwrap()
}
