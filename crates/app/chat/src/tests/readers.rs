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

fn rooms_with(params: Vec<u8>) -> Chat {
    rooms_renamed(params, Vec::new())
}

fn rooms_renamed(params: Vec<u8>, renames: Vec<(String, String)>) -> Chat {
    let mut chat = Chat::default();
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
    let dm = Op::CreateDmChannel {
        counterpart: 2,
        name: "ada and bo".into(),
    };
    chat.ok(&ADA, dm);
    chat.ok(&ADA, create("general", PostPolicy::Open));
    chat.ok(&ADA, create(TEAM, PostPolicy::MembersOnly));
    chat
}

fn rooms(proxies: &[&str]) -> Chat {
    rooms_with(listing(proxies))
}

impl Chat {
    fn read_as(&self, origin: Origin, query: Query) -> Result<Reply, Error> {
        crate::Chat::query(&self.store.query(self.env(origin, None)), query)
    }
}

fn members(id: &str) -> Query {
    Query::Members {
        channel_id: id.into(),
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
        members(id),
        Query::Deliveries {
            channel_id: id.into(),
            message_ids: vec!["m1".into()],
        },
        Query::DeliveredOver {
            channel_id: id.into(),
            message_ids: vec!["m1".into()],
        },
        Query::Untaken {
            channel_id: id.into(),
            page: PageRequest::default(),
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
fn seats(answer: Result<Reply, Error>) -> Vec<Principal> {
    match answer.unwrap() {
        Reply::Members(page) => page.items.into_iter().map(|row| row.principal).collect(),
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
}

#[test]
fn a_rooms_members_read_it_by_their_own_keys() {
    let chat = rooms(&[]);
    for member in [1, 2] {
        let me = || Origin::Signed(key_of(member));
        assert_eq!(seats(chat.read_as(me(), members(DM))), [ADA, BO]);
        for query in reads_of(DM) {
            let asked = format!("{query:?}");
            let answer = chat.read_as(me(), query);
            assert!(answer.is_ok(), "{asked}: {answer:?}");
        }
    }
}

#[test]
fn an_account_outside_the_room_is_refused() {
    let chat = rooms(&[]);
    let outsider = || Origin::Signed(key_of(3));
    for query in reads_of(DM) {
        let asked = format!("{query:?}");
        assert_eq!(
            refused(chat.read_as(outsider(), query)),
            code::UNAUTHORIZED,
            "{asked}"
        );
    }
}

#[test]
fn an_open_or_members_only_room_reads_for_any_key() {
    let chat = rooms(&[]);
    let lone = || Origin::Signed(LONE_KEY.to_vec());
    assert_eq!(seats(chat.read_as(lone(), members("general"))), [ADA]);
    assert_eq!(seats(chat.read_as(lone(), members(TEAM))), [ADA]);
}

#[test]
fn the_kernel_reads_every_room() {
    let chat = rooms(&[]);
    assert_eq!(seats(chat.read_as(Origin::Root, members(DM))), [ADA, BO]);
}

#[test]
fn a_program_reads_as_its_own_account() {
    let mut chat = rooms(&[]);
    let forge = || Origin::Program("forge".into());
    assert_eq!(
        refused(chat.read_as(forge(), members(DM))),
        code::UNAUTHORIZED
    );
    let dm = Op::CreateDmChannel {
        counterpart: 900,
        name: "ada and forge".into(),
    };
    chat.ok(&ADA, dm);
    let read = seats(chat.read_as(forge(), members("dm-1-900")));
    assert_eq!(read, [ADA, FORGE]);
}

#[test]
fn a_proxy_in_chats_params_reads_for_the_reader_it_names() {
    let chat = rooms(&["harness"]);
    let harness = || Origin::Program("harness".into());
    let for_bo = as_reader(BO, members(DM));
    assert_eq!(seats(chat.read_as(harness(), for_bo)), [ADA, BO]);
    let for_cy = as_reader(CY, members(DM));
    assert_eq!(refused(chat.read_as(harness(), for_cy)), code::UNAUTHORIZED);
}

#[test]
fn a_proxy_chats_params_name_reads_for_the_reader_under_the_name_it_runs_under_now() {
    let renamed = vec![(
        "harness".to_owned(),
        "ducktape-industries/harness".to_owned(),
    )];
    let chat = rooms_renamed(listing(&["harness"]), renamed);
    let harness = || Origin::Program("ducktape-industries/harness".into());
    let for_bo = as_reader(BO, members(DM));
    assert_eq!(seats(chat.read_as(harness(), for_bo)), [ADA, BO]);
    let for_cy = as_reader(CY, members(DM));
    assert_eq!(refused(chat.read_as(harness(), for_cy)), code::UNAUTHORIZED);
    let bot = Origin::Program("ducktape-industries/bot".into());
    let for_bo = as_reader(BO, members(DM));
    assert_eq!(refused(chat.read_as(bot, for_bo)), code::UNAUTHORIZED);
}

#[test]
fn an_as_from_a_program_off_the_list_reads_as_that_program() {
    let chat = rooms(&["harness"]);
    let bot = Origin::Program("bot".into());
    let for_bo = as_reader(BO, members(DM));
    assert_eq!(refused(chat.read_as(bot, for_bo)), code::UNAUTHORIZED);
    let unlisted = rooms(&[]);
    let harness = Origin::Program("harness".into());
    let for_bo = as_reader(BO, members(DM));
    assert_eq!(
        refused(unlisted.read_as(harness, for_bo)),
        code::UNAUTHORIZED
    );
}

#[test]
fn an_as_from_a_key_reads_as_that_keys_account() {
    let chat = rooms(&["harness"]);
    let for_bo = as_reader(BO, members(DM));
    let cy = Origin::Signed(key_of(3));
    assert_eq!(refused(chat.read_as(cy, for_bo)), code::UNAUTHORIZED);
    let for_cy = as_reader(CY, members(DM));
    let bo = Origin::Signed(key_of(2));
    assert_eq!(seats(chat.read_as(bo, for_cy)), [ADA, BO]);
}

#[test]
fn an_as_inside_an_as_is_refused() {
    let chat = rooms(&["harness"]);
    let harness = Origin::Program("harness".into());
    let nested = as_reader(BO, as_reader(BO, members(DM)));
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
    let for_bo = as_reader(BO, members(DM));
    let refusal = refused(unreadable.read_as(harness, for_bo));
    assert_eq!(refusal, code::INVALID_INPUT);
}
