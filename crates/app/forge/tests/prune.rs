//! Prune deletes a prefix's refs but the head, protected branches and the branches open changes
//! have as source or target; Retarget points the open changes into one branch at another.

mod common;
use common::story::*;
use common::*;
use forge::OpReply;

fn seeded() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    (rig, story)
}

fn prune(prefix: &[u8], limit: u64) -> Op {
    Op::Prune {
        repo: REPO.into(),
        prefix: prefix.to_vec(),
        after: None,
        limit,
    }
}

fn refs(rig: &Rig) -> Vec<String> {
    let ctx = rig.sandbox.reads(rig.height);
    forge::tables::REFS
        .scan(&ctx, forge::tables::REFS.prefix_of(&REPO.to_owned()))
        .unwrap()
        .into_iter()
        .map(|((_, name), _)| String::from_utf8(name).unwrap())
        .collect()
}

fn opened(rig: &mut Rig, from: &str, into: &str) -> u64 {
    let op = Op::ChangeOpen {
        repo: REPO.into(),
        from: reference(from),
        into: format!("refs/heads/{into}").into_bytes(),
        title: format!("{from} into {into}"),
        body: String::new(),
        reviewers: Vec::new(),
    };
    let OpReply::Change { n, .. } = abi::decode(&rig.execute(&op).unwrap()).unwrap() else {
        panic!("a change")
    };
    n
}

fn target_of(rig: &Rig, n: u64) -> String {
    let ctx = rig.sandbox.reads(rig.height);
    let change = forge::tables::CHANGES
        .get(&ctx, &(REPO.to_owned(), n))
        .unwrap()
        .unwrap();
    String::from_utf8(change.into).unwrap()
}

fn branch_at(rig: &mut Rig, name: &str, at: &str) {
    let at = Oid::from_hex(Hash::Sha1, at.as_bytes()).unwrap();
    let request = push_request(&[(Hash::Sha1.zero(), at, name)]);
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request,
        pack: None,
    })
    .unwrap();
}

#[test]
fn prune_keeps_the_head_protected_branches_and_open_sources() {
    let (mut rig, _story) = seeded();
    opened(&mut rig, "feature", "main");
    rig.execute(&Op::Protect {
        repo: REPO.into(),
        branch: b"refs/heads/clean".to_vec(),
        protected: true,
    })
    .unwrap();
    let next = rig.execute(&prune(b"refs/heads/", 100)).unwrap();
    assert_eq!(abi::decode::<Option<Vec<u8>>>(&next).unwrap(), None);
    let left = refs(&rig);
    for kept in ["refs/heads/main", "refs/heads/feature", "refs/heads/clean"] {
        assert!(left.iter().any(|name| name == kept), "{kept} stays");
    }
    for gone in ["refs/heads/conflict", "refs/heads/unrelated"] {
        assert!(!left.iter().any(|name| name == gone), "{gone} goes");
    }
    assert!(left.iter().any(|name| name.starts_with("refs/tags/")));
}

#[test]
fn prune_of_tags_leaves_every_branch() {
    let (mut rig, _story) = seeded();
    let branches = |names: &[String]| {
        names
            .iter()
            .filter(|name| name.starts_with("refs/heads/"))
            .count()
    };
    let before = branches(&refs(&rig));
    rig.execute(&prune(b"refs/tags/", 100)).unwrap();
    let left = refs(&rig);
    assert!(!left.iter().any(|name| name.starts_with("refs/tags/")));
    assert_eq!(branches(&left), before);
}

#[test]
fn a_full_page_of_prune_answers_where_the_next_starts() {
    let (mut rig, _story) = seeded();
    let next = rig.execute(&prune(b"refs/heads/", 1)).unwrap();
    assert!(abi::decode::<Option<Vec<u8>>>(&next).unwrap().is_some());
}

#[test]
fn prune_takes_only_a_ref_name_start() {
    let (mut rig, _story) = seeded();
    let refused = rig.refused(&prune(b"heads/", 100));
    assert_eq!(refused.code, program::code::INVALID_INPUT);
}

#[test]
fn retarget_moves_only_the_open_changes_into_its_branch() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/dev", &story.root);
    let into_dev = opened(&mut rig, "feature", "dev");
    let closed = opened(&mut rig, "clean", "dev");
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: closed,
    })
    .unwrap();
    let into_main = opened(&mut rig, "conflict", "main");
    let retarget = Op::Retarget {
        repo: REPO.into(),
        from: b"refs/heads/dev".to_vec(),
        into: b"refs/heads/main".to_vec(),
        after: None,
        limit: 100,
    };
    let next = rig.execute(&retarget).unwrap();
    assert_eq!(abi::decode::<Option<Vec<u8>>>(&next).unwrap(), None);
    assert_eq!(target_of(&rig, into_dev), "refs/heads/main");
    assert_eq!(target_of(&rig, closed), "refs/heads/dev");
    assert_eq!(target_of(&rig, into_main), "refs/heads/main");
}

#[test]
fn retarget_onto_a_missing_branch_is_refused() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/dev", &story.root);
    let refused = rig.refused(&Op::Retarget {
        repo: REPO.into(),
        from: b"refs/heads/dev".to_vec(),
        into: b"refs/heads/gone".to_vec(),
        after: None,
        limit: 100,
    });
    assert_eq!(refused.code, program::code::NOT_FOUND);
}

#[test]
fn prune_keeps_a_branch_an_open_change_targets_until_it_is_retargeted() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/dev", &story.root);
    opened(&mut rig, "feature", "dev");
    rig.execute(&prune(b"refs/heads/dev", 100)).unwrap();
    assert!(refs(&rig).iter().any(|name| name == "refs/heads/dev"));
    rig.execute(&Op::Retarget {
        repo: REPO.into(),
        from: b"refs/heads/dev".to_vec(),
        into: b"refs/heads/main".to_vec(),
        after: None,
        limit: 100,
    })
    .unwrap();
    rig.execute(&prune(b"refs/heads/dev", 100)).unwrap();
    let left = refs(&rig);
    assert!(!left.iter().any(|name| name == "refs/heads/dev"));
    assert!(left.iter().any(|name| name == "refs/heads/feature"));
}

#[test]
fn a_branch_an_open_change_targets_is_not_deleted() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/dev", &story.root);
    let n = opened(&mut rig, "feature", "dev");
    let delete = Op::DeleteBranch {
        repo: REPO.into(),
        branch: b"refs/heads/dev".to_vec(),
        expected: story.root.clone(),
    };
    let refused = rig.refused(&delete);
    assert_eq!(refused.code, program::code::WRONG_STATE);
    assert!(
        refused.message.contains(&format!("#{n}")),
        "{}",
        refused.message
    );
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n,
    })
    .unwrap();
    rig.execute(&delete).unwrap();
    assert!(!refs(&rig).iter().any(|name| name == "refs/heads/dev"));
}
