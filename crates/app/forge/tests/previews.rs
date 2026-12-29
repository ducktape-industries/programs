//! Forge provides labels without exposing change bodies or review history, read the way a view
//! reads them: through forge's own schema, page by page.
use crate::common;
use common::story::*;
use common::*;
use store::things::Thing;

#[test]
fn link_previews_label_change_check_and_missing_targets() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let bytes = rig.execute(&story.open("Feature")).unwrap();
    let forge::OpReply::Change { n, .. } = abi::decode(&bytes).unwrap() else {
        panic!("change")
    };
    let change = vec![REPO.to_owned(), n.to_string()];
    let missing = vec![REPO.to_owned(), "9999".to_owned()];
    let commit = "26607f522099476177a45a8058a93108fba5a84d";
    let check = forge::check_path(REPO, commit, "stable#testflight");
    let file = ["blob", commit, "src", "lib.rs"].map(str::to_owned);
    let line = [&[REPO.to_owned()], &file[..], &["L3".to_owned()]].concat();
    let lines = [&[REPO.to_owned()], &file[..], &["L3-L9".to_owned()]].concat();
    let reader = program::Env {
        height: rig.height,
        ..MockHost::env(forge::PROGRAM)
    };
    let labels = conformance::labels::read::<forge::Forge>(
        &rig.sandbox.forge,
        reader,
        &[
            check.clone(),
            missing.clone(),
            change.clone(),
            line.clone(),
            lines.clone(),
        ],
        1,
    );
    assert_eq!(
        labels,
        vec![
            (change, Some(format!("{REPO} #{n} · Feature · open"))),
            (missing, None),
            (line, Some("lib.rs · L3".to_owned())),
            (lines, Some("lib.rs · L3-L9".to_owned())),
            (check, Some(format!("{REPO} 26607f5 · stable#testflight"))),
        ]
    );
}

#[test]
fn a_repository_and_what_moves_in_it_each_say_what_they_are_before_the_first_dot() {
    let rig = Rig::start(bounds(), HashKind::Sha1);
    let below_commit = "/commit/26607f522099476177a45a8058a93108fba5a84d";
    let label = |below: &str| {
        let path: Vec<String> = below.split('/').map(str::to_owned).collect();
        let reader = program::Env {
            height: rig.height,
            ..MockHost::env(forge::PROGRAM)
        };
        let paths = std::slice::from_ref(&path);
        let mut said =
            conformance::labels::read::<forge::Forge>(&rig.sandbox.forge, reader, paths, 1);
        said.remove(0).1
    };
    let labels = [
        ("", REPO.to_owned()),
        (
            "/ref/refs/tags/not-made-yet",
            format!("tag not-made-yet in {REPO}"),
        ),
        ("/ref/refs/heads/main", format!("branch main in {REPO}")),
        (
            "/ref/refs/heads/t-7/links",
            format!("branch t-7/links in {REPO}"),
        ),
        (
            "/ref/refs/notes/build",
            format!("refs/notes/build in {REPO}"),
        ),
        ("/ref", format!("branches and tags in {REPO}")),
        ("/ref/refs/heads", format!("branches in {REPO}")),
        ("/ref/refs/tags", format!("tags in {REPO}")),
        (below_commit, format!("{REPO} 26607f5")),
    ];
    for (below, said) in labels {
        assert_eq!(label(&format!("{REPO}{below}")), Some(said), "{below}");
        assert_eq!(label(&format!("nowhere{below}")), None, "{below}");
    }
}

#[test]
fn a_link_into_a_change_leads_to_its_line_and_one_to_anything_else_to_its_repositorys() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Feature")).unwrap();
    let reader = program::Env {
        height: rig.height,
        ..MockHost::env(forge::PROGRAM)
    };
    let paths: [&[&str]; 7] = [
        &[REPO, "change", "1"],
        &[REPO, "change", "1", "4"],
        &[REPO, "1"],
        &[REPO, "commit", "26607f522099476177a45a8058a93108fba5a84d"],
        &[REPO, "change", "9999"],
        &["nowhere"],
        &[],
    ];
    let said = conformance::things::of::<forge::Forge>(&rig.sandbox.forge, reader, &paths);
    let change = Thing::named(forge::change_path(REPO, 1), format!("{REPO} · #1 Feature")).found();
    let repo = Thing::named(vec![REPO.to_owned()], REPO).found();
    let expected = [
        Some(change.clone()),
        Some(change.clone()),
        Some(change),
        Some(repo),
        None,
        None,
        Some(Thing::default()),
    ];
    assert_eq!(said, expected);
}
