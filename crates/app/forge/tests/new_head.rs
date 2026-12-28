//! forge tells its watchers each new head of an open change and each edit: a push to its branch,
//! a repoint and a rebase each name the head they make and who moved it, a push to a branch the
//! change left names nothing, and an edit names the reviewers it adds.

use crate::common;
use common::story::*;
use common::*;
use forge::{OpReply, Watched};

fn opened(rig: &mut Rig, reviewers: Vec<Principal>) -> u64 {
    let open = Op::ChangeOpen {
        repo: REPO.into(),
        from: reference("feature"),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: "The author's body.".into(),
        reviewers,
    };
    let OpReply::Change { n, .. } = abi::decode(&rig.execute(&open).unwrap()).unwrap() else {
        panic!("an open answers Change")
    };
    n
}

fn heads(rig: &Rig, n: u64) -> Vec<(String, Option<Principal>)> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Head {
                n: told, head, by, ..
            } if told == n => Some((head, by)),
            _ => None,
        })
        .collect()
}

fn edits(rig: &Rig, n: u64) -> Vec<Vec<Principal>> {
    rig.sandbox
        .heard()
        .into_iter()
        .filter_map(|event| match event {
            Watched::Edited { n: told, asked, .. } if told == n => Some(asked),
            _ => None,
        })
        .collect()
}

fn asked(n: u64, reviewers: &[u64]) -> Op {
    Op::ChangeEdit {
        repo: REPO.into(),
        n,
        title: None,
        body: None,
        reviewers: Some(reviewers.iter().copied().map(Principal::Account).collect()),
    }
}

#[test]
fn a_push_to_a_changes_branch_tells_its_new_head_and_who_pushed_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut story = Story::pushed(&mut rig);
    let n = opened(&mut rig, vec![Principal::Account(2)]);
    let tip = story.push_follow_up(&mut rig, "more.txt", b"more\n");
    let first = (tip, Some(Principal::Account(1)));
    assert_eq!(heads(&rig, n), std::slice::from_ref(&first));
    rig.sandbox
        .list_writers(TESTER, REPO, &[Principal::Account(2)])
        .unwrap();
    rig.actor = b"reviewer".to_vec();
    let next = story.push_follow_up(&mut rig, "again.txt", b"again\n");
    assert_eq!(heads(&rig, n), [first, (next, Some(Principal::Account(2)))]);
}

#[test]
fn a_repoint_and_a_rebase_tell_the_head_they_make() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let mut story = Story::pushed(&mut rig);
    let n = opened(&mut rig, vec![Principal::Account(2)]);
    let repoint = Op::ChangeRepoint {
        repo: REPO.into(),
        n,
        from: reference("conflict"),
    };
    rig.execute(&repoint).unwrap();
    let repointed = (story.conflict.clone(), Some(Principal::Account(1)));
    assert_eq!(heads(&rig, n), std::slice::from_ref(&repointed));
    story.push_follow_up(&mut rig, "more.txt", b"more\n");
    assert_eq!(
        heads(&rig, n),
        std::slice::from_ref(&repointed),
        "a push to the branch it left tells nothing"
    );
    let rebase = Op::Rebase {
        repo: REPO.into(),
        n,
        onto: reference("clean"),
        expected_head: story.conflict.clone(),
    };
    let OpReply::Rebased { oid, .. } = abi::decode(&rig.execute(&rebase).unwrap()).unwrap() else {
        panic!("a rebase answers Rebased")
    };
    assert_eq!(
        heads(&rig, n),
        [repointed, (oid, Some(Principal::Account(1)))]
    );
}

#[test]
fn an_edit_tells_the_reviewers_it_adds() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    Story::pushed(&mut rig);
    let n = opened(&mut rig, Vec::new());
    rig.execute(&asked(n, &[2])).unwrap();
    rig.execute(&asked(n, &[2, 4])).unwrap();
    rig.execute(&asked(n, &[2, 4])).unwrap();
    assert_eq!(
        edits(&rig, n),
        [
            vec![Principal::Account(2)],
            vec![Principal::Account(4)],
            Vec::new()
        ]
    );
}
