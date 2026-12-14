//! The trees view-wire keeps (`crates/sdk/view-wire/trees/*.json`): a view's test holds the frame it
//! lowers, its lists at revision 0, to the one kept under its name, which `VIEW_TREES_WRITE=1` writes.
use std::path::{Path, PathBuf};

use super::TestAppContext;
use crate::wire::{Frame, Node};

fn kept_at(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../view-wire/trees")
        .join(format!("{name}.json"))
}

fn with_lists_unrevised(mut frame: Frame) -> Frame {
    if let Some(root) = frame.root.as_mut() {
        root.for_each_mut(&mut |node| {
            if let Node::List { revision, .. } = node {
                *revision = 0;
            }
        });
    }
    frame
}

pub fn assert_tree_kept(name: &str, cx: &TestAppContext) {
    let lowered = with_lists_unrevised(cx.whole_frame());
    let path = kept_at(name);
    if std::env::var_os("VIEW_TREES_WRITE").is_some() {
        let json = serde_json::to_string(&lowered).expect("a frame writes as JSON");
        std::fs::write(&path, json + "\n").expect("view-wire's trees folder takes it");
        return;
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "no tree kept at {}: {error}; VIEW_TREES_WRITE=1 writes it",
            path.display()
        )
    });
    let kept: Frame = serde_json::from_str(&kept)
        .unwrap_or_else(|error| panic!("{} does not read: {error}", path.display()));
    assert!(
        kept == lowered,
        "the tree `{name}` this view lowers is not the one view-wire keeps: VIEW_TREES_WRITE=1 \
         rewrites {}",
        path.display()
    );
}
