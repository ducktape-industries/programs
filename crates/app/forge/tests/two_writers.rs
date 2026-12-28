//! Two people at one repository or one change, or one person twice: neither puts back what the other
//! chose, what stands already is done once and told once, and whoever comes second and is refused
//! reads who was first.
use crate::common;
use common::line::*;
use common::story::*;
use common::*;
use forge::{CheckState, MergeWay, OpReply, Verdict};
use identity_contract::mock::Profiles as _;

const SECOND: &[u8] = b"reviewer";
const CLEAN: &[u8] = b"refs/heads/clean";

fn opened() -> (Rig, Story) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    for (number, name) in [(1, "Ada"), (2, "Grace")] {
        rig.sandbox.chain.profile(identity_contract::Profile {
            number,
            name: name.into(),
            kind: identity_contract::Kind::User,
        });
    }
    let writers = [Principal::Account(2)];
    rig.sandbox.list_writers(TESTER, REPO, &writers).unwrap();
    let settings = forge::settings_key(REPO);
    rig.sandbox.list_on(TESTER, &settings, &writers).unwrap();
    rig.execute(&story.open("Parser")).unwrap();
    (rig, story)
}

fn by_the_second(rig: &mut Rig, op: &Op) -> Vec<u8> {
    rig.actor = SECOND.to_vec();
    let done = rig.execute(op);
    rig.actor = TESTER.to_vec();
    done.unwrap_or_else(|refused| panic!("{op:?}: {refused:?}"))
}

fn record(rig: &Rig) -> forge::Change {
    let Reply::Change { change, .. } = abi::decode(&rig.query(&change(1)).unwrap()).unwrap() else {
        panic!("Change answers Change");
    };
    change
}

fn settings(rig: &Rig) -> Settings {
    let asked = rig.query(&Query::Repo { repo: REPO.into() }).unwrap();
    let Reply::Repo { repo, .. } = abi::decode(&asked).unwrap() else {
        panic!("Repo answers Repo");
    };
    repo.repo.settings
}

fn settings_edit(head: Option<&[u8]>, force: Option<bool>, delete: Option<bool>) -> Op {
    Op::SettingsEdit {
        repo: REPO.into(),
        head: head.map(<[u8]>::to_vec),
        allow_force: force,
        allow_delete: delete,
    }
}

fn close() -> Op {
    Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    }
}

fn leave() -> Op {
    Op::MergeLeave {
        repo: REPO.into(),
        n: 1,
    }
}

fn delete_clean(story: &Story) -> Op {
    Op::DeleteBranch {
        repo: REPO.into(),
        branch: CLEAN.to_vec(),
        expected: story.clean.clone(),
    }
}

fn squash(story: &Story, message: Option<&str>) -> Op {
    Op::SquashMerge {
        repo: REPO.into(),
        into: MAIN.to_vec(),
        from: reference("feature"),
        expected_into: story.root.clone(),
        expected_from: story.feature.clone(),
        message: message.map(str::to_owned),
        change: Some(1),
    }
}

#[test]
fn two_people_who_change_different_settings_both_keep_theirs() {
    let (mut rig, _) = opened();

    rig.execute(&settings_edit(None, Some(true), None)).unwrap();
    by_the_second(&mut rig, &settings_edit(Some(CLEAN), None, None));
    by_the_second(&mut rig, &settings_edit(None, None, Some(true)));

    let of_both = Settings {
        head: CLEAN.to_vec(),
        allow_force: true,
        allow_delete: true,
    };
    assert_eq!(settings(&rig), of_both);
}

#[test]
fn a_repository_never_opens_on_a_branch_someone_deleted() {
    let (mut rig, story) = opened();
    by_the_second(&mut rig, &delete_clean(&story));

    let refused = rig.refused(&settings_edit(Some(CLEAN), Some(true), None));

    assert_eq!(refused.code, code::NOT_FOUND);
    assert!(refused.message.contains("refs/heads/clean"), "{refused:?}");
    assert_eq!(settings(&rig), Settings::default(), "nothing of it landed");
}

#[test]
fn what_someone_did_already_is_done_once_and_told_once() {
    let (mut rig, story) = opened();
    let archive = Op::Archive {
        repo: REPO.into(),
        archived: true,
    };
    for op in [delete_clean(&story), close(), archive] {
        rig.execute(&op).unwrap();
        let (told, stands) = (rig.sandbox.heard(), record(&rig));

        by_the_second(&mut rig, &op);

        assert_eq!(rig.sandbox.heard(), told, "{op:?}");
        assert_eq!(record(&rig), stands, "{op:?}");
    }
}

#[test]
fn asking_for_what_stands_is_judged_as_the_op_is() {
    let (mut rig, _) = opened();
    rig.execute(&close()).unwrap();
    rig.actor = STRANGER.to_vec();
    assert_eq!(rig.refused(&close()).code, code::UNAUTHORIZED);
}

#[test]
fn one_decision_sent_twice_is_one_review_and_a_comment_is_always_a_new_one() {
    let (mut rig, story) = opened();
    let said = |verdict| review(&story.feature, &story.root, verdict);
    let id_of = |output: Vec<u8>| match abi::decode(&output).unwrap() {
        OpReply::Review { id, .. } => id,
        other => panic!("{other:?}"),
    };

    let approved = by_the_second(&mut rig, &said(Verdict::Approve));
    let told = rig.sandbox.heard();
    let again = by_the_second(&mut rig, &said(Verdict::Approve));

    assert_eq!((id_of(approved), id_of(again)), (1, 1));
    assert_eq!(rig.sandbox.heard(), told);
    assert_eq!(record(&rig).verdicts.approve, 1);

    for id in [2, 3] {
        let comment = by_the_second(&mut rig, &said(Verdict::Comment));
        assert_eq!(id_of(comment), id);
    }
    let after_them = by_the_second(&mut rig, &said(Verdict::Approve));
    assert_eq!(id_of(after_them), 4, "said again after something else");
}

#[test]
fn requiring_what_is_required_keeps_the_tested_squash() {
    let (mut rig, story) = opened();
    let reporter = require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
    let tested = staged(&rig);

    let again = Op::RequireStatus {
        repo: REPO.into(),
        context: MERGE.into(),
        reporter,
        required: true,
    };
    by_the_second(&mut rig, &again);

    assert_eq!(staged(&rig), tested);
    settle(&mut rig);
    assert_eq!(staged_events(&rig), [(1, tested.commit)]);
}

#[test]
fn a_second_ask_keeps_the_place_and_one_after_the_landing_answers_it() {
    let (mut rig, story) = opened();
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);
    let place = line(&rig);
    let commit = staged(&rig).commit;

    rig.actor = SECOND.to_vec();
    let again = asked(&mut rig, 1, &story.feature);

    assert!(matches!(again, OpReply::Change { n: 1, .. }), "{again:?}");
    assert_eq!(line(&rig), place);
    assert_eq!(staged_events(&rig), [(1, commit.clone())]);

    report(&mut rig, &commit, CheckState::Passed);
    rig.actor = SECOND.to_vec();
    let landed = asked(&mut rig, 1, &story.feature);
    let OpReply::Merged { oid, .. } = landed else {
        panic!("{landed:?}");
    };
    assert_eq!(oid, commit);
    assert_eq!(merged(&rig), [(1, commit)]);
}

#[test]
fn a_merge_that_comes_second_answers_the_first_and_one_with_words_of_its_own_is_refused() {
    let (mut rig, story) = opened();
    let landing = |output: &[u8]| match abi::decode(output).unwrap() {
        OpReply::Merged { oid, .. } => oid,
        other => panic!("{other:?}"),
    };

    let first = by_the_second(&mut rig, &squash(&story, None));
    let second = rig.execute(&squash(&story, None)).unwrap();

    assert_eq!(landing(&second), landing(&first));
    assert_eq!(merged(&rig), [(1, landing(&first))]);
    for op in [squash(&story, Some("Land the parser")), close(), leave()] {
        let refused = rig.refused(&op);
        assert_eq!(refused.code, code::WRONG_STATE, "{op:?}");
        let who = "change 1 was merged by Grace already";
        assert!(refused.message.contains(who), "{refused:?}");
    }
}

#[test]
fn what_comes_after_a_close_is_refused_naming_who_closed_it() {
    let (mut rig, story) = opened();
    by_the_second(&mut rig, &close());
    let rebase = Op::Rebase {
        repo: REPO.into(),
        n: 1,
        onto: reference("clean"),
        expected_head: story.feature.clone(),
    };
    let repoint = Op::ChangeRepoint {
        repo: REPO.into(),
        n: 1,
        from: reference("clean"),
    };
    let merges = [squash(&story, None), merge_ask(1, &story.feature)];

    for op in merges.into_iter().chain([rebase, repoint]) {
        let refused = rig.refused(&op);
        assert_eq!(refused.code, code::WRONG_STATE, "{op:?}");
        let who = "change 1 was closed by Grace already";
        assert!(refused.message.contains(who), "{refused:?}");
    }
}

#[test]
fn a_merge_of_a_change_whose_ends_moved_says_where_it_goes_now() {
    let (mut rig, story) = opened();
    let repoint = Op::ChangeRepoint {
        repo: REPO.into(),
        n: 1,
        from: reference("clean"),
    };
    rig.execute(&repoint).unwrap();

    let refused = rig.refused(&squash(&story, None));

    assert_eq!(refused.code, code::INVALID_INPUT);
    let now = "change 1 merges refs/heads/clean into refs/heads/main";
    assert!(refused.message.contains(now), "{refused:?}");
}

#[test]
fn who_takes_a_change_out_of_its_line_is_named_and_the_next_one_tells_nobody() {
    let (mut rig, story) = opened();
    require_merge(&mut rig);
    asked(&mut rig, 1, &story.feature);

    by_the_second(&mut rig, &leave());
    rig.execute(&leave()).unwrap();

    let why = "Grace took it out of the merge line".to_owned();
    assert_eq!(left(&rig), [(1, why)]);
}

#[test]
fn a_change_in_its_line_still_waits_and_lands_once_its_branch_is_deleted() {
    let (mut rig, story) = opened();
    require_merge(&mut rig);
    rig.execute(&settings_edit(None, None, Some(true))).unwrap();
    asked(&mut rig, 1, &story.feature);
    let commit = staged(&rig).commit;
    let feature = Oid::from_hex(Hash::Sha1, &story.feature).unwrap();
    let gone = Hash::Sha1.zero();
    rig.execute(&Op::Push {
        repo: REPO.into(),
        request: push_request(&[(feature, gone, "refs/heads/feature")]),
        pack: None,
    })
    .unwrap();

    assert_eq!(merge_standing(&rig, 1).way, MergeWay::Waiting);
    report(&mut rig, &commit, CheckState::Passed);
    assert_eq!(merged(&rig), [(1, commit)]);
}
