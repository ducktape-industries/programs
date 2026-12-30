//! Someone who may not push to a repository suggests a change to it: a repository of their own
//! started from its commit, their commit there, and a change opened from that commit.
use crate::common;
use common::*;

use forge::tool::{CommitArgs, FileArg, ToolOp, ToolSaid};
use serde_json::Value;
use text_reads::edits::EditArg;

const THEIRS: &str = "garden";
const MINE: &str = "garden-suggested";

fn file(path: &str) -> FileArg {
    FileArg {
        path: path.into(),
        content: None,
        source: None,
        executable: None,
        edits: None,
        copy: None,
        blob: None,
    }
}

fn written(path: &str, content: &str) -> FileArg {
    FileArg {
        content: Some(content.into()),
        ..file(path)
    }
}

fn commit_args(repo: &str, from: Option<&str>, files: Vec<FileArg>) -> CommitArgs {
    CommitArgs {
        repo: repo.into(),
        branch: None,
        from: from.map(str::to_owned),
        merge: None,
        files,
        remove: None,
        message: "Spell it right".into(),
        base: None,
        snapshot: None,
    }
}

fn commit_to(repo: &str, from: Option<&str>, files: Vec<FileArg>) -> Op {
    Op::Tool(ToolOp::Commit(commit_args(repo, from, files)))
}

fn suggest(commit: &str) -> Op {
    Op::Tool(ToolOp::ChangeOpen {
        repo: THEIRS.into(),
        from: commit.into(),
        into: "main".into(),
        title: "Spell it right".into(),
        body: None,
        reviewers: None,
    })
}

fn merge(target: &str, source: &str) -> Op {
    Op::SquashMerge {
        repo: THEIRS.into(),
        into: b"refs/heads/main".to_vec(),
        from: forge::Revision::Oid(source.into()),
        expected_into: target.into(),
        expected_from: source.into(),
        message: None,
        change: Some(1),
    }
}

fn said(output: &[u8]) -> Value {
    let said: ToolSaid = abi::decode(output).unwrap();
    serde_json::from_str(&said.json).unwrap()
}

fn commit_of(output: &[u8]) -> String {
    said(output)["commit"].as_str().unwrap().to_owned()
}

fn seeded() -> (MemorySandbox, String) {
    let sandbox = founded_under_ownership();
    let files = vec![written("README.md", "teh team\n"), written("a.txt", "a\n")];
    let made = act(&sandbox, OWNER, &commit_to(THEIRS, None, files)).unwrap();
    (sandbox, commit_of(&made))
}

#[test]
fn a_repository_of_ones_own_starts_from_anothers_commit_and_its_commit_opens_a_change_there() {
    let (sandbox, theirs) = seeded();
    let edit = FileArg {
        edits: Some(vec![EditArg {
            replace: Some("teh".into()),
            with: Some("the".into()),
            after: None,
            before: None,
            insert: None,
            append: None,
        }]),
        ..file("README.md")
    };
    let straight_in = commit_to(THEIRS, None, vec![edit.clone()]);
    let error = refused(&sandbox, WRITER, &straight_in);
    let the_op_its_owner_may_sign = r#"{"tool": {"commit": "#;
    for step in [the_op_its_owner_may_sign, "Access", "of your own"] {
        assert!(error.message.contains(step), "{}", error.message);
    }

    let made = act(
        &sandbox,
        WRITER,
        &commit_to(MINE, Some(&theirs), vec![edit]),
    )
    .unwrap();
    assert_eq!(said(&made)["parent"], theirs.as_str());
    let mine = commit_of(&made);
    act(&sandbox, WRITER, &suggest(&mine)).unwrap();
    act(&sandbox, OWNER, &merge(&theirs, &mine)).unwrap();
}

#[test]
fn the_commit_refused_to_someone_who_may_not_push_lands_once_the_owner_sends_it() {
    let (sandbox, theirs) = seeded();
    let commit = commit_to(THEIRS, None, vec![written("README.md", "the team\n")]);
    refused(&sandbox, WRITER, &commit);
    let made = act(&sandbox, OWNER, &commit).unwrap();
    assert_eq!(said(&made)["parent"], theirs.as_str());
}

#[test]
fn a_suggested_change_that_conflicts_merges_once_it_points_at_a_merge_of_the_target() {
    let (sandbox, start) = seeded();
    let committed = |who: &[u8], op: Op| commit_of(&act(&sandbox, who, &op).unwrap());
    let readme = |text: &str| vec![written("README.md", text)];
    let mine = committed(WRITER, commit_to(MINE, Some(&start), readme("the team\n")));
    act(&sandbox, WRITER, &suggest(&mine)).unwrap();
    let theirs = committed(OWNER, commit_to(THEIRS, None, readme("our team\n")));
    let error = refused(&sandbox, OWNER, &merge(&theirs, &mine));
    for step in [mine.as_str(), "ChangeRepoint", "MergeStanding"] {
        assert!(error.message.contains(step), "{}", error.message);
    }

    let settled = CommitArgs {
        merge: Some(theirs.clone()),
        ..commit_args("garden-settled", Some(&mine), readme("our own team\n"))
    };
    let settled = committed(WRITER, Op::Tool(ToolOp::Commit(settled)));
    let repoint = Op::ChangeRepoint {
        repo: THEIRS.into(),
        n: 1,
        from: forge::Revision::Oid(settled.clone()),
    };
    act(&sandbox, WRITER, &repoint).unwrap();
    act(&sandbox, OWNER, &merge(&theirs, &settled)).unwrap();
}

#[test]
fn a_repository_that_is_not_there_has_no_branch_to_start_from() {
    let (sandbox, _) = seeded();
    let files = vec![written("b.txt", "b\n")];
    let error = refused(&sandbox, WRITER, &commit_to(MINE, Some("main"), files));
    assert!(
        error.message.contains("full commit id"),
        "{}",
        error.message
    );
}

#[test]
fn a_change_opens_and_moves_only_to_a_commit_this_forge_holds() {
    let (sandbox, theirs) = seeded();
    let elsewhere = "9f2c1e7ab04d5c36e8f1027a6b3d9c4e5f60718a".repeat(2)[..theirs.len()].to_owned();
    let is_told = |error: program::Error| {
        assert_eq!(error.code, program::code::NOT_FOUND);
        for says in [
            elsewhere.as_str(),
            "commit or push it to a repository here first",
        ] {
            assert!(error.message.contains(says), "{}", error.message);
        }
    };
    is_told(refused(&sandbox, WRITER, &suggest(&elsewhere)));

    let files = vec![written("README.md", "the team\n")];
    let mine = commit_of(&act(&sandbox, WRITER, &commit_to(MINE, Some(&theirs), files)).unwrap());
    act(&sandbox, WRITER, &suggest(&mine)).unwrap();
    let repoint = Op::ChangeRepoint {
        repo: THEIRS.into(),
        n: 1,
        from: forge::Revision::Oid(elsewhere.clone()),
    };
    is_told(refused(&sandbox, WRITER, &repoint));
}

#[test]
fn a_copy_takes_no_change_and_says_where_it_lives() {
    const LIVES: &str = "duck://example-0a1b2c3d/@ducktape-industries/forge/garden";
    let (sandbox, theirs) = seeded();
    let lives_at = |at: Option<&str>| Op::LivesAt {
        repo: THEIRS.into(),
        at: at.map(str::to_owned),
    };
    refused(&sandbox, WRITER, &lives_at(Some(LIVES)));
    let no_link = refused(&sandbox, OWNER, &lives_at(Some("harbor")));
    assert_eq!(no_link.code, program::code::INVALID_INPUT);
    for height in [5, 9] {
        signed_op(&sandbox, OWNER, height, &lives_at(Some(LIVES))).unwrap();
    }
    let asked = Query::Repo {
        repo: THEIRS.into(),
    };
    let Reply::Repo { repo, .. } = abi::decode(&ask(&sandbox, &asked).unwrap()).unwrap() else {
        panic!("Repo answers the repository");
    };
    assert_eq!(repo.repo.last_activity, 5);

    let edit = |text: &str| vec![written("README.md", text)];
    let made = commit_to(MINE, Some(&theirs), edit("the team\n"));
    let mine = commit_of(&act(&sandbox, WRITER, &made).unwrap());
    let pushed = refused(
        &sandbox,
        WRITER,
        &commit_to(THEIRS, None, edit("our team\n")),
    );
    let opened = refused(&sandbox, WRITER, &suggest(&mine));
    assert_eq!(opened.code, program::code::WRONG_STATE);
    for error in [pushed, opened] {
        for says in [LIVES, "## Send a fix to a linked network's repository"] {
            assert!(error.message.contains(says), "{}", error.message);
        }
    }

    act(&sandbox, OWNER, &lives_at(None)).unwrap();
    act(&sandbox, WRITER, &suggest(&mine)).unwrap();
}
