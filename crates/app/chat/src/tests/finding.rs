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
    ctx.delete(b"by-name-whole".to_vec());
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
        let found = page.items.iter().map(|link| link.read().unwrap());
        links.extend(found.map(|link| [link.address, link.name, link.beside]));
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
    chat.store.identity(identity_contract::mock::Roster {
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
