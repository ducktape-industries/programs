//! Each post is announced at its place's duck:// path at the subscriptions role, by its author and
//! without its words; a watch kept from before is told until it is dropped; Linked names what a message
//! link or a link in conversations' own form names, and LinkedAt the place an answer to it is said.
use super::*;
use crate::Posted;
use crate::state::{PLACE_WATCHERS, POST_WATCHERS};
use store::ends::{LinkEnds, WaitEnd};

const DELIVER: u8 = 9;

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
fn a_post_only_its_peers_read_is_announced_to_them_and_one_anyone_reads_to_anyone() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.set_room("direct", peers(&[1, 2]), ADA);
    chat.seat("direct", &ADA, true);
    chat.announcing = true;
    let post = |id: &str, room_id: &str| Op::Post {
        at: Address::of(room(room_id)),
        message_id: id.into(),
        blocks: parse_message("hello"),
        in_timeline: false,
    };
    chat.ok(&ADA, post("open", GENERAL));
    chat.ok(&ADA, post("direct", "direct"));
    let posted = announced_to(&chat.store, crate::POSTED_KIND).into_iter();
    let readers: Vec<Option<Vec<u64>>> = posted.map(|(_, readers)| readers).collect();
    assert_eq!(readers, [None, Some(vec![1, 2])]);
}

#[allow(deprecated)]
#[test]
fn a_program_drops_both_watches_it_kept_at_once_and_no_other_programs() {
    let mut chat = Talk::with_room(Posting::Anyone);
    let theirs = "rooms".to_owned();
    for watchers in [&PLACE_WATCHERS, &POST_WATCHERS] {
        watchers.put(&chat.next(&ADA), &"forge".into(), &vec![DELIVER]);
        watchers.put(&chat.next(&ADA), &theirs, &vec![DELIVER]);
    }
    assert_eq!(chat.refused(&ADA, Op::DropWatches), code::UNAUTHORIZED);
    chat.ok(&FORGE, Op::DropWatches);
    for watchers in [&PLACE_WATCHERS, &POST_WATCHERS] {
        let kept = watchers.all(&chat.next(&ADA)).unwrap();
        assert_eq!(kept, [(theirs.clone(), vec![DELIVER])]);
    }
}

#[allow(deprecated)]
#[test]
fn a_post_watch_kept_from_before_is_told_after_an_upgrade_until_its_program_drops_it() {
    let mut chat = Talk::with_room(Posting::Anyone);
    POST_WATCHERS.put(&chat.next(&ADA), &"forge".into(), &vec![DELIVER]);
    moves::walked(|| chat.next(&ADA), crate::upgrade::MOVES);
    chat.post(&ADA, "first", "hello", None);
    let told = told_program(&chat.store, "forge");
    let [told] = &told[..] else {
        panic!("one post is told once: {told:?}");
    };
    assert_eq!(told[0], DELIVER);
    let posted: Posted = borsh::from_slice(&told[1..]).expect("a Posted follows its tag");
    assert_eq!(posted.message_id, "first");
    assert_eq!(posted.author, ADA);
    chat.ok(&FORGE, Op::DropWatches);
    chat.post(&ADA, "second", "hello", None);
    assert!(told_program(&chat.store, "forge").is_empty());
}

#[test]
fn a_watch_goes_once_its_program_hears_by_the_role_and_stands_until_then() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.announcing = true;
    let forge = "forge".to_owned();
    POST_WATCHERS.put(&chat.next(&ADA), &forge, &vec![DELIVER]);
    let told = |chat: &mut Talk, message_id: &str, is_heard: bool| {
        let subscribed = move |_: Env, asked: &[u8]| {
            let asked = Called::opened::<subscriptions_trait::Op, _>(asked);
            let everywhere = subscriptions_trait::Query::IsHeard {
                address: ducklink::path(crate::PROGRAM, &[]).unwrap(),
                by: Some("forge".into()),
            };
            assert_eq!(asked, Some(everywhere));
            Ok(abi::encode(&subscriptions_trait::Reply::IsHeard(is_heard)))
        };
        let mut store = chat.store.borrow_mut();
        let siblings = &mut store.siblings;
        siblings.insert(SUBSCRIPTIONS.into(), Box::new(subscribed));
        drop(store);
        chat.post(&ADA, message_id, "hello", None);
        told_program(&chat.store, "forge").len()
    };
    assert_eq!(told(&mut chat, "first", false), 1);
    assert_eq!(told(&mut chat, "second", true), 0);
    assert!(!POST_WATCHERS.has(&chat.next(&ADA), &forge));
}

const HERE: &str = "duck://net-725bcad1";

pub(super) fn at_home(chat: &Talk) {
    let mut genesis = [0u8; 32];
    genesis[..4].copy_from_slice(&[0x72, 0x5b, 0xca, 0xd1]);
    chat.store.borrow_mut().siblings.insert(
        "crosspond".into(),
        Box::new(
            move |_: Env, _: &[u8]| -> Result<Vec<u8>, ::program::Error> {
                Ok(abi::encode(&crosspond_trait::Reply::Here(
                    crosspond_trait::mock::home(genesis),
                )))
            },
        ),
    );
}

pub(super) fn asked_at_home(chat: &Talk, asked: Query) -> Reply {
    let env = Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
        ..chat.env(Origin::Root, None)
    };
    crate::Conversations::query(&chat.store.query(env), asked).unwrap()
}

fn linked(chat: &Talk, link: &str) -> Option<(Resource, Option<u64>)> {
    let Reply::Linked(named) = asked_at_home(chat, Query::Linked { link: link.into() }) else {
        panic!("Linked answers a resource");
    };
    named
}

fn linked_at(chat: &Talk, link: &str) -> Option<(Address, Option<u64>)> {
    let Reply::LinkedAt(named) = asked_at_home(chat, Query::LinkedAt { link: link.into() }) else {
        panic!("LinkedAt answers a place");
    };
    named
}

fn own_link(at: &Address, seq: Option<u64>) -> String {
    let path = crate::link::path(at, seq);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::mint("net-725bcad1", crate::PROGRAM, &path).unwrap()
}

pub(super) fn end(chat: &Talk, at: &Address, message: Option<u64>) -> Option<WaitEnd> {
    let asked = LinkEnds {
        paths: vec![crate::link::path(at, message)],
        page: PageRequest::default(),
    };
    let Reply::LinkEnds(mut page) = asked_at_home(chat, Query::LinkEnds(asked)) else {
        panic!("LinkEnds answers what ends a wait");
    };
    page.items.remove(0).1.map(|end| end.read().unwrap())
}

#[test]
fn only_an_act_ends_a_wait_on_a_place_or_a_thread_and_nothing_one_on_a_reply_or_no_message() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "first", "hello", None);
    chat.post(&BO, "reply", "hello too", Some(1));
    let here = Address::of(room(GENERAL));
    let line = at_line("5", None);
    for (at, message) in [(&here, None), (&here, Some(1)), (&line, None)] {
        assert_eq!(end(&chat, at, message), Some(WaitEnd::AnAct), "{at:?}");
    }
    for message in [2, 9] {
        assert_eq!(end(&chat, &here, Some(message)), None, "message {message}");
    }
    assert_eq!(end(&chat, &line, Some(1)), None, "it hangs elsewhere");
    let unopened = Address::of(room("never-opened"));
    assert_eq!(end(&chat, &unopened, None), None);
}

#[test]
fn a_wait_on_a_place_that_takes_no_posts_is_over() {
    let chat = Talk::with_room(Posting::Closed);
    let over = end(&chat, &Address::of(room(GENERAL)), None);
    assert!(matches!(over, Some(WaitEnd::Came { .. })), "{over:?}");
}

fn at_line(line: &str, thread: Option<u64>) -> Address {
    let mut anchor = vec![Part::new("line", line)];
    anchor.extend(thread.map(|root| Part::new(MESSAGE, &root.to_string())));
    Address::at(room(GENERAL), anchor)
}

fn say(chat: &mut Talk, at: Address, id: &str) {
    let post = Op::Post {
        at,
        message_id: id.into(),
        blocks: parse_message("hello"),
        in_timeline: false,
    };
    chat.ok(&ADA, post);
}

#[test]
fn a_link_to_a_part_is_that_part_and_one_to_the_resource_is_the_whole() {
    let chat = Talk::with_room(Posting::Anyone);
    at_home(&chat);
    let on_a_line = own_link(&at_line("5", None), None);
    assert_eq!(
        linked_at(&chat, &on_a_line),
        Some((at_line("5", None), None))
    );
    assert_eq!(linked(&chat, &on_a_line), Some((room(GENERAL), None)));
    let whole = Address::of(room(GENERAL));
    assert_eq!(
        linked_at(&chat, &own_link(&whole, None)),
        Some((whole.clone(), None))
    );
    assert_eq!(
        linked_at(&chat, &format!("{HERE}/rooms/general")),
        Some((whole, None))
    );
    assert_eq!(linked_at(&chat, &format!("{HERE}/elsewhere/general")), None);
    assert_eq!(linked_at(&chat, "duck://net-00000000/rooms/general"), None);
}

#[test]
fn a_programs_own_link_to_a_part_names_it_once_its_link_place_hook_is_registered() {
    let mut chat = Talk::with_room(Posting::Anyone);
    at_home(&chat);
    let on_a_line = format!("{HERE}/rooms/general/line/5");
    assert_eq!(linked_at(&chat, &on_a_line), None);
    let register = Op::RegisterLinkPlace {
        link_place: super::rooms::link_place_tags(),
    };
    assert_eq!(chat.refused(&ADA, register.clone()), code::UNAUTHORIZED);
    chat.ok(&ROOM_PROGRAM, register);
    assert_eq!(
        linked_at(&chat, &on_a_line),
        Some((at_line("5", None), None))
    );
    assert_eq!(linked(&chat, &on_a_line), Some((room(GENERAL), None)));
    say(&mut chat, Address::of(room(GENERAL)), "first");
    assert_eq!(
        linked_at(&chat, &format!("{HERE}/rooms/general/1")),
        Some((Address::in_thread(room(GENERAL), Some(1)), Some(1))),
        "what the hook answers null for is the link hook's to name"
    );
    assert_eq!(
        linked_at(&chat, &format!("{HERE}/rooms/stray/general")),
        None,
        "a program places its links in its own resources alone"
    );
}

#[test]
fn a_link_to_a_message_is_the_discussion_an_answer_to_it_is_said_in() {
    let mut chat = Talk::with_room(Posting::Anyone);
    at_home(&chat);
    say(&mut chat, at_line("5", None), "first");
    say(&mut chat, at_line("5", Some(1)), "reply");
    let in_the_thread = |seq| Some((at_line("5", Some(1)), Some(seq)));
    for seq in [1, 2] {
        let by_the_rooms_program = format!("{HERE}/rooms/general/{seq}");
        assert_eq!(linked_at(&chat, &by_the_rooms_program), in_the_thread(seq));
        let own = own_link(&at_line("5", None), Some(seq));
        assert_eq!(linked_at(&chat, &own), in_the_thread(seq));
    }
    assert_eq!(linked_at(&chat, &format!("{HERE}/rooms/general/3")), None);
    let threads_off = Op::Switch {
        switch: crate::Switch::Threads,
        on: false,
    };
    chat.ok(&ROOM_PROGRAM, threads_off);
    assert_eq!(
        linked_at(&chat, &format!("{HERE}/rooms/general/2")),
        Some((at_line("5", None), Some(2))),
        "with no threads an answer is said in the place itself"
    );
}

#[test]
fn a_post_is_announced_where_a_link_to_it_and_to_its_place_say() {
    let mut chat = Talk::with_room(Posting::Anyone);
    at_home(&chat);
    chat.announcing = true;
    say(&mut chat, at_line("5", None), "first");
    say(&mut chat, at_line("5", Some(1)), "reply");
    let announced: Vec<String> = told(&chat).into_iter().map(|(at, ..)| at).collect();
    let path_of = |link: &str| {
        let (at, _) = linked_at(&chat, link).expect("the link names a place");
        let whole = Address::at(at.resource.clone(), at.timeline().to_vec());
        let path = crate::link::path(&whole, at.thread());
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::path(crate::PROGRAM, &path).unwrap()
    };
    let by_link = [
        path_of(&own_link(&at_line("5", None), None)),
        path_of(&format!("{HERE}/rooms/general/2")),
    ];
    assert_eq!(announced, by_link);
}

#[test]
fn a_link_names_the_resource_and_any_seq_its_program_says_on_this_network_alone() {
    let chat = Talk::with_room(Posting::Anyone);
    at_home(&chat);
    let general = room(GENERAL);
    let here = HERE;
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
