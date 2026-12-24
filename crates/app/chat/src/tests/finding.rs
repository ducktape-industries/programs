//! Rooms found by the words of their name and by how their id starts, the same before the rooms
//! opened earlier are noted as after.
use super::*;
use crate::finding::BY_NAME;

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
    for word in BY_NAME.all(&ctx).unwrap() {
        BY_NAME.remove(&ctx, &word);
    }
    ctx.delete(b"by-name-noted".to_vec());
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
fn a_renamed_room_is_found_by_its_new_name_alone_and_an_archived_one_by_none() {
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
