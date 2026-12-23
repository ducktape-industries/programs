//! Each post is announced at its place's duck:// path at the subscriptions role, by its author and
//! without its words; WatchPosts only drops a watch kept from before; Linked names what a message
//! link or a link in conversations' own form names.
use super::*;
use crate::Posted;
use crate::state::POST_WATCHERS;

const DELIVER: u8 = 9;

fn watch(deliver: Vec<u8>) -> Op {
    Op::WatchPosts { deliver }
}

fn told(chat: &Talk) -> Vec<(String, Option<u64>, Option<u64>)> {
    let posted = announced(&chat.store, crate::POSTED_KIND).into_iter();
    posted
        .map(|said| {
            let event: Posted = borsh::from_slice(&said.event).expect("the post is its event");
            assert_eq!(said.by, event.author.account());
            assert!(!said.text.contains("hello"), "a post's words stay here");
            assert_eq!(said.addresses.len(), 1, "a post is at its place alone");
            (said.addresses[0].clone(), said.by, event.thread)
        })
        .collect()
}

#[test]
fn each_post_is_announced_at_its_place_by_its_author_without_its_words() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.announcing = true;
    chat.post(&ADA, "first", "hello", None);
    chat.post(&BO, "reply", "hello too", Some(1));
    let at = |thread| {
        let tail = crate::link::path(&crate::Address::of(room(GENERAL)), thread);
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        ducklink::path(crate::PROGRAM, &tail).unwrap()
    };
    let heard = [
        (at(None), ADA.account(), None),
        (at(Some(1)), BO.account(), Some(1)),
    ];
    assert_eq!(told(&chat), heard);
}

#[test]
fn watch_posts_with_a_deliver_is_refused_and_an_empty_one_drops_a_watch_kept_from_before() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.refused(&ADA, watch(Vec::new()));
    chat.refused(&FORGE, watch(vec![DELIVER]));
    POST_WATCHERS.put(&chat.next(&ADA), &"forge".into(), &vec![DELIVER]);
    chat.ok(&FORGE, watch(Vec::new()));
    assert!(POST_WATCHERS.all(&chat.next(&ADA)).unwrap().is_empty());
}

fn linked(chat: &Talk, link: &str) -> Option<(Resource, Option<u64>)> {
    let env = Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
        ..chat.env(Origin::Root, None)
    };
    let asked = Query::Linked { link: link.into() };
    let Reply::Linked(named) = crate::Conversations::query(&chat.store.query(env), asked).unwrap()
    else {
        panic!("Linked answers a resource");
    };
    named
}

#[test]
fn a_link_names_the_resource_and_any_seq_its_program_says_on_this_network_alone() {
    let chat = Talk::with_room(Posting::Anyone);
    let mut genesis = [0u8; 32];
    genesis[..4].copy_from_slice(&[0x72, 0x5b, 0xca, 0xd1]);
    chat.store.borrow_mut().siblings.insert(
        "crosspond".into(),
        Box::new(
            move |_: Env, _: &[u8]| -> Result<Vec<u8>, ::program::Error> {
                Ok(abi::encode(&crosspond_contract::Reply::Home(genesis)))
            },
        ),
    );
    let general = room(GENERAL);
    let here = "duck://net-725bcad1";
    assert_eq!(
        linked(&chat, &format!("{here}/rooms/general/7")),
        Some((general.clone(), Some(7)))
    );
    let own_form = format!("{here}/@ducktape-industries/conversations/{ROOMS}/{KIND}/general");
    assert_eq!(linked(&chat, &own_form), Some((general.clone(), None)));
    assert_eq!(
        linked(&chat, &format!("{here}/rooms/general")),
        Some((general, None))
    );
    assert_eq!(linked(&chat, &format!("{here}/rooms/general/7/8")), None);
    assert_eq!(linked(&chat, "duck://net-00000000/rooms/general/7"), None);
    assert_eq!(linked(&chat, &format!("{here}/elsewhere/general")), None);
    assert_eq!(linked(&chat, "not a link"), None);
}

#[test]
fn a_program_that_registers_written_hears_each_write_so_in_place_of_told() {
    let mut chat = Talk::default();
    let hearing = crate::Access {
        hears_posts: true,
        ..super::open(Posting::Anyone)
    };
    chat.set_room(GENERAL, hearing, ADA);
    let heard = |chat: &Talk| -> Vec<Vec<u8>> {
        let emitted = chat.store.take_emissions().into_iter();
        emitted
            .filter(|heard| heard.target == rooms::ROOMS)
            .map(|heard| heard.payload)
            .collect()
    };
    let hooks = crate::Hooks {
        told: Some(100),
        ..rooms::hooks()
    };
    chat.ok(&ROOM_PROGRAM, Op::Register { hooks });
    heard(&chat);
    chat.post(&ADA, "first", "hello", None);
    let told: Vec<crate::Told> = heard(&chat)
        .iter()
        .map(|payload| borsh::from_slice(&payload[1..]).expect("a Told follows its tag"))
        .collect();
    let [first] = told.as_slice() else {
        panic!("one post is told once: {told:?}");
    };

    let written = Op::RegisterWritten { written: 200 };
    chat.refused(&ADA, written.clone());
    chat.ok(&ROOM_PROGRAM, written);
    chat.post(&ADA, "second", "hello", None);
    let [payload] = heard(&chat).try_into().expect("one post is told once");
    assert_eq!(payload[0], 200);
    let second: crate::Written = borsh::from_slice(&payload[1..]).expect("a Written follows");
    let same = crate::Told {
        seq: 2,
        message_id: "second".into(),
        ..first.clone()
    };
    assert_eq!(second.told(), Some(same));
}
