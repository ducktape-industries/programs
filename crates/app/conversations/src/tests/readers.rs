//! Who reads a direct room: its peers by their own keys, a program as its own account, the reader
//! a proxy in chat's params names through `As`, and the kernel; no one else. Other rooms read for all.
use ::program::{Env, Error, MockHost, Origin, code};
use identity_contract::mock::HostIdentity as _;
use identity_contract::mock::Roster;

use super::*;

const LONE_KEY: [u8; 32] = [9; 32];
const DM: &str = "dm-1-2";
const TEAM: &str = "team";

fn key_of(number: u64) -> Vec<u8> {
    number.to_be_bytes().to_vec()
}

fn listing(proxies: &[&str]) -> Vec<u8> {
    let proxies: Vec<String> = proxies.iter().map(|id| id.to_string()).collect();
    abi::encode(&proxies)
}

fn rooms_with(params: Vec<u8>) -> Talk {
    rooms_renamed(params, Vec::new())
}

fn rooms_renamed(params: Vec<u8>, renames: Vec<(String, String)>) -> Talk {
    let mut chat = Talk::default();
    let keys = (1..=7).map(|number| (key_of(number), number)).collect();
    let profiles = roster().into_iter().map(|p| (p.number, p)).collect();
    chat.store.identity(Roster { keys, profiles });
    let entry = programs::Entry {
        program: crate::PROGRAM.into(),
        code: ::program::BlobId::Sha256([0; 32]),
        params,
    };
    chat.store.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_: Env, asked: &[u8]| match abi::decode(asked) {
            Ok(programs::Query::Program(asked)) => {
                let renamed = renames.iter().find(|(from, _)| *from == asked);
                let entry = Some(programs::Entry {
                    program: renamed.map_or(asked, |(_, to)| to.clone()),
                    ..entry.clone()
                });
                Ok(abi::encode(&programs::Reply::Program { height: 0, entry }))
            }
            _ => Err(::program::invalid("the programs stand-in answers Program")),
        }),
    );
    chat.open_dm(1, 2);
    chat.open_room("general", Posting::Anyone);
    chat.open_room(TEAM, Posting::Asked);
    chat.ok(&ADA, post(DM, "dm-1", "the plan is secret", None));
    chat.ok(&ADA, post("general", "open-1", "the plan is public", None));
    chat.ok(&ADA, post(TEAM, "team-1", "the plan is for the team", None));
    chat
}

fn rooms(proxies: &[&str]) -> Talk {
    rooms_with(listing(proxies))
}

impl Talk {
    fn read_as(&self, origin: Origin, query: Query) -> Result<Reply, Error> {
        crate::Conversations::query(&self.store.query(self.env(origin, None)), query)
    }
}

fn roots(id: &str) -> Query {
    Query::Roots {
        at: Address::of(room(id)),
        viewer: vec![],
        page: PageRequest::every(),
    }
}

fn as_reader(reader: Principal, query: Query) -> Query {
    Query::As {
        reader,
        query: abi::encode(&query),
    }
}

fn reads_of(id: &str) -> Vec<Query> {
    vec![
        roots(id),
        Query::MessagesAround {
            resource: room(id),
            seq: 1,
            viewer: vec![],
            page: PageRequest::every(),
        },
        Query::MessagesAroundAt {
            at: crate::Address::of(room(id)),
            seq: 1,
            viewer: vec![],
            page: PageRequest::every(),
        },
        Query::Thread {
            resource: room(id),
            root_seq: 1,
            viewer: vec![],
            page: PageRequest::every(),
        },
        Query::ThreadAttention {
            resource: room(id),
            author: ADA,
        },
        Query::Reactors {
            resource: room(id),
            seqs: vec![1],
        },
        Query::SomeReactors {
            resource: room(id),
            seqs: vec![1],
            each: 1,
        },
        Query::ReactorsOf {
            resource: room(id),
            seq: 1,
            emoji: "👍".into(),
            page: PageRequest::every(),
        },
        Query::Writers {
            at: crate::Address::of(room(id)),
            page: PageRequest::every(),
        },
        Query::RepliesBetween {
            resource: room(id),
            root_seq: 1,
            viewer: vec![],
            from: 1,
            before: None,
            page: PageRequest::first(1),
        },
        Query::RepliesFrom {
            resource: room(id),
            root_seq: 1,
            viewer: vec![],
            from: 1,
            page: PageRequest::first(1),
        },
        Query::Clients {
            resource: room(id),
            seqs: vec![1],
        },
        Query::InTimeline {
            resource: room(id),
            seqs: vec![1],
        },
        Query::InTimelineAt {
            at: crate::Address::of(room(id)),
            seqs: vec![1],
        },
        Query::Repliers {
            resource: room(id),
            roots: vec![1],
        },
        Query::Wraps {
            resource: room(id),
            devices: vec![[1; 32]],
        },
        Query::Sealed {
            resource: room(id),
            seqs: vec![1],
        },
        Query::SavedIn {
            account: 1,
            resource: room(id),
            page: PageRequest::every(),
        },
        Query::TextSearch {
            text: "plan".into(),
            viewer: vec![],
            resource: Some(room(id)),
            page: PageRequest::every(),
        },
        Query::TagSearch {
            tag: "plan".into(),
            viewer: vec![],
            resource: Some(room(id)),
            page: PageRequest::every(),
        },
    ]
}

#[track_caller]
fn refused(answer: Result<Reply, Error>) -> String {
    match answer {
        Ok(reply) => panic!("answered {reply:?}"),
        Err(refusal) => refusal.code,
    }
}

#[track_caller]
fn texts(answer: Result<Reply, Error>) -> Vec<String> {
    match answer.unwrap() {
        Reply::Roots(page) | Reply::TextHits(page) => {
            page.items.into_iter().map(|row| row.text).collect()
        }
        other => panic!("answered {other:?}"),
    }
}

#[test]
fn a_key_on_no_account_reads_nothing_of_a_direct_room() {
    let chat = rooms(&[]);
    let lone = || Origin::Signed(LONE_KEY.to_vec());
    for query in reads_of(DM) {
        let asked = format!("{query:?}");
        assert_eq!(
            refused(chat.read_as(lone(), query)),
            code::UNAUTHORIZED,
            "{asked}"
        );
    }
    let by_id = Query::MessageById {
        message_id: "dm-1".into(),
    };
    assert_eq!(refused(chat.read_as(lone(), by_id)), code::UNAUTHORIZED);
}

#[test]
fn a_rooms_members_read_it_by_their_own_keys() {
    let chat = rooms(&[]);
    for member in [1, 2] {
        let me = || Origin::Signed(key_of(member));
        assert_eq!(texts(chat.read_as(me(), roots(DM))), ["the plan is secret"]);
        for query in reads_of(DM) {
            let asked = format!("{query:?}");
            let answer = chat.read_as(me(), query);
            assert!(answer.is_ok(), "{asked}: {answer:?}");
        }
    }
}

#[test]
fn where_an_object_sits_is_told_to_the_readers_of_the_conversation_there_alone() {
    let mut chat = rooms(&[]);
    let hook = crate::Op::RegisterPlaceOf {
        place_of: super::rooms::place_of_tags(),
    };
    chat.ok(&ROOM_PROGRAM, hook);
    let is_placed = |room: &str, reader: u64| {
        let id = format!("{room}.3");
        let object = crate::Resource::new(super::rooms::ROOMS, super::rooms::LINE, &id);
        let me = Origin::Signed(key_of(reader));
        match chat.read_as(me, Query::PlaceOf { object }).unwrap() {
            Reply::Place(place) => place.is_some(),
            other => panic!("answered {other:?}"),
        }
    };
    assert!(is_placed(DM, 1));
    assert!(!is_placed(DM, 3));
    assert!(is_placed("general", 3));
}

#[test]
fn an_account_outside_the_room_is_refused_whatever_viewer_it_names() {
    let chat = rooms(&[]);
    let named = Query::Roots {
        at: Address::of(room(DM)),
        viewer: vec![ADA, BO],
        page: PageRequest::every(),
    };
    let outsider = Origin::Signed(key_of(3));
    assert_eq!(refused(chat.read_as(outsider, named)), code::UNAUTHORIZED);
}

#[test]
fn an_open_or_members_only_room_reads_for_any_key() {
    let chat = rooms(&[]);
    let lone = || Origin::Signed(LONE_KEY.to_vec());
    assert_eq!(
        texts(chat.read_as(lone(), roots("general"))),
        ["the plan is public"]
    );
    assert_eq!(
        texts(chat.read_as(lone(), roots(TEAM))),
        ["the plan is for the team"]
    );
}

#[test]
fn a_search_leaves_out_the_rooms_its_reader_cannot_read() {
    let chat = rooms(&[]);
    let search = || Query::TextSearch {
        text: "plan".into(),
        viewer: vec![],
        resource: None,
        page: PageRequest::every(),
    };
    let mut lone = texts(chat.read_as(Origin::Signed(LONE_KEY.to_vec()), search()));
    lone.sort();
    assert_eq!(lone, ["the plan is for the team", "the plan is public"]);
    let mut bo = texts(chat.read_as(Origin::Signed(key_of(2)), search()));
    bo.sort();
    let all = [
        "the plan is for the team",
        "the plan is public",
        "the plan is secret",
    ];
    assert_eq!(bo, all);
}

#[test]
fn a_program_reads_as_its_own_account() {
    let mut chat = rooms(&[]);
    let forge = || Origin::Program("forge".into());
    assert_eq!(
        refused(chat.read_as(forge(), roots(DM))),
        code::UNAUTHORIZED
    );
    chat.open_dm(1, 900);
    chat.ok(&ADA, post("dm-1-900", "forge-1", "for forge alone", None));
    let read = texts(chat.read_as(forge(), roots("dm-1-900")));
    assert_eq!(read, ["for forge alone"]);
}

#[test]
fn the_kernel_reads_every_room() {
    let chat = rooms(&[]);
    assert_eq!(
        texts(chat.read_as(Origin::Root, roots(DM))),
        ["the plan is secret"]
    );
}

#[test]
fn a_proxy_in_chats_params_reads_for_the_reader_it_names() {
    let chat = rooms(&["harness"]);
    let harness = || Origin::Program("harness".into());
    let for_bo = as_reader(BO, roots(DM));
    assert_eq!(
        texts(chat.read_as(harness(), for_bo)),
        ["the plan is secret"]
    );
    let for_cy = as_reader(CY, roots(DM));
    assert_eq!(refused(chat.read_as(harness(), for_cy)), code::UNAUTHORIZED);
}

#[test]
fn a_proxy_the_params_name_reads_for_the_reader_under_the_name_it_runs_under_now() {
    let renamed = vec![(
        "harness".to_owned(),
        "ducktape-industries/harness".to_owned(),
    )];
    let chat = rooms_renamed(listing(&["harness"]), renamed);
    let harness = || Origin::Program("ducktape-industries/harness".into());
    let for_bo = as_reader(BO, roots(DM));
    assert_eq!(
        texts(chat.read_as(harness(), for_bo)),
        ["the plan is secret"]
    );
    let for_cy = as_reader(CY, roots(DM));
    assert_eq!(refused(chat.read_as(harness(), for_cy)), code::UNAUTHORIZED);
    let bot = Origin::Program("ducktape-industries/bot".into());
    let for_bo = as_reader(BO, roots(DM));
    assert_eq!(refused(chat.read_as(bot, for_bo)), code::UNAUTHORIZED);
}

#[test]
fn an_as_from_a_program_off_the_list_reads_as_that_program() {
    let chat = rooms(&["harness"]);
    let bot = Origin::Program("bot".into());
    let for_bo = as_reader(BO, roots(DM));
    assert_eq!(refused(chat.read_as(bot, for_bo)), code::UNAUTHORIZED);
    let unlisted = rooms(&[]);
    let harness = Origin::Program("harness".into());
    let for_bo = as_reader(BO, roots(DM));
    assert_eq!(
        refused(unlisted.read_as(harness, for_bo)),
        code::UNAUTHORIZED
    );
}

#[test]
fn an_as_from_a_key_reads_as_that_keys_account() {
    let chat = rooms(&["harness"]);
    let for_bo = as_reader(BO, roots(DM));
    let cy = Origin::Signed(key_of(3));
    assert_eq!(refused(chat.read_as(cy, for_bo)), code::UNAUTHORIZED);
    let for_cy = as_reader(CY, roots(DM));
    let bo = Origin::Signed(key_of(2));
    assert_eq!(texts(chat.read_as(bo, for_cy)), ["the plan is secret"]);
}

#[test]
fn an_as_inside_an_as_is_refused() {
    let chat = rooms(&["harness"]);
    let harness = Origin::Program("harness".into());
    let nested = as_reader(BO, as_reader(BO, roots(DM)));
    assert_eq!(refused(chat.read_as(harness, nested)), code::INVALID_INPUT);
}

#[test]
fn chats_params_name_its_proxies_as_a_borsh_list_of_program_ids() {
    assert_eq!(crate::reader::proxied(&[]).unwrap(), Vec::<String>::new());
    let listed = crate::reader::proxied(&listing(&["harness"])).unwrap();
    assert_eq!(listed, ["harness"]);
    assert!(crate::reader::proxied(&[1, 2, 3]).is_err());
    let unreadable = rooms_with(vec![1, 2, 3]);
    let harness = Origin::Program("harness".into());
    let for_bo = as_reader(BO, roots(DM));
    let refusal = refused(unreadable.read_as(harness, for_bo));
    assert_eq!(refusal, code::INVALID_INPUT);
}

#[test]
fn saved_leaves_out_a_saved_message_of_a_direct_room_its_reader_does_not_read() {
    let mut chat = rooms(&[]);
    for id in [DM, "general"] {
        let save = Op::Save {
            resource: room(id),
            seq: 1,
            saved: true,
        };
        chat.ok(&ADA, save);
    }
    let rooms_saved = |origin: Origin| {
        let saved = Query::Saved {
            account: 1,
            page: PageRequest::every(),
        };
        match chat.read_as(origin, saved).unwrap() {
            Reply::Saved(page) => (page.items.into_iter())
                .map(|saved| saved.message.root_key)
                .collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        rooms_saved(Origin::Signed(key_of(1))),
        [key("general"), key(DM)]
    );
    assert_eq!(rooms_saved(Origin::Signed(key_of(3))), [key("general")]);
}

#[test]
fn a_direct_rooms_thread_links_are_read_by_its_peers_alone() {
    const TASK: &str = "duck://net-725bcad1/@ducktape-industries/task/7";
    let mut chat = rooms_with(listing(&[]));
    chat.ok(&ADA, post(DM, "linked", &format!("see {TASK}"), Some(1)));
    let asked = Query::ThreadLinks {
        at: at(DM, Some(1)),
        page: PageRequest::every(),
    };
    let signed = |number| Origin::Signed(key_of(number));
    let Ok(Reply::ThreadLinks(page)) = chat.read_as(signed(2), asked.clone()) else {
        panic!("a peer reads the links");
    };
    assert_eq!(page.items, [(2, TASK.to_owned())]);
    assert!(chat.read_as(signed(3), asked).is_err());
}

#[test]
fn what_links_a_direct_rooms_messages_is_asked_by_its_peers_alone() {
    let chat = rooms_with(listing(&[]));
    let asked = Query::Linking {
        at: at(DM, None),
        between: vec![crate::Between::one(1)],
        page: PageRequest::every(),
    };
    let signed = |number| Origin::Signed(key_of(number));
    assert!(chat.read_as(signed(2), asked.clone()).is_ok());
    assert!(chat.read_as(signed(3), asked).is_err());
}

#[test]
fn the_files_of_a_direct_room_are_listed_for_its_peers_alone() {
    let chat = rooms_with(listing(&[]));
    let asked = Query::AttachedIn {
        resource: room(DM),
        page: PageRequest::every(),
    };
    let signed = |number| Origin::Signed(key_of(number));
    assert!(chat.read_as(signed(2), asked.clone()).is_ok());
    assert!(chat.read_as(signed(3), asked).is_err());
}

#[test]
fn a_direct_rooms_title_is_answered_to_its_readers_alone() {
    let chat = rooms(&[]);
    let named = |number: u64, query: Query| match chat
        .read_as(Origin::Signed(key_of(number)), query)
        .unwrap()
    {
        Reply::Label(label) => label.is_some(),
        _ => panic!("a label is asked"),
    };
    let asked = |id: &str| {
        [
            Query::Label { resource: room(id) },
            Query::PlaceLabel {
                at: Address::of(room(id)),
            },
        ]
    };
    for query in asked(DM) {
        assert!(named(1, query.clone()), "one of its two peers");
        assert!(!named(3, query.clone()), "no one else");
        assert!(!named(90, query), "nor a key on no account");
    }
    for query in asked("general") {
        assert!(named(3, query));
    }
}

#[test]
fn a_query_for_an_account_holds_no_as_naming_another() {
    let chat = rooms(&["harness"]);
    let harness = chat.env(Origin::Program("harness".into()), None);
    let for_bo = as_reader(BO, roots(DM));
    let asked = ::program::reads_for(3, abi::encode(&for_bo));
    let refused = ::program::query::<crate::Conversations>(&chat.store.query(harness), &asked);
    assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT);
}

#[test]
fn what_an_account_has_begun_to_write_is_read_by_that_account_alone() {
    let chat = rooms(&["harness"]);
    let asked = || Query::KeptDrafts {
        account: 2,
        places: vec![[7; 32]],
    };
    let bo = Origin::Signed(key_of(2));
    let harness = || Origin::Program("harness".into());
    let reads = [
        chat.read_as(bo, asked()),
        chat.read_as(Origin::Root, asked()),
        chat.read_as(harness(), as_reader(BO, asked())),
    ];
    for answer in reads {
        assert_eq!(answer.unwrap(), Reply::KeptDrafts(vec![None]));
    }
    let others = [
        chat.read_as(Origin::Signed(key_of(3)), asked()),
        chat.read_as(Origin::Signed(LONE_KEY.to_vec()), asked()),
        chat.read_as(harness(), as_reader(CY, asked())),
    ];
    for answer in others {
        assert_eq!(refused(answer), code::UNAUTHORIZED);
    }
}
