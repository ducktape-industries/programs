use crate::common;
use common::story::*;
use common::*;
use forge::{CheckState, Principal};

const CONTEXT: &str = "interfaces#schema";

fn squash(story: &Story) -> Op {
    Op::SquashMerge {
        repo: REPO.into(),
        into: b"refs/heads/main".to_vec(),
        from: reference("feature"),
        expected_into: story.root.clone(),
        expected_from: story.feature.clone(),
        message: Some("Checked delivery".into()),
        change: None,
    }
}

fn report(rig: &mut Rig, story: &Story, actor: &[u8], state: CheckState) {
    rig.actor = actor.to_vec();
    rig.execute(&Op::Status {
        repo: REPO.into(),
        commit: story.feature.clone(),
        context: CONTEXT.into(),
        state,
        url: None,
    })
    .unwrap();
    rig.actor = TESTER.to_vec();
}

fn require(reporter: Principal, required: bool) -> Op {
    Op::RequireStatus {
        repo: REPO.into(),
        context: CONTEXT.into(),
        reporter,
        required,
    }
}

fn required(rig: &mut Rig) -> Vec<(String, Principal)> {
    let query = Query::StatusRequired {
        repo: REPO.into(),
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::StatusRequired { page, .. } => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_squash_refuses_while_a_status_is_required_whatever_the_source_carries() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let checker = rig.principal(b"talker");
    rig.execute(&require(checker, true)).unwrap();
    rig.refused(&squash(&story));
    report(&mut rig, &story, b"talker", CheckState::Passed);
    let refused = rig.refused(&squash(&story));
    assert!(refused.message.contains("MergeAsk"), "{}", refused.message);
}

#[test]
fn a_status_required_of_root_is_refused_since_no_account_could_ever_report_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    Story::pushed(&mut rig);
    let refused = rig.refused(&require(Principal::Root, true));
    assert!(
        refused.message.contains("identity's Who"),
        "{}",
        refused.message
    );
    assert_eq!(required(&mut rig), Vec::new());
    rig.execute(&require(Principal::Root, false)).unwrap();
}

#[test]
fn the_requirement_is_the_settings_writers_and_reads_back() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let checker = rig.principal(b"talker");
    rig.actor = b"reviewer".to_vec();
    rig.refused(&require(checker.clone(), true));
    rig.actor = TESTER.to_vec();
    rig.execute(&require(checker.clone(), true)).unwrap();
    assert_eq!(
        required(&mut rig),
        vec![(CONTEXT.to_owned(), checker.clone())]
    );
    rig.execute(&require(checker, false)).unwrap();
    assert!(required(&mut rig).is_empty());
    rig.execute(&squash(&story)).unwrap();
}
