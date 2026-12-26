//! Message links read as a view reads them: chat answers `[room, seq]` in conversations' words for
//! the message, at the top level and in a thread, and a direct room's for its peers alone.
use std::collections::BTreeMap;

use ::program::preview::PreviewBody;
use ::program::{Env, MockChain, MockHost, Origin};
use conversations::{Address, Part, Resource};
use identity_contract::mock::Profiles as _;
use identity_contract::{Category, Kind, Profile, Standing};

use crate::{Op, PageRequest, PostPolicy, Query, Reply};

const KEYS: [(&[u8], u64); 3] = [(b"ada", 1), (b"bo", 2), (b"cy", 3)];
const DM: &str = "dm-1-2";

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn listing(conversations: &MockHost, proxies: &[&str]) {
    let proxies: Vec<String> = proxies.iter().map(|id| id.to_string()).collect();
    let entry = programs::Entry {
        program: conversations::PROGRAM.into(),
        code: ::program::BlobId::Sha256([0; 32]),
        params: abi::encode(&proxies),
    };
    conversations.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_: Env, asked: &[u8]| match abi::decode(asked) {
            Ok(programs::Query::Program(program)) => {
                let entry = Some(programs::Entry {
                    program,
                    ..entry.clone()
                });
                Ok(abi::encode(&programs::Reply::Program { height: 0, entry }))
            }
            _ => Err(::program::invalid("the programs stand-in answers Program")),
        }),
    );
}

fn chain(proxies: &[&str]) -> MockChain {
    let mut chain = MockChain::default();
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    let conversations = chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    listing(&conversations, proxies);
    chain.seat::<access::Access>("access");
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register("access", 907);
    chain.register(crate::PROGRAM, 906);
    chain.register(conversations::PROGRAM, 905);
    for (key, account) in KEYS {
        chain.hold(key, account);
    }
    chain.init(crate::PROGRAM, &()).unwrap();
    chain
}

fn room(id: &str) -> Resource {
    crate::discussed::resource(id)
}

fn path(room: &str, seq: u64) -> Vec<String> {
    vec![room.to_owned(), seq.to_string()]
}

fn post(
    chain: &MockChain,
    key: &[u8],
    at: Address,
    resource: Resource,
    id: &str,
    text: &str,
) -> u64 {
    let op = conversations::Op::PostText {
        at,
        message_id: id.into(),
        text: text.into(),
    };
    chain
        .submit(signed(key), conversations::PROGRAM, &op)
        .unwrap();
    let heads = conversations::Query::Heads {
        resources: vec![resource],
    };
    match chain.query(conversations::PROGRAM, &heads).unwrap() {
        conversations::Reply::Heads(heads) => heads[0].1,
        other => panic!("heads answers each resource's newest seq: {other:?}"),
    }
}

fn labels(
    chain: &MockChain,
    key: &[u8],
    paths: Vec<Vec<String>>,
) -> BTreeMap<Vec<String>, Option<String>> {
    let asked = Query::LinkPreviews(::store::labels::LinkPreviews {
        paths,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    });
    match chain.query_as(signed(key), crate::PROGRAM, &asked).unwrap() {
        Reply::LinkPreviews(page) => page.items.into_iter().collect(),
        other => panic!("link_previews answers a page of labels: {other:?}"),
    }
}

fn general_with_root(chain: &MockChain) -> u64 {
    let create = Op::CreateChannel {
        channel_id: "general".into(),
        name: "general".into(),
        post_policy: PostPolicy::Open,
    };
    chain
        .submit(signed(b"ada"), crate::PROGRAM, &create)
        .unwrap();
    let general = room("general");
    post(
        chain,
        b"ada",
        Address::of(general.clone()),
        general,
        "m-root",
        "hello",
    )
}

fn direct(chain: &MockChain) -> u64 {
    chain.profile(Profile {
        number: 2,
        name: "bo".into(),
        kind: Kind::Program {
            manager: 1,
            category: Category::Agent,
            standing: Standing::Active,
            script: None,
        },
    });
    let dm = Op::CreateDmChannel {
        counterpart: 2,
        name: "ada and bo".into(),
    };
    chain.submit(signed(b"ada"), crate::PROGRAM, &dm).unwrap();
    let resource = room(DM);
    post(
        chain,
        b"ada",
        Address::of(resource.clone()),
        resource,
        "m-direct",
        "hi",
    )
}

#[test]
fn a_message_link_reads_as_its_room_author_and_first_line_at_the_top_level_and_in_a_thread() {
    let chain = chain(&["harness"]);
    let root = general_with_root(&chain);
    let general = room("general");
    let thread = Address::at(
        general.clone(),
        vec![Part::new("message", &root.to_string())],
    );
    let reply = post(&chain, b"bo", thread, general, "m-reply", "a reply");
    let missing = reply + 100;
    let paths = vec![
        path("general", root),
        path("general", reply),
        path("general", missing),
        vec!["general".to_owned()],
    ];
    let labelled = labels(&chain, b"cy", paths);
    assert_eq!(
        labelled[&path("general", root)],
        Some("#general · account 1: hello".to_owned())
    );
    assert_eq!(
        labelled[&path("general", reply)],
        Some("#general · account 2: a reply".to_owned())
    );
    assert_eq!(labelled[&path("general", missing)], None);
    assert_eq!(
        labelled[&vec!["general".to_owned()]],
        Some("#general".to_owned())
    );
}

#[test]
fn a_message_links_preview_shows_its_room_author_and_first_lines() {
    let chain = chain(&["harness"]);
    let root = general_with_root(&chain);
    let asked = Query::LinkPreview {
        path: path("general", root),
        lines: 2,
    };
    let reply: Reply = chain
        .query_as(signed(b"cy"), crate::PROGRAM, &asked)
        .unwrap();
    let Reply::LinkPreview(Some(preview)) = reply else {
        panic!("a readable message previews: {reply:?}");
    };
    assert_eq!(preview.title, "#general · account 1");
    assert_eq!(preview.caption, format!("Message {root}"));
    assert!(matches!(preview.body, PreviewBody::Words(words) if words == "hello"));
}

#[test]
fn a_direct_rooms_message_reads_for_its_peers_alone_where_conversations_lists_chat() {
    let chain = chain(&["harness", crate::PROGRAM]);
    let seq = direct(&chain);
    let for_bo = labels(&chain, b"bo", vec![path(DM, seq)]);
    let label = for_bo[&path(DM, seq)].clone().unwrap();
    assert!(label.ends_with(" · account 1: hi"), "{label}");
    let for_cy = labels(&chain, b"cy", vec![path(DM, seq)]);
    assert_eq!(for_cy[&path(DM, seq)], None);
}

#[test]
fn a_direct_rooms_message_reads_as_chats_own_account_where_conversations_lists_it_not() {
    let chain = chain(&["harness"]);
    let seq = direct(&chain);
    let for_bo = labels(&chain, b"bo", vec![path(DM, seq)]);
    assert_eq!(for_bo[&path(DM, seq)], None);
}
