//! What forge holds and what it answers of it: what each object names, and the commits among them.

use crate::common;
use common::story::*;
use common::*;
use gitcore::{Commit, Objects};

fn seeded() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    (rig, story)
}

fn oid(hex: &str) -> Oid {
    Oid::from_hex(Hash::Sha1, hex.as_bytes()).unwrap()
}

fn reaches(rig: &Rig, oids: Vec<Vec<u8>>) -> Result<Vec<Vec<Vec<u8>>>, program::Error> {
    let answer = rig.query(&Query::Reaches { oids })?;
    match abi::decode::<Reply>(&answer).unwrap() {
        Reply::Reaches { children, .. } => Ok(children),
        other => panic!("Reaches answered {other:?}"),
    }
}

#[test]
fn reaches_answers_what_each_object_names_and_nothing_for_one_forge_lacks() {
    let (rig, story) = seeded();
    let feature = oid(&story.feature);
    let body = story.objects.get(&feature).unwrap().unwrap().body;
    let commit = Commit::parse(&body, Hash::Sha1).unwrap();
    let named: Vec<Vec<u8>> = std::iter::once(commit.tree)
        .chain(commit.parents)
        .map(|oid| oid.as_bytes().to_vec())
        .collect();
    let children = reaches(&rig, vec![feature.as_bytes().to_vec(), vec![9; 20]]).unwrap();
    assert_eq!(children, vec![named, Vec::new()]);
}

#[test]
fn reaches_reads_at_most_push_walk_objects() {
    let (rig, story) = seeded();
    let walk = usize::try_from(bounds().push_walk).unwrap();
    let oids = vec![oid(&story.root).as_bytes().to_vec(); walk + 1];
    let refused = reaches(&rig, oids).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

fn a_commit_another_program_holds(rig: &Rig, story: &Story, time: i64) -> Oid {
    let mut objects = MemoryObjects::new(Hash::Sha1);
    let root = story.objects.get(&oid(&story.root)).unwrap().unwrap();
    let tree = Commit::parse(&root.body, Hash::Sha1).unwrap().tree;
    let made = commit(&mut objects, tree, &[oid(&story.root)], time, "Elsewhere");
    let body = objects.get(&made).unwrap().unwrap().body;
    let other = rig.sandbox.forge.exec(MockHost::env("other"));
    let kind = Kind::Commit.as_str();
    other.blob_put(HashKind::Sha1, kind, body).unwrap();
    assert!(!holds(&rig.sandbox, made));
    made
}

#[test]
fn a_change_and_a_review_hold_the_commits_they_stand_on() {
    let (mut rig, story) = seeded();
    let [head, base] = [1, 2].map(|time| a_commit_another_program_holds(&rig, &story, time));
    let opened = Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Oid(head.to_hex()),
        into: b"refs/heads/main".to_vec(),
        title: "From a commit".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    rig.execute(&opened).unwrap();
    assert!(holds(&rig.sandbox, head));
    let review = forge::ReviewDraft {
        commit_oid: head.to_hex(),
        base_oid: Some(base.to_hex()),
        verdict: forge::Verdict::Comment,
        body: "Read against another base".into(),
        comments: Vec::new(),
    };
    let reviewed = Op::ReviewSubmit {
        repo: REPO.into(),
        n: 1,
        review,
    };
    rig.execute(&reviewed).unwrap();
    assert!(holds(&rig.sandbox, base));
}

fn commits(rig: &Rig, packed: bool) -> Vec<forge::HeldCommit> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let query = Query::Commits {
            packed,
            after: after.clone(),
            limit: 2,
        };
        let answer = rig.query(&query).unwrap();
        let (commits, next) = match abi::decode::<Reply>(&answer).unwrap() {
            Reply::Commits { commits, next, .. } => (commits, next),
            other => panic!("Commits answered {other:?}"),
        };
        found.extend(commits);
        match next {
            Some(next) => after = Some(next),
            None => return found,
        }
    }
}

#[test]
fn commits_pages_every_commit_forge_holds_with_its_parents_and_summary() {
    let (rig, story) = seeded();
    let mut held = commits(&rig, false);
    held.extend(commits(&rig, true));
    let feature = held
        .iter()
        .find(|commit| commit.oid == story.feature)
        .expect("feature is held");
    assert_eq!(feature.parents, vec![story.root.clone()]);
    assert_eq!(feature.summary, "Feature");
    for hex in [&story.root, &story.clean, &story.conflict, &story.unrelated] {
        assert!(
            held.iter().any(|commit| &commit.oid == hex),
            "{hex} is held"
        );
    }
}

#[test]
fn commits_takes_a_limit_of_at_least_one() {
    let (rig, _story) = seeded();
    let query = Query::Commits {
        packed: false,
        after: None,
        limit: 0,
    };
    assert_eq!(rig.query(&query).unwrap_err().code, code::INVALID_INPUT);
}
