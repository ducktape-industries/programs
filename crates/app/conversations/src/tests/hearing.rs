//! The hearing rule: a resource program's hearing hook makes its owner hear every top-level post
//! at the resource and its parts, until it chooses otherwise there; a poster hears by mentions.
use super::*;
use crate::{Level, Notices, TopLevel};

fn block(id: &str) -> Address {
    Address::at(room(GENERAL), vec![Part::new("block", id)])
}

fn post_at(talk: &mut Talk, who: &Principal, at: Address, id: &str) -> Vec<u64> {
    talk.ok(
        who,
        Op::Post {
            at,
            message_id: id.into(),
            blocks: parse_message("untagged"),
            in_timeline: false,
        },
    );
    let row = crate::state::MESSAGE_IDS
        .get(&talk.reads(), &id.to_owned())
        .unwrap()
        .unwrap();
    let stored = crate::state::stored(&talk.reads(), &row)
        .unwrap()
        .unwrap()
        .row();
    crate::listen::listeners(&talk.reads(), &stored).unwrap()
}

fn hearing_by_default() -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.ok(
        &ROOM_PROGRAM,
        Op::RegisterHearing {
            hearing: rooms::hearing_tags(),
        },
    );
    talk
}

#[test]
fn the_owner_hears_an_untagged_post_at_a_part_by_default() {
    let mut talk = hearing_by_default();
    let heard = post_at(&mut talk, &BO, block("5"), "five");
    assert!(heard.contains(&1));
    let level = crate::hearing::level(&talk.reads(), 1, &key(GENERAL)).unwrap();
    assert_eq!(level, Level::All);
}

#[test]
fn without_a_hearing_hook_the_owner_hears_no_untagged_post() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let heard = post_at(&mut talk, &BO, block("5"), "five");
    assert!(!heard.contains(&1));
    let level = crate::hearing::level(&talk.reads(), 1, &key(GENERAL)).unwrap();
    assert_eq!(level, Level::Mentions);
}

#[test]
fn a_top_level_poster_hears_by_mentions_as_anyone_does() {
    let mut talk = hearing_by_default();
    post_at(&mut talk, &CY, block("5"), "five");
    let heard = post_at(&mut talk, &BO, block("6"), "six");
    assert!(!heard.contains(&3));
    let level = crate::hearing::level(&talk.reads(), 3, &key(GENERAL)).unwrap();
    assert_eq!(level, Level::Mentions);
}

#[test]
fn stopping_listening_keeps_mentions_and_none_puts_the_default_back() {
    let mut talk = hearing_by_default();
    talk.ok(
        &ADA,
        Op::Listen {
            resource: room(GENERAL),
            listening: false,
        },
    );
    let heard = post_at(&mut talk, &BO, block("5"), "five");
    assert!(!heard.contains(&1));
    talk.ok(
        &ADA,
        Op::SetNotices {
            resource: room(GENERAL),
            notices: None,
        },
    );
    let heard = post_at(&mut talk, &BO, block("6"), "six");
    assert!(heard.contains(&1));
}

#[test]
fn off_is_the_level_an_account_chose_over_the_default() {
    let mut talk = hearing_by_default();
    talk.ok(
        &ADA,
        Op::SetNotices {
            resource: room(GENERAL),
            notices: Some(Notices::Off),
        },
    );
    let level = crate::hearing::level(&talk.reads(), 1, &key(GENERAL)).unwrap();
    assert_eq!(level, Level::Off);
    let heard = post_at(&mut talk, &BO, block("5"), "five");
    assert!(!heard.contains(&1));
}

#[test]
fn register_hearing_comes_from_a_program() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.refused(
        &ADA,
        Op::RegisterHearing {
            hearing: rooms::hearing_tags(),
        },
    );
}

#[test]
fn register_hearing_at_names_the_top_level_and_register_hearing_alone_sets_it_back_to_listeners() {
    let mut talk = hearing_by_default();
    let top_level = |talk: &Talk| crate::hearing::top_level(&talk.reads(), &key(GENERAL)).unwrap();
    assert_eq!(top_level(&talk), TopLevel::Listeners);
    talk.ok(
        &ROOM_PROGRAM,
        Op::RegisterHearingAt {
            hearing: rooms::hearing_tags(),
            top_level: TopLevel::AsThread,
        },
    );
    assert_eq!(top_level(&talk), TopLevel::AsThread);
    let heard = post_at(&mut talk, &BO, block("5"), "five");
    assert!(heard.contains(&1), "the hearing it names still holds");
    talk.ok(
        &ROOM_PROGRAM,
        Op::RegisterHearing {
            hearing: rooms::hearing_tags(),
        },
    );
    assert_eq!(top_level(&talk), TopLevel::Listeners);
    talk.refused(
        &ADA,
        Op::RegisterHearingAt {
            hearing: rooms::hearing_tags(),
            top_level: TopLevel::AsThread,
        },
    );
}

#[test]
fn hearing_answers_what_the_resources_program_states_and_null_without_a_hook() {
    let unstated = Talk::with_room(Posting::Anyone);
    let asked = || Query::Hearing {
        resource: room(GENERAL),
    };
    assert_eq!(unstated.ask(asked()), Reply::Hearing(None));
    let stated = hearing_by_default();
    let owner = crate::Hearing {
        owner: Some(1),
        level: Level::All,
    };
    assert_eq!(stated.ask(asked()), Reply::Hearing(Some(owner)));
}
