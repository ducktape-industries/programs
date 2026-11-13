//! The picker over a field the rig drives: a name being typed opens it, a pick puts the mention in
//! whole with a space after it, and the menu offers what a name's words start with.
use crate::{MentionChoice, matching_choices};

fn person(label: &str) -> MentionChoice {
    MentionChoice {
        token: format!("<@{}>", label.len()),
        label: label.into(),
        hint: None,
        picture: None,
        offered: true,
        sigil: '@',
        typed: false,
    }
}

#[test]
fn a_name_matches_where_any_of_its_words_starts() {
    let choices = ["Ada Lovelace", "Alan", "bo.k", "qa-mention-b"].map(person);
    let found = |partial: &str| -> Vec<String> {
        matching_choices(&choices, '@', partial)
            .into_iter()
            .map(|choice| choice.label.clone())
            .collect()
    };
    assert_eq!(found("a"), ["Ada Lovelace", "Alan"]);
    assert_eq!(found("love"), ["Ada Lovelace"]);
    assert_eq!(found("k"), ["bo.k"]);
    assert_eq!(found("mention"), ["qa-mention-b"]);
    assert!(found("x").is_empty());
    assert!(matching_choices(&choices, '#', "a").is_empty());
}

#[test]
fn a_choice_not_offered_or_waiting_for_a_letter_stays_out_of_the_menu() {
    let hidden = MentionChoice {
        offered: false,
        ..person("forge")
    };
    let typed = MentionChoice {
        typed: true,
        ..person("work")
    };
    let choices = [hidden, typed];
    assert!(matching_choices(&choices, '@', "f").is_empty());
    assert!(matching_choices(&choices, '@', "").is_empty());
    assert_eq!(matching_choices(&choices, '@', "w").len(), 1);
}

#[test]
fn a_choice_stands_for_its_token_and_a_room_for_its_link_under_any_name() {
    let room = MentionChoice {
        token: "[#general](duck://n/chat/general)".into(),
        sigil: '#',
        ..person("general")
    };
    assert!(room.stands_for("[#general](duck://n/chat/general)"));
    assert!(room.stands_for("[#old](duck://n/chat/general)"));
    assert!(!room.stands_for("[#general](duck://n/chat/other)"));
    assert_eq!(room.shown(), "#general");
    assert_eq!(person("ada").shown(), "@ada");
}
