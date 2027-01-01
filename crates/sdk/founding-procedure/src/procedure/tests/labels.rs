//! The first day's words send a founder to a button by the label it shows, in English and in Korean.
//! A view that words one otherwise is named here, with the sentence that has to follow it. A label that
//! goes on with a value, as in "Updates from {from} come", names no button.

use std::collections::BTreeMap;

const SHOWN: [(&str, &[&str]); 12] = [
    ("app/approvals-view", &["Approve", "Decline"]),
    (
        "app/crosspond-view",
        &["Connect…", "Crosspond", "Disconnect…", "Who can connect"],
    ),
    (
        "app/harness-view",
        &["Agents", "AI accounts", "Set up the team"],
    ),
    (
        "app/members-view",
        &[
            "Members",
            "Edit status",
            "Clear status",
            "Invite someone…",
            "Make invite",
        ],
    ),
    ("app/network-view", &["Members", "Updates from"]),
    (
        "app/node-view",
        &[
            "Add a computer",
            "Change",
            "Make full node invite",
            "Make invite",
            "Nodes",
            "Your computers",
        ],
    ),
    ("app/release-view", &["Automatic", "Follow"]),
    (
        "app/settings-view",
        &["Add a device…", "Change photo…", "Profile and keys"],
    ),
    ("app/sidebar-view", &["Resources"]),
    ("app/software-view", &["Choose where it runs", "Software"]),
    (
        "app/task-view",
        &["Brief", "Details", "Done", "Mark done", "Who does it"],
    ),
    ("sdk/json-render", &["Send as you"]),
];

fn worded(at: &str) -> Vec<[String; 2]> {
    let path = format!("{}/{at}/pack/ko.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let pack: BTreeMap<String, [String; 2]> =
        serde_json::from_slice(&text).unwrap_or_else(|error| panic!("{path}: {error}"));
    pack.into_values().collect()
}

fn names(said: &str, label: &str) -> bool {
    let mut found = said.match_indices(label);
    found.any(|(at, _)| !said[at + label.len()..].starts_with(" {"))
}

#[test]
fn the_words_name_each_button_as_its_view_does() {
    let ours = worded(".");
    for (view, labels) in SHOWN {
        let theirs = worded(&format!("../../{view}"));
        for label in labels {
            let shown = theirs.iter().find(|[english, _]| english == label);
            let [_, korean] = shown.unwrap_or_else(|| panic!("{view} shows no {label}"));
            let mut naming = ours.iter().filter(|[english, _]| names(english, label));
            let first = naming.next();
            assert!(first.is_some(), "no sentence names {label}");
            for [_, said] in first.into_iter().chain(naming) {
                assert!(said.contains(korean), "{said} calls {korean} otherwise");
            }
        }
    }
}
