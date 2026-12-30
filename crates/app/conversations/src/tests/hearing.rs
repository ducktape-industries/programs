//! The hearing rule: a resource program's hearing hook makes its owner hear every top-level post
//! at the resource and its parts, until it chooses otherwise there; a poster hears by mentions.
use super::*;
use crate::{Hearer, Hears, Level, Notices, PageRequest, PageResponse};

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
}

#[test]
fn without_a_hearing_hook_the_owner_hears_no_untagged_post() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let heard = post_at(&mut talk, &BO, block("5"), "five");
    assert!(!heard.contains(&1));
}

#[test]
fn a_top_level_poster_hears_by_mentions_as_anyone_does() {
    let mut talk = hearing_by_default();
    post_at(&mut talk, &CY, block("5"), "five");
    let heard = post_at(&mut talk, &BO, block("6"), "six");
    assert!(!heard.contains(&3));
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
    let heard = post_at(&mut talk, &BO, block("5"), "five");
    assert!(!heard.contains(&1));
}

#[test]
fn an_agent_hears_its_direct_room_whole_whatever_it_chose_and_a_person_as_they_chose() {
    for (cut, cut_for_a_person) in [
        (Notices::Mentions, Hears::Mentions),
        (Notices::Off, Hears::Off),
    ] {
        let mut talk = hearing_by_default();
        for (owner, hears) in [(AGENT, Hears::Whole), (1, cut_for_a_person)] {
            let direct = talk.open_dm(owner, 2);
            talk.ok(
                &Principal::Account(owner),
                Op::SetNotices {
                    resource: room(&direct),
                    notices: Some(cut),
                },
            );
            let asked = Query::Hears {
                resource: room(&direct),
                accounts: vec![owner],
            };
            assert_eq!(talk.ask(asked), Reply::Hears(vec![(owner, hears)]));
            let heard = post_at(&mut talk, &BO, at(&direct, None), &direct);
            assert_eq!(heard.contains(&owner), hears == Hears::Whole, "{cut:?}");
        }
    }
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

#[test]
fn members_answers_the_accounts_the_resources_program_counts_and_every_one_without_a_hook() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let asked = || Query::Members {
        resource: room(GENERAL),
        accounts: vec![3, 1, 2],
    };
    assert_eq!(talk.ask(asked()), Reply::Members(vec![3, 1, 2]));
    talk.ok(
        &ROOM_PROGRAM,
        Op::RegisterMembers {
            members: rooms::members_tags(),
        },
    );
    assert_eq!(talk.ask(asked()), Reply::Members(vec![1]));
}

#[test]
fn register_members_comes_from_a_program() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.refused(
        &ADA,
        Op::RegisterMembers {
            members: rooms::members_tags(),
        },
    );
}

#[test]
fn hears_answers_each_accounts_own_choice_over_the_places_default() {
    let mut talk = hearing_by_default();
    talk.ok(
        &CY,
        Op::Listen {
            resource: room(GENERAL),
            listening: true,
        },
    );
    talk.ok(
        &BO,
        Op::SetNotices {
            resource: room(GENERAL),
            notices: Some(Notices::Off),
        },
    );
    let asked = Query::Hears {
        resource: room(GENERAL),
        accounts: vec![1, 2, 3, 4],
    };
    let heard = vec![
        (1, Hears::Whole),
        (2, Hears::Off),
        (3, Hears::Listens),
        (4, Hears::Unchosen),
    ];
    assert_eq!(talk.ask(asked), Reply::Hears(heard));
}

#[test]
fn hearers_answer_the_owner_hearing_whole_then_each_listener_a_page_at_a_time() {
    let mut talk = hearing_by_default();
    talk.ok(
        &CY,
        Op::Listen {
            resource: room(GENERAL),
            listening: true,
        },
    );
    let asked = |after| Query::Hearers {
        resource: room(GENERAL),
        page: PageRequest {
            after,
            limit: Some(1),
        },
    };
    let Reply::Hearers(first) = talk.ask(asked(None)) else {
        panic!("hearers answer Hearers");
    };
    let owner = Hearer {
        account: 1,
        hears: Hears::Whole,
        listening: true,
    };
    assert_eq!(first.items, vec![owner]);
    let Reply::Hearers(second) = talk.ask(asked(first.next)) else {
        panic!("hearers answer Hearers");
    };
    let listener = Hearer {
        account: 3,
        hears: Hears::Listens,
        listening: true,
    };
    assert_eq!(second.items, vec![listener]);
    assert_eq!(second.next, None);
}

#[test]
fn a_page_of_hearers_reads_its_own_followers_however_many_follow() {
    let talk = hearing_by_default();
    {
        let ctx = talk.store.exec(MockHost::env(crate::PROGRAM));
        for account in 100..200 {
            crate::state::FOLLOWING.insert(&ctx, &(room(GENERAL).key(), account));
        }
    }
    talk.store.borrow_mut().work = ::program::Work::default();
    let asked = |after| Query::Hearers {
        resource: room(GENERAL),
        page: PageRequest {
            after,
            limit: Some(3),
        },
    };
    let Reply::Hearers(first) = talk.ask(asked(None)) else {
        panic!("hearers answer Hearers");
    };
    let heard = |page: &PageResponse<Hearer>| -> Vec<(u64, bool)> {
        let each = page.items.iter();
        each.map(|hearer| (hearer.account, hearer.listening))
            .collect()
    };
    assert_eq!(heard(&first), [(1, true), (100, false), (101, false)]);
    assert!(talk.store.borrow().work.scanned < 10);
    let Reply::Hearers(second) = talk.ask(asked(first.next)) else {
        panic!("hearers answer Hearers");
    };
    assert_eq!(heard(&second), [(102, false), (103, false), (104, false)]);
}

#[test]
fn nameable_without_a_naming_hook_answers_this_networks_accounts_alone() {
    let talk = Talk::with_room(Posting::Anyone);
    let afar = identity_contract::FOREIGN | 5;
    let asked = Query::Nameable {
        resource: room(GENERAL),
        accounts: vec![3, afar, 1],
    };
    assert_eq!(talk.ask(asked), Reply::Nameable(vec![3, 1]));
}
