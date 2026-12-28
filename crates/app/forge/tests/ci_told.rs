//! What forge tells the program in the role `ci`: where code arrived, never what a check said, and a
//! refusal that leaves forge's write, said on the commit it was about.
use crate::common;
use common::sandbox::CHECKS;
use common::story::*;
use common::*;
use forge::{CheckState, CommitStatus, Principal, Watched};

const FORGE_ACCOUNT: u64 = 900;

fn rig() -> Rig {
    Rig::start_on(MemorySandbox::with_checks(), bounds(), HashKind::Sha1)
}

fn statuses(rig: &Rig, commit: &str) -> Vec<CommitStatus> {
    let query = Query::Statuses {
        repo: REPO.into(),
        commit: commit.into(),
        page: PageRequest::default(),
    };
    match abi::decode::<Reply>(&rig.query(&query).unwrap()).unwrap() {
        Reply::Statuses { page, .. } => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ci_hears_a_push_and_a_change_and_not_what_a_check_said() {
    let mut rig = rig();
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Teach")).unwrap();
    let said = Op::Status {
        repo: REPO.into(),
        commit: story.feature.clone(),
        context: "ci.toml#build".into(),
        state: CheckState::Passed,
        url: None,
    };
    let checks = Origin::Program(CHECKS.into());
    rig.sandbox
        .chain
        .submit(checks, forge::PROGRAM, &said)
        .unwrap();

    let told = rig.sandbox.told_to_checks();
    let main_moved = |event: &Watched| matches!(event, Watched::Moved { reference, .. } if reference == b"refs/heads/main");
    assert!(told.iter().any(main_moved), "{told:?}");
    assert!(
        matches!(told.last(), Some(Watched::Opened { n: 1, head, .. }) if *head == story.feature),
        "{told:?}"
    );
    let of_a_status = |event: &Watched| matches!(event, Watched::Status { .. });
    assert!(rig.sandbox.heard().iter().any(of_a_status));
}

#[test]
fn a_push_ci_refuses_lands_and_the_refusal_is_said_on_its_commit() {
    let mut rig = rig();
    rig.sandbox.checks_refuse_all();

    let story = Story::pushed(&mut rig);

    let landed = refs_of(&rig.sandbox, REPO)["refs/heads/main"].clone();
    assert_eq!(landed, story.root);
    let said = statuses(&rig, &landed);
    let said: Vec<_> = (said.into_iter())
        .map(|status| (status.reporter, status.context, status.state))
        .collect();
    let refusal = "ci refused this commit: it is broken".to_owned();
    let of_forge = Principal::Account(FORGE_ACCOUNT);
    assert_eq!(said, [(of_forge, refusal, CheckState::Errored)]);
}

#[test]
fn a_network_with_no_program_in_the_role_takes_a_push_and_says_nothing_of_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    assert!(rig.sandbox.told_to_checks().is_empty());
    assert!(statuses(&rig, &story.root).is_empty());
}
