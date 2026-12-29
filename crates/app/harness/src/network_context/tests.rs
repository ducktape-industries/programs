use ::program::BlobId;

use super::notices::{changes, whole};
use super::{ContextPiece as Piece, ContextTold as Told};
use crate::wire::notice::notice_words;

fn piece(section: &str, key: &str, text: &str) -> Piece {
    Piece {
        section: section.into(),
        key: key.into(),
        text: text.into(),
    }
}

fn told(tree: u8, pieces: Vec<Piece>) -> Told {
    Told {
        root: "/shared/network".into(),
        tree: BlobId::Sha256([tree; 32]),
        pieces,
        entry_folders: vec![("Agents".into(), "/shared/network/agents".into())],
    }
}

#[test]
fn the_whole_context_lists_each_section_and_asks_an_agent_without_an_entry_to_write_one() {
    let now = told(
        1,
        vec![
            piece("Network", "", "What this network is."),
            piece("Agents", "17", "chief (account 17): runs the board."),
        ],
    );
    let said = notice_words(&whole(&now, Some(17)).unwrap());
    assert!(said.contains("## Network\nWhat this network is."), "{said}");
    assert!(
        said.contains("## Agents\n- chief (account 17): runs the board."),
        "{said}"
    );
    assert!(!said.contains("missing"), "{said}");
    let unlisted = notice_words(&whole(&now, Some(21)).unwrap());
    assert!(
        unlisted.contains("write /shared/network/agents/21.md"),
        "{unlisted}"
    );
}

#[test]
fn a_context_that_lists_nothing_is_not_told() {
    let mut now = told(1, Vec::new());
    assert!(
        whole(&now, Some(21)).is_some(),
        "an entry is still asked for"
    );
    assert!(
        whole(&now, None).is_none(),
        "a light agent is asked for none"
    );
    now.entry_folders.clear();
    assert!(whole(&now, Some(21)).is_none());
}

#[test]
fn a_changed_context_tells_only_what_changed_and_nothing_when_its_words_are_the_same() {
    let before = told(
        1,
        vec![
            piece("Network", "", "What this network is."),
            piece("Agents", "17", "chief (account 17): runs the board."),
            piece("Agents", "21", "tech (account 21): builds."),
        ],
    );
    let after = told(
        2,
        vec![
            piece("Network", "", "What this network is."),
            piece(
                "Agents",
                "17",
                "chief (account 17): runs the board and routes jobs.",
            ),
        ],
    );
    let said = notice_words(&changes(&before, &after).expect("something changed"));
    assert!(!said.contains("What this network is."), "{said}");
    assert!(
        said.contains("- Agents: chief (account 17): runs the board and routes jobs."),
        "{said}"
    );
    assert!(
        said.contains("- removed from Agents: tech (account 21): builds."),
        "{said}"
    );
    let same_words = told(3, before.pieces.clone());
    assert_eq!(changes(&before, &same_words), None);
}

#[test]
fn a_name_in_a_section_leads_from_the_contexts_folder_whether_written_whole_or_not() {
    let within = |named: &str| super::read::within("/a/net", named);
    for named in ["rules.md", "/a/net/rules.md", "/rules.md"] {
        assert_eq!(within(named), "/a/net/rules.md", "{named}");
    }
    assert_eq!(within("/a/network/rules.md"), "/a/net/a/network/rules.md");
}

#[test]
fn a_context_names_the_light_agents_it_leaves_out() {
    use super::read::{Untold, untold};
    let sections = "\n[[section]]\nname = \"Rules\"\nfile = \"rules.md\"\n";
    let says = |line: &str| untold(&format!("{line}{sections}"));
    assert!(matches!(says(""), Ok(Untold::Nobody)));
    assert!(matches!(
        says("untold = \"light\""),
        Ok(Untold::EveryLightOne)
    ));
    assert!(matches!(says("untold = [12, 30]"), Ok(Untold::These(these)) if these == [12, 30]));
    for unread in ["untold = \"all\"", "untold = 12", "untold = [\"Rosa\"]"] {
        assert!(says(unread).is_err(), "{unread}");
    }
}
