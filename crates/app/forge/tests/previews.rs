//! Forge provides labels without exposing change bodies or review history, read the way a view
//! reads them: through forge's own schema, page by page.
use crate::common;
use common::story::*;
use common::*;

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
