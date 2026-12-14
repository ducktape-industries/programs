//! The trees views send, kept under `trees/*.json`: each written and checked by its view's own test
//! from the frame it lowers, and drawn by the app's host in its tests, so both halves hold one tree.
use crate::Frame;

pub const ALL: &[(&str, &str)] = &[
    (
        "pages-comments-open",
        include_str!("../trees/pages-comments-open.json"),
    ),
    (
        "conversation-fitting",
        include_str!("../trees/conversation-fitting.json"),
    ),
    (
        "conversation-fitting-long",
        include_str!("../trees/conversation-fitting-long.json"),
    ),
];

pub fn tree(name: &str) -> Result<Frame, String> {
    let (_, json) = ALL
        .iter()
        .find(|(kept, _)| *kept == name)
        .ok_or_else(|| format!("no tree `{name}`"))?;
    serde_json::from_str(json).map_err(|error| format!("tree `{name}`: {error}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_kept_tree_reads_as_a_whole_frame() {
        for (name, _) in super::ALL {
            let frame = super::tree(name).unwrap_or_else(|error| panic!("{error}"));
            assert!(frame.root.is_some(), "{name} holds a tree");
            assert!(!frame.styles.is_empty(), "{name} holds the styles it names");
        }
    }
}
