//! A name given to a forge_* tool reads as git reads it: a branch, else a tag, and one the repository
//! has as neither is refused by that name.
use crate::common;
use common::*;

use forge::RefMove;
use forge::tool::{CommitArgs, FileArg, LogArgs, ReposArgs, ToolOp, ToolQuery, ToolSaid};
use program::implements::Called;
use serde_json::Value;

const REPO: &str = "orchard";
const PROFILE: &str = "acme/profile";

fn commit(content: &str, from: Option<&str>, branch: Option<&str>) -> Op {
    Op::Tool(ToolOp::Commit(CommitArgs {
        repo: REPO.into(),
        branch: branch.map(str::to_owned),
        from: from.map(str::to_owned),
        merge: None,
        files: vec![FileArg {
            path: "trees.txt".into(),
            content: Some(content.into()),
            source: None,
            executable: None,
            edits: None,
            copy: None,
            blob: None,
        }],
        remove: None,
        message: content.into(),
        base: None,
        snapshot: None,
    }))
}

fn made(output: &[u8]) -> Value {
    let said: ToolSaid = abi::decode(output).unwrap();
    serde_json::from_str(&said.json).unwrap()
}

fn read(sandbox: &MemorySandbox, asked: ToolQuery) -> Result<Value, program::Error> {
    Ok(said(&ask(sandbox, &Query::Tool(asked))?))
}

fn said(answer: &[u8]) -> Value {
    match abi::decode::<Reply>(answer).unwrap() {
        Reply::Tool { json, .. } => serde_json::from_str(&json).unwrap(),
        other => panic!("{other:?}"),
    }
}

fn log(sandbox: &MemorySandbox, rev: &str) -> Result<Value, program::Error> {
    let asked = ToolQuery::Log(LogArgs {
        repo: REPO.into(),
        rev: Some(rev.into()),
        limit: None,
        cursor: None,
    });
    read(sandbox, asked)
}

fn grown_since_v1() -> (MemorySandbox, String, String) {
    let sandbox = founded_under_ownership();
    let first = made(&act(&sandbox, OWNER, &commit("pears\n", None, None)).unwrap());
    let first = first["commit"].as_str().unwrap().to_owned();
    let tag = Op::Receive {
        repo: REPO.into(),
        pack: None,
        shallow: Vec::new(),
        refs: vec![RefMove {
            name: b"refs/tags/v1".to_vec(),
            old: None,
            new: Some(first.clone()),
        }],
    };
    act(&sandbox, OWNER, &tag).unwrap();
    let next = made(&act(&sandbox, OWNER, &commit("apples\n", None, None)).unwrap());
    let next = next["commit"].as_str().unwrap().to_owned();
    (sandbox, first, next)
}

#[test]
fn a_tag_is_read_by_its_name_alone_unless_a_branch_has_it() {
    let (sandbox, first, next) = grown_since_v1();
    assert_eq!(log(&sandbox, "v1").unwrap()["tip"], first.as_str());
    assert_eq!(log(&sandbox, "main").unwrap()["tip"], next.as_str());

    let again = commit("plums\n", Some("v1"), Some("v1"));
    let branch = made(&act(&sandbox, OWNER, &again).unwrap());
    assert_eq!(branch["parent"], first.as_str());
    assert_eq!(log(&sandbox, "v1").unwrap()["tip"], branch["commit"]);
}

#[test]
fn a_name_that_is_neither_is_refused_by_that_name() {
    let (sandbox, _, _) = grown_since_v1();
    let refused = log(&sandbox, "v2").unwrap_err();
    assert_eq!(refused.code, program::code::NOT_FOUND);
    assert!(
        refused
            .message
            .contains("no branch and no tag named v2: the query Refs"),
        "{}",
        refused.message
    );
}

#[test]
fn a_page_of_repositories_gives_the_steps_that_set_a_computer_up_as_the_guide_has_them() {
    let sandbox = founded_under_ownership();
    let page = read(&sandbox, ToolQuery::Repos(ReposArgs { cursor: None })).unwrap();
    let said = page["on_a_computer"].as_str().unwrap();
    let guide = include_str!("../README.md");
    for step in [
        "rm -f git-remote-duck git-duck",
        "chmod 755 git-remote-duck; ln -sf git-remote-duck git-duck",
        "git config --global duck.<network>.node <node-url>",
    ] {
        assert!(said.contains(step), "{said}");
        assert!(guide.contains(step), "{step}");
    }
}

fn set_up_where_the_profile_names(site: Option<&'static str>) -> String {
    use profile_trait::{Op as Asks, PUBLISHER, Query as Asked, Reply as Answer};
    let sandbox = founded_under_ownership();
    let profile = move |_: Env, asked: &[u8]| {
        let Some(Asked::Entries { names }) = Called::opened::<Asks, Asked>(asked) else {
            panic!("forge asks the profile only its entries");
        };
        assert_eq!(names, [PUBLISHER]);
        let named = site.map(|site| profile_trait::Value::Text(site.into()));
        Ok(abi::encode(&Answer::Entries(vec![named])))
    };
    let mut state = sandbox.forge.borrow_mut();
    state.siblings.insert(PROFILE.into(), Box::new(profile));
    drop(state);
    let env = Env {
        roles: MockHost::roles_with(profile_trait::NAME, PROFILE),
        ..MockHost::env(forge::PROGRAM)
    };
    let asked = Query::Tool(ToolQuery::Repos(ReposArgs { cursor: None }));
    let page = said(&Forge::answer(&sandbox.forge.query(env), asked).unwrap());
    page["on_a_computer"].as_str().unwrap().to_owned()
}

#[test]
fn whoever_clones_is_led_to_the_release_of_whoever_the_network_gets_ducktape_from() {
    let here = set_up_where_the_profile_names(Some("https://ducktape.example.org"));
    let release = "https://ducktape.example.org/ducktape/release.json";
    assert!(here.contains(release), "{here}");
    assert!(!here.contains("ducktape.industries"), "{here}");
    let unnamed = set_up_where_the_profile_names(None);
    let ours = "https://ducktape.industries/ducktape/release.json";
    assert!(unnamed.contains(ours), "{unnamed}");
}
