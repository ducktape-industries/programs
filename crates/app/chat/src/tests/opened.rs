//! Rooms: every room not archived, others' direct rooms left out, each with its head and the
//! reader's seat, the same before the rooms opened earlier are noted as after.
use super::*;
use crate::dm_channel_id;
use crate::shown::SHOWN;

/// Conversations as chat asks it for heads: each room's as the test set it.
struct Heads;

impl Program for Heads {
    const NAME: &'static str = conversations::PROGRAM;
    type Op = conversations::Op;
    type Query = conversations::Query;
    type Reply = conversations::Reply;

    fn execute(_: &ExecCtx, _: conversations::Op) -> Result<(), ::program::Error> {
        Ok(())
    }

    fn query(
        ctx: &QueryCtx,
        query: conversations::Query,
    ) -> Result<conversations::Reply, ::program::Error> {
        let conversations::Query::Heads { resources } = query else {
            return Err(::program::invalid("only heads are asked here"));
        };
        let heads = resources.into_iter().filter_map(|resource| {
            let head = ctx.get(resource.id.clone().into_bytes())?;
            Some((resource, abi::decode(&head).unwrap()))
        });
        Ok(conversations::Reply::Heads(heads.collect()))
    }
}

fn posted(chat: &Chat, room: &str, head: u64) {
    let kept = MockHost::default();
    let ctx = kept.exec(MockHost::env(conversations::PROGRAM));
    ctx.set(room.as_bytes().to_vec(), abi::encode(&head));
    chat.store.sibling::<Heads>(conversations::PROGRAM, &kept);
}

fn listed(chat: &Chat, reader: Option<&Principal>) -> Vec<(String, bool)> {
    (asked(chat, reader, true).into_iter())
        .map(|room| (room.info.channel.id, room.seated))
        .collect()
}

fn asked(chat: &Chat, reader: Option<&Principal>, heads: bool) -> Vec<crate::Room> {
    let asked = Query::Rooms {
        reader: reader.cloned(),
        page: PageRequest::every(),
        heads,
    };
    let Reply::Rooms(rooms) = chat.ask(asked) else {
        panic!("Rooms answers rooms");
    };
    rooms.items
}

fn archive(id: &str, archived: bool) -> Op {
    Op::SetChannelArchived {
        channel_id: id.into(),
        archived,
    }
}

fn rows(rooms: &[(&str, bool)]) -> Vec<(String, bool)> {
    (rooms.iter())
        .map(|(id, seated)| ((*id).to_owned(), *seated))
        .collect()
}

#[test]
fn a_room_is_listed_until_it_is_archived_and_again_once_it_is_not() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&BO, create("team", PostPolicy::Open));
    let both = rows(&[("general", true), ("team", false)]);
    assert_eq!(listed(&chat, Some(&ADA)), both);
    chat.ok(&ADA, archive("general", true));
    assert_eq!(listed(&chat, Some(&ADA)), rows(&[("team", false)]));
    chat.ok(&ADA, archive("general", false));
    assert_eq!(listed(&chat, Some(&ADA)), both);
    assert_eq!(
        listed(&chat, None),
        rows(&[("general", false), ("team", false)])
    );
}

fn direct(counterpart: u64) -> Op {
    Op::CreateDmChannel {
        counterpart,
        name: "the two of them".into(),
    }
}

fn everything_noted(chat: &mut Chat) {
    while !crate::shown::note_page(&chat.next(&ADA), 50).unwrap() {}
}

fn directs(chat: &Chat, reader: &Principal) -> Vec<String> {
    let asked = Query::Directs {
        reader: reader.clone(),
        page: PageRequest::every(),
    };
    let Reply::RoomNames(rooms) = chat.ask(asked) else {
        panic!("Directs answers rooms by name");
    };
    rooms.items.into_iter().map(|room| room.id).collect()
}

fn rows_read_listing(chat: &Chat, reader: &Principal) -> u64 {
    chat.store.borrow_mut().work = ::program::Work::default();
    let listed = asked(chat, Some(reader), false);
    assert_eq!(listed.len(), 3);
    let work = chat.store.borrow().work;
    work.gets + work.scanned
}

#[test]
fn a_list_reads_no_direct_room_of_others_however_many_there_are() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("team", PostPolicy::Open));
    chat.ok(&BO, direct(1));
    everything_noted(&mut chat);
    let alone = rows_read_listing(&chat, &ADA);
    chat.ok(&BO, direct(3));
    for other in 4..=7 {
        chat.ok(&BO, direct(other));
        chat.ok(&CY, direct(other));
    }
    assert_eq!(rows_read_listing(&chat, &ADA), alone);
}

#[test]
fn a_readers_direct_rooms_are_read_without_the_networks_other_rooms() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&BO, direct(1));
    everything_noted(&mut chat);
    let reading = |chat: &Chat| {
        chat.store.borrow_mut().work = ::program::Work::default();
        assert_eq!(directs(chat, &ADA), [dm_channel_id(1, 2)]);
        let work = chat.store.borrow().work;
        work.gets + work.scanned
    };
    let alone = reading(&chat);
    for other in 3..=7 {
        chat.ok(&BO, direct(other));
        chat.ok(&ADA, create(&format!("team-{other}"), PostPolicy::Open));
    }
    assert_eq!(reading(&chat), alone);
}

#[test]
fn a_page_of_the_list_goes_on_from_the_shared_rooms_into_the_readers_own() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("team", PostPolicy::Open));
    chat.ok(&ADA, direct(2));
    chat.ok(&BO, direct(3));
    everything_noted(&mut chat);
    let whole = listed(&chat, Some(&ADA));
    assert_eq!(whole.len(), 3);
    let (mut paged, mut after) = (Vec::new(), None);
    loop {
        let asked = Query::Rooms {
            reader: Some(ADA),
            page: PageRequest {
                after,
                limit: Some(1),
            },
            heads: false,
        };
        let Reply::Rooms(page) = chat.ask(asked) else {
            panic!("Rooms answers rooms");
        };
        let rooms = page.items.into_iter();
        paged.extend(rooms.map(|room| (room.info.channel.id, room.seated)));
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(paged, whole);
}

#[test]
fn the_rooms_from_before_are_noted_by_whose_list_shows_them_a_page_a_run() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("old", PostPolicy::Open));
    chat.ok(&ADA, archive("old", true));
    chat.ok(&ADA, direct(2));
    chat.ok(&BO, direct(3));
    let readers = [Some(&ADA), Some(&BO), Some(&CY), None];
    let lists = |chat: &Chat| {
        readers.map(|reader| {
            let mut rooms = listed(chat, reader);
            rooms.sort();
            let own = reader.map(|reader| directs(chat, reader));
            (rooms, own)
        })
    };
    let expected = lists(&chat);
    let noted = SHOWN.all(&chat.next(&ADA)).unwrap();
    let ctx = chat.next(&ADA);
    for shown in &noted {
        SHOWN.remove(&ctx, shown);
    }
    ctx.delete(b"shown-noted".to_vec());
    assert_eq!(lists(&chat), expected, "read off every room");
    while !crate::shown::note_page(&chat.next(&ADA), 1).unwrap() {
        assert_eq!(lists(&chat), expected, "part of the rooms noted");
    }
    assert_eq!(SHOWN.all(&chat.next(&ADA)).unwrap(), noted);
    assert_eq!(lists(&chat), expected);
}

#[test]
fn a_direct_room_is_listed_for_its_two_alone() {
    let mut chat = Chat::default();
    let direct = Op::CreateDmChannel {
        counterpart: 2,
        name: "ada and bo".into(),
    };
    chat.ok(&ADA, direct);
    let theirs = rows(&[(&dm_channel_id(1, 2), true)]);
    assert_eq!(listed(&chat, Some(&ADA)), theirs);
    assert_eq!(listed(&chat, Some(&BO)), theirs);
    assert_eq!(listed(&chat, Some(&CY)), []);
    assert_eq!(listed(&chat, None), []);
}

#[test]
fn rooms_named_by_id_answer_archived_or_not_with_their_heads() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&BO, create("team", PostPolicy::Open));
    chat.ok(&ADA, archive("general", true));
    posted(&chat, "general", 7);
    let asked = Query::RoomsOf {
        reader: Some(ADA),
        ids: vec!["general".into(), "nowhere".into(), "team".into()],
    };
    let Reply::RoomsOf(rooms) = chat.ask(asked) else {
        panic!("RoomsOf answers rooms");
    };
    let rooms: Vec<_> = (rooms.iter())
        .map(|room| {
            let channel = &room.info.channel;
            (
                channel.id.as_str(),
                channel.archived,
                room.head,
                room.seated,
            )
        })
        .collect();
    assert_eq!(
        rooms,
        [
            ("general", true, Some(7), true),
            ("team", false, Some(0), false)
        ]
    );
}

#[test]
fn a_list_asked_without_heads_is_the_same_whatever_is_posted() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&BO, create("team", PostPolicy::Open));
    let after_a_post = |head: u64| {
        posted(&chat, "general", head);
        [false, true].map(|heads| asked(&chat, Some(&ADA), heads))
    };
    let ([bare, headed], [bare_later, headed_later]) = (after_a_post(7), after_a_post(8));
    assert_eq!(bare, bare_later);
    assert!(bare.iter().all(|room| room.head.is_none()));
    let heads = |rooms: &[crate::Room]| rooms.iter().map(|room| room.head).collect::<Vec<_>>();
    assert_eq!(heads(&headed), [Some(7), Some(0)]);
    assert_eq!(heads(&headed_later), [Some(8), Some(0)]);
}

#[test]
fn rooms_opened_before_they_were_noted_are_listed_as_they_are_noted_a_page_a_run() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    for id in ["old", "team", "zoo"] {
        chat.ok(&ADA, create(id, PostPolicy::Open));
    }
    chat.ok(&ADA, archive("old", true));
    let ctx = chat.next(&ADA);
    for id in crate::state::OPENED.all(&ctx).unwrap() {
        crate::state::OPENED.remove(&ctx, &id);
    }
    let standing = rows(&[("general", true), ("team", true), ("zoo", true)]);
    assert_eq!(listed(&chat, Some(&ADA)), standing);
    chat.ok(&BO, Op::NoteOpened { limit: 3 });
    assert_eq!(listed(&chat, Some(&ADA)), standing, "one page noted");
    chat.ok(&BO, Op::NoteOpened { limit: 3 });
    assert_eq!(listed(&chat, Some(&ADA)), standing, "all noted");
    let ctx = chat.next(&ADA);
    assert_eq!(
        crate::state::OPENED.all(&ctx).unwrap(),
        ["general", "team", "zoo"]
    );
}

#[test]
fn an_upgrade_notes_the_rooms_opened_before_they_were_noted() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("team", PostPolicy::Open));
    let ctx = chat.next(&ADA);
    for id in crate::state::OPENED.all(&ctx).unwrap() {
        crate::state::OPENED.remove(&ctx, &id);
    }
    while crate::opened::note_page(&chat.next(&ADA), 1).unwrap() {}
    let noted = crate::state::OPENED.all(&chat.next(&ADA)).unwrap();
    assert_eq!(noted, ["general", "team"]);
}
