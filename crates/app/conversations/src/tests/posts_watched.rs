//! A program watching posts is told each post as its deliver followed by the post, until an empty
//! deliver stops it; a rename carries the watch over; Linked names what a message link or a link
//! in conversations' own form names.
use super::*;
use crate::Posted;
use crate::state::POST_WATCHERS;

const DELIVER: u8 = 9;

fn watch(deliver: Vec<u8>) -> Op {
    Op::WatchPosts { deliver }
}

fn told(chat: &Talk) -> Vec<(Resource, u64, Principal, Option<u64>, bool)> {
    let emitted = chat.store.take_emissions().into_iter();
    let told = emitted.filter(|told| told.target == "forge");
    told.map(|told| {
        assert!(
            told.reply,
            "the watcher's answer comes back to conversations"
        );
        let (deliver, posted) = told.payload.split_first().expect("deliver leads");
        assert_eq!(*deliver, DELIVER);
        let posted: Posted = borsh::from_slice(posted).expect("the post follows deliver");
        let Posted {
            resource,
            seq,
            author,
            thread,
            notice,
            ..
        } = posted;
        (resource, seq, author, thread, notice)
    })
    .collect()
}

#[test]
fn only_a_program_watches_posts_and_each_post_is_told_until_an_empty_deliver_stops_it() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.refused(&ADA, watch(vec![DELIVER]));
    chat.ok(&FORGE, watch(vec![DELIVER]));
    told(&chat);
    chat.post(&ADA, "first", "hello", None);
    chat.post(&BO, "reply", "hi", Some(1));
    let heard = [
        (room(GENERAL), 1, ADA, None, false),
        (room(GENERAL), 2, BO, Some(1), false),
    ];
    assert_eq!(told(&chat), heard);
    chat.ok(&FORGE, watch(Vec::new()));
    chat.post(&ADA, "after", "hello again", None);
    assert!(told(&chat).is_empty(), "a stopped watcher hears nothing");
}

#[test]
fn a_renamed_post_watcher_keeps_watching_and_is_told_at_its_new_name() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.ok(&FORGE, watch(vec![DELIVER]));
    let ctx = chat.next(&ADA);
    <crate::Conversations as Program>::renamed(&ctx, "forge", "o/forge").unwrap();
    let watchers = POST_WATCHERS.all(&chat.next(&ADA)).unwrap();
    assert_eq!(watchers, vec![("forge".to_owned(), vec![DELIVER])]);
    chat.store.take_emissions();
    chat.post(&ADA, "first", "hello", None);
    let targets: Vec<String> = chat
        .store
        .take_emissions()
        .into_iter()
        .filter(|told| told.payload.first() == Some(&DELIVER))
        .map(|told| told.target.to_string())
        .collect();
    assert_eq!(targets, vec!["o/forge".to_owned()]);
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
