//! Prune deletes a prefix's refs whose work landed, never the head, protected branches or the
//! branches open changes have as source or target; Retarget points the open changes into one
//! branch at another.

use crate::common;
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

fn squash_merged(rig: &mut Rig, story: &Story, n: u64) {
    rig.execute(&Op::SquashMerge {
        repo: REPO.into(),
        into: b"refs/heads/main".to_vec(),
        from: reference("feature"),
        expected_into: story.root.clone(),
        expected_from: story.feature.clone(),
        message: None,
        change: Some(n),
    })
    .unwrap();
}

#[test]
fn prune_deletes_only_landed_refs_and_keeps_the_head_protected_and_open_ones() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/landed", &story.root);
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
    let stays = [
        "refs/heads/main",
        "refs/heads/feature",
        "refs/heads/clean",
        "refs/heads/conflict",
        "refs/heads/unrelated",
    ];
    for kept in stays {
        assert!(left.iter().any(|name| name == kept), "{kept} stays");
    }
    assert!(
        !left.iter().any(|name| name == "refs/heads/landed"),
        "a branch the head reaches goes"
    );
    assert!(left.iter().any(|name| name.starts_with("refs/tags/")));
}

fn merged_while_another_change_holds_the_branch(rig: &mut Rig, story: &Story) {
    let n = opened(rig, "feature", "main");
    let holder = opened(rig, "feature", "clean");
    squash_merged(rig, story, n);
    assert!(refs(rig).iter().any(|name| name == "refs/heads/feature"));
    rig.execute(&Op::ChangeClose {
        repo: REPO.into(),
        n: holder,
    })
    .unwrap();
}

#[test]
fn prune_deletes_a_branch_still_at_the_head_its_change_merged() {
    let (mut rig, story) = seeded();
    merged_while_another_change_holds_the_branch(&mut rig, &story);
    rig.execute(&prune(b"refs/heads/", 100)).unwrap();
    assert!(!refs(&rig).iter().any(|name| name == "refs/heads/feature"));
}

#[test]
fn prune_keeps_a_branch_that_moved_after_its_change_merged() {
    let (mut rig, mut story) = seeded();
    merged_while_another_change_holds_the_branch(&mut rig, &story);
    story.push_follow_up(&mut rig, "later.txt", b"later\n");
    rig.execute(&prune(b"refs/heads/", 100)).unwrap();
    assert!(refs(&rig).iter().any(|name| name == "refs/heads/feature"));
}

#[test]
fn a_page_that_runs_out_of_reads_hands_the_rest_to_the_next() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/landed", &story.root);
    let tight = Bounds {
        push_walk: 3,
        ..bounds()
    };
    Forge::init(&rig.sandbox.exec(rig.height), &abi::encode(&tight)).unwrap();
    let mut after = None;
    let mut pages = 0;
    loop {
        let op = Op::Prune {
            repo: REPO.into(),
            prefix: b"refs/heads/".to_vec(),
            after,
            limit: 100,
        };
        after = abi::decode::<Option<Vec<u8>>>(&rig.execute(&op).unwrap()).unwrap();
        pages += 1;
        if after.is_none() || pages > 64 {
            break;
        }
    }
    assert_eq!(after, None, "the pages end");
    let left = refs(&rig);
    let stays = [
        "refs/heads/main",
        "refs/heads/feature",
        "refs/heads/clean",
        "refs/heads/conflict",
        "refs/heads/unrelated",
    ];
    for kept in stays {
        assert!(left.iter().any(|name| name == kept), "{kept} stays");
    }
    assert!(!left.iter().any(|name| name == "refs/heads/landed"));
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

#[test]
fn a_page_of_retarget_moves_that_many_however_many_changes_came_before() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/dev", &story.root);
    let into_main = opened(&mut rig, "conflict", "main");
    let first = opened(&mut rig, "feature", "dev");
    let second = opened(&mut rig, "clean", "dev");
    let retarget = |from: &str, into: &str| Op::Retarget {
        repo: REPO.into(),
        from: from.as_bytes().to_vec(),
        into: into.as_bytes().to_vec(),
        after: None,
        limit: 1,
    };
    let page = rig.execute(&retarget("refs/heads/dev", "refs/heads/main"));
    let next: Option<Vec<u8>> = abi::decode(&page.unwrap()).unwrap();
    assert!(next.is_some());
    assert_eq!(target_of(&rig, first), "refs/heads/main");
    assert_eq!(target_of(&rig, second), "refs/heads/dev");
    common::line::settle(&mut rig);
    for n in [into_main, first, second] {
        assert_eq!(target_of(&rig, n), "refs/heads/main");
    }
    let to_itself = rig.refused(&retarget("refs/heads/dev", "refs/heads/dev"));
    assert_eq!(to_itself.code, program::code::INVALID_INPUT);
}

#[test]
fn one_change_goes_into_another_branch_by_its_number() {
    let (mut rig, story) = seeded();
    branch_at(&mut rig, "refs/heads/dev", &story.root);
    let moved = opened(&mut rig, "feature", "dev");
    let stays = opened(&mut rig, "clean", "dev");
    let into = |branch: &str| Op::ChangeRetarget {
        repo: REPO.into(),
        n: moved,
        into: branch.as_bytes().to_vec(),
    };
    let missing = rig.refused(&into("refs/heads/gone"));
    assert_eq!(missing.code, program::code::NOT_FOUND);
    let output = rig.execute(&into("refs/heads/main")).unwrap();
    let answer: OpReply = abi::decode(&output).unwrap();
    assert!(matches!(answer, OpReply::Change { n, .. } if n == moved));
    assert_eq!(target_of(&rig, moved), "refs/heads/main");
    assert_eq!(target_of(&rig, stays), "refs/heads/dev");
}
