//! Forge provides labels without exposing change bodies or review history.
mod common;
use common::story::*;
use common::*;

#[test]
fn link_previews_label_change_and_missing_targets() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let bytes = rig.execute(&story.open("Feature")).unwrap();
    let forge::OpReply::Change { n, .. } = abi::decode(&bytes).unwrap() else {
        panic!("change")
    };
    let query = Query::LinkPreviews {
        paths: vec![
            vec![REPO.into(), n.to_string()],
            vec![REPO.into(), "9999".into()],
        ],
        page: store::PageRequest::first(2),
    };
    let Reply::LinkPreviews(page) = abi::decode(&rig.query(&query).unwrap()).unwrap() else {
        panic!("preview")
    };
    assert_eq!(
        page.items[0].1.as_deref(),
        Some(format!("{REPO} #{n} · Feature · open").as_str())
    );
    assert!(page.items[1].1.is_none());
}
