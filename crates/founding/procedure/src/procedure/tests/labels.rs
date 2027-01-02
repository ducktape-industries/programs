//! The first day's words send a founder to a button by the label it shows, in English and in Korean.
//! A view that words one otherwise is named here, with the sentence that has to follow it. A label that
//! goes on, as in "Updates from {from} come" or "Follow the progress note", names no button.
//! No English sentence of them begins with a network's name.

use std::collections::BTreeMap;

const SHOWN: [(&str, &[&str]); 13] = [
    ("app/approvals/view", &["Approve"]),
    ("app/conversations/view", &["Open thread"]),
    (
        "system/crosspond/view",
        &[
            "Ask to connect",
            "Connect…",
            "Copy it here",
            "Copy one here…",
            "Crosspond",
            "Direct messages",
            "Disconnect",
            "Disconnect…",
            "Get what’s new",
            "Its name here",
            "Its name there",
            "Messages",
            "Open the channel",
            "Repositories",
            "Who can connect",
        ],
    ),
    (
        "app/harness/view",
        &[
            "Agents",
            "AI accounts",
            "Conversations",
            "Edit…",
            "Save",
            "Set up the team",
        ],
    ),
    (
        "system/identity/members-view",
        &[
            "Copy invite link",
            "Invite someone…",
            "Make invite",
            "Members",
            "Open DM",
            "Withdraw invite",
        ],
    ),
    (
        "app/model/view",
        &[
            "Add an account…",
            "API key",
            "Continue",
            "Provider",
            "Ready",
        ],
    ),
    ("system/valset/network-view", &["Members", "Updates from"]),
    ("system/halo/node-view", &["Computers", "Your computers"]),
    ("app/release/view", &["Automatic", "Follow"]),
    (
        "app/sidebar/view",
        &[
            "Desk",
            "Direct Messages",
            "Folders",
            "New folder",
            "Resources",
        ],
    ),
    (
        "app/updates/software-view",
        &["Choose where it runs", "Software"],
    ),
    (
        "lib/screens/switch-card",
        &["Get what’s new", "Turn off", "Turn on"],
    ),
    ("lib/screens/vote-view", &["Open Approvals"]),
];

fn worded(at: &str) -> Vec<[String; 2]> {
    let path = format!("{}/{at}/pack/ko.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let pack: BTreeMap<String, [String; 2]> =
        serde_json::from_slice(&text).unwrap_or_else(|error| panic!("{path}: {error}"));
    pack.into_values().collect()
}

fn names(said: &str, label: &str) -> bool {
    let goes_on = [" {", " the ", " **"];
    let mut found = said.match_indices(label);
    found.any(|(at, _)| {
        let rest = &said[at + label.len()..];
        !goes_on.iter().any(|next| rest.starts_with(next))
    })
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

/// A network's name is lower case, so a sentence that begins with one reads as a slip.
#[test]
fn no_english_sentence_begins_with_a_networks_name() {
    for [english, _] in worded(".") {
        for name in ["{network}", "{linked}"] {
            for (at, _) in english.match_indices(name) {
                let before = &english[..at];
                let begins = [". ", "? ", "! ", "\n", "- "];
                let begins = begins.iter().any(|end| before.ends_with(end));
                assert!(
                    !begins & !before.is_empty(),
                    "{name} begins one in {english}"
                );
            }
        }
    }
}
