//! Rooms found by the words of their name and by how their id starts, the same before the rooms
//! opened earlier are noted as after.
use ::program::within::Sealed;

use super::*;
use crate::finding::{ARCHIVED_BY_NAME, BY_NAME};

fn found(chat: &Chat, starts: &str, limit: u64) -> (Vec<String>, bool) {
    let asked = Query::RoomsNamed {
        starts: starts.into(),
        page: PageRequest::first(limit),
    };
    ids(chat.ask(asked))
}

fn under(chat: &Chat, starts: &str) -> Vec<String> {
    let asked = Query::RoomsUnder {
        starts: starts.into(),
        page: PageRequest::every(),
    };
    ids(chat.ask(asked)).0
}

fn ids(reply: Reply) -> (Vec<String>, bool) {
    let Reply::RoomNames(page) = reply else {
        panic!("a search of rooms answers RoomNames");
    };
    let more = page.next.is_some();
    (page.items.into_iter().map(|room| room.id).collect(), more)
}

fn named(id: &str, name: &str) -> Op {
    Op::CreateChannel {
        channel_id: id.into(),
        name: name.into(),
        post_policy: PostPolicy::Open,
    }
}

fn a_few_rooms() -> Chat {
    let mut chat = Chat::default();
    chat.ok(&ADA, named("r1", "Release notes"));
    chat.ok(&ADA, named("r2", "notes-of-old"));
    chat.ok(&ADA, named("team-a", "Team A"));
    chat.ok(&ADA, named("team-b", "Team B"));
    let direct = Op::CreateDmChannel {
        counterpart: 2,
        name: "notes with bo".into(),
    };
    chat.ok(&ADA, direct);
    chat
}

fn as_before_the_index(chat: &Chat) {
    let ctx = chat.store.exec(MockHost::env(crate::PROGRAM));
    for by_name in [BY_NAME, ARCHIVED_BY_NAME] {
        for word in by_name.all(&ctx).unwrap() {
            by_name.remove(&ctx, &word);
        }
    }
    ctx.delete(b"by-name-whole".to_vec());
    ctx.delete(b"archived-by-name-whole".to_vec());
}

#[test]
fn a_room_is_found_by_any_word_of_its_name_and_by_how_its_id_starts() {
    let chat = a_few_rooms();
    let answers = |chat: &Chat| {
        [
            found(chat, "NOT", 10).0,
            found(chat, "team", 10).0,
            found(chat, "elease", 10).0,
            under(chat, "team-"),
            under(chat, "tea"),
            under(chat, "x"),
        ]
    };
    let expected = [
        vec!["r1", "r2"],
        vec!["team-a", "team-b"],
        vec![],
        vec!["team-a", "team-b"],
        vec!["team-a", "team-b"],
        vec![],
    ];
    assert_eq!(answers(&chat), expected);
    as_before_the_index(&chat);
    assert_eq!(answers(&chat), expected);
    let ctx = chat.store.exec(MockHost::env(crate::PROGRAM));
    while !crate::finding::note_page(&ctx, 2).unwrap() {}
    assert_eq!(answers(&chat), expected);
}

#[test]
fn a_renamed_room_is_found_by_its_new_name_alone_and_an_archived_one_by_no_finder_of_rooms() {
    let mut chat = a_few_rooms();
    let renamed = Op::RenameChannel {
        channel_id: "r1".into(),
        name: "Launch".into(),
    };
    chat.ok(&ADA, renamed);
    assert_eq!(found(&chat, "release", 10).0, Vec::<String>::new());
    assert_eq!(found(&chat, "laun", 10).0, ["r1"]);
    let archived = Op::SetChannelArchived {
        channel_id: "r1".into(),
        archived: true,
    };
    chat.ok(&ADA, archived);
    assert_eq!(found(&chat, "laun", 10).0, Vec::<String>::new());
    assert_eq!(under(&chat, "r1"), Vec::<String>::new());
}

#[test]
fn a_search_reads_the_rooms_it_answers_however_many_there_are() {
    let mut chat = a_few_rooms();
    for n in 0..40 {
        chat.ok(&ADA, named(&format!("x{n}"), &format!("other {n}")));
    }
    let ctx = chat.store.exec(MockHost::env(crate::PROGRAM));
    while !crate::finding::note_page(&ctx, 50).unwrap() {}
    chat.store.borrow_mut().work = ::program::Work::default();
    assert_eq!(found(&chat, "team", 1), (vec!["team-a".to_owned()], true));
    let work = chat.store.borrow().work;
    assert!(work.gets + work.scanned <= 8, "{work:?}");
}

fn links(chat: &Chat, who: &Principal, text: &str, limit: u64) -> Vec<[String; 3]> {
    let mut links = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::LinksFound(::store::found::LinksFound {
            text: text.into(),
            page: PageRequest::resume(after, limit),
        });
        let ctx = chat.store.query(chat.env(signer(who), None));
        let Reply::LinksFound(page) = crate::Chat::query(&ctx, asked).unwrap() else {
            panic!("LinksFound answers links");
        };
        for link in page.items.iter().map(|link| link.read().unwrap()) {
            let is_put_away = link.by == ::store::found::FoundBy::NamePutAway;
            assert_eq!(is_put_away, link.beside == "Archived", "{}", link.name);
            links.push([link.address, link.name, link.beside]);
        }
        after = page.next;
        if after.is_none() {
            return links;
        }
    }
}

#[test]
fn whoever_looks_for_a_name_finds_rooms_and_then_the_direct_rooms_they_have_by_whom_with() {
    let mut chat = a_few_rooms();
    let keys = (1..=7u64).map(|number| (number.to_be_bytes().to_vec(), number));
    let profiles = roster().into_iter().map(|p| (p.number, p));
    chat.store.identity(identity_role::mock::Roster {
        keys: keys.collect(),
        profiles: profiles.collect(),
    });
    chat.ok(&ADA, named("r3", "주간회의실"));
    chat.ok(&ADA, named("r4", "Ask user2 here"));
    let row = |id: &str, name: &str, beside: &str| {
        let address = ducklink::path(crate::PROGRAM, &[id]).unwrap();
        [address, name.to_owned(), beside.to_owned()]
    };
    let room = row("r4", "Ask user2 here", "");
    let direct = row("dm-1-2", "user2", "Direct message");
    for limit in [1, 20] {
        assert_eq!(
            links(&chat, &ADA, "회의", limit),
            [row("r3", "주간회의실", "")]
        );
        assert_eq!(
            links(&chat, &ADA, "user", limit),
            [room.clone(), direct.clone()]
        );
        assert_eq!(
            links(&chat, &CY, "user", limit),
            std::slice::from_ref(&room)
        );
        assert_eq!(links(&chat, &ADA, "bo", limit), Vec::<[String; 3]>::new());
    }
}

fn by_the_trait(chat: &Chat, asked: rooms_trait::Query) -> rooms_trait::Reply {
    let sealed = Sealed::of::<rooms_trait::Op>(&asked).bytes();
    ::program::query::<crate::Chat>(&chat.reads(), &sealed).unwrap();
    abi::decode(&chat.store.take_response()).unwrap()
}

#[test]
fn the_trait_finds_rooms_by_how_their_name_begins_or_by_how_their_id_does() {
    let chat = a_few_rooms();
    let found = |starts: &str, by| {
        let asked = rooms_trait::Query::Named {
            starts: starts.into(),
            by,
            page: PageRequest::every(),
        };
        match by_the_trait(&chat, asked) {
            rooms_trait::Reply::Rooms(rooms) => {
                let ids = rooms.items.into_iter().map(|room| room.id);
                ids.collect::<Vec<String>>()
            }
            other => panic!("Named answers rooms: {other:?}"),
        }
    };
    assert_eq!(found("release", rooms_trait::By::Name), ["r1"]);
    assert!(found("r", rooms_trait::By::Id).contains(&"r2".to_owned()));
    assert!(found("release", rooms_trait::By::Id).is_empty());
    assert_eq!(found("team-", rooms_trait::By::Id), under(&chat, "team-"));
}

#[test]
fn a_direct_room_is_told_by_the_trait_to_be_of_the_two_in_it_alone() {
    let chat = a_few_rooms();
    let directs = |account| {
        let asked = rooms_trait::Query::Directs {
            account,
            page: PageRequest::every(),
        };
        match by_the_trait(&chat, asked) {
            rooms_trait::Reply::Directs(rooms) => rooms.items,
            other => panic!("Directs answers rooms: {other:?}"),
        }
    };
    assert_eq!(directs(1).len(), 1);
    assert_eq!(directs(1), directs(2));
    assert!(directs(3).is_empty());
}

#[test]
fn whoever_looks_for_a_name_finds_an_archived_room_last_and_marked_until_it_is_opened_again() {
    let mut chat = a_few_rooms();
    let keys = (1..=7u64).map(|number| (number.to_be_bytes().to_vec(), number));
    let profiles = roster().into_iter().map(|p| (p.number, p));
    chat.store.identity(identity_role::mock::Roster {
        keys: keys.collect(),
        profiles: profiles.collect(),
    });
    let archive = |archived| Op::SetChannelArchived {
        channel_id: "r1".into(),
        archived,
    };
    let row = |id: &str, name: &str, beside: &str| {
        let address = ducklink::path(crate::PROGRAM, &[id]).unwrap();
        [address, name.to_owned(), beside.to_owned()]
    };
    let of_old = row("r2", "notes-of-old", "");
    chat.ok(&ADA, archive(true));
    let expected = [of_old.clone(), row("r1", "Release notes", "Archived")];
    for limit in [1, 20] {
        assert_eq!(links(&chat, &ADA, "notes", limit), expected);
        assert_eq!(links(&chat, &CY, "notes", limit), expected);
    }
    as_before_the_index(&chat);
    assert_eq!(links(&chat, &ADA, "notes", 1), expected);
    let ctx = chat.store.exec(MockHost::env(crate::PROGRAM));
    while !crate::finding::note_page(&ctx, 2).unwrap() {}
    assert_eq!(links(&chat, &ADA, "notes", 1), expected);
    while !crate::finding::note_archived_page(&ctx, 2).unwrap() {}
    assert_eq!(links(&chat, &ADA, "notes", 1), expected);

    chat.ok(&ADA, archive(false));
    let opened = [row("r1", "Release notes", ""), of_old];
    assert_eq!(links(&chat, &ADA, "notes", 20), opened);
}

#[test]
fn a_page_over_archived_rooms_ends_with_the_room_that_brings_its_rows() {
    const LETTERS: usize = 40;
    let mut chat = a_few_rooms();
    for nth in 0..10 {
        let channel_id = format!("old-{nth}");
        chat.ok(&ADA, named(&channel_id, &"가".repeat(LETTERS)));
        let archived = Op::SetChannelArchived {
            channel_id,
            archived: true,
        };
        chat.ok(&ADA, archived);
    }
    let rows = |chat: &Chat| {
        let ctx = chat.store.exec(MockHost::env(crate::PROGRAM));
        ARCHIVED_BY_NAME.all(&ctx).unwrap().len()
    };
    let every = rows(&chat);
    assert_eq!(every, 10 * LETTERS);
    as_before_the_index(&chat);
    let ctx = chat.store.exec(MockHost::env(crate::PROGRAM));
    let most = crate::upgrade::NAME_ROWS_A_PAGE;
    let mut held = 0;
    while !crate::finding::note_archived_page(&ctx, most).unwrap() {
        let wrote = rows(&chat) - held;
        assert!(wrote < most + LETTERS, "one page wrote {wrote} rows");
        held += wrote;
    }
    assert_eq!(rows(&chat), every);
}
