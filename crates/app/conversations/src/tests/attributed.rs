//! What chat tells attribution, with attribution seated beside it on a `MockChain`: each
//! message's mentions, a direct message's counterpart, and who took part in a thread before
//! a reply.
use super::rooms::{dm_on, open_on, seat_on};
use super::{at, room};
use crate::state::TAKING_PART;
use crate::{Op, Query};
use ::program::{MockChain, MockHost, Origin, code};
use attribution::{
    Actor, Attribution, Cause, Change, Kind as Changed, Object, PageRequest, Reason, Relation,
    Relations, Source,
};
use identity_role::mock::Profiles as _;
use identity_role::{Kind, Profile};
use notifications_trait::Strength;

use crate::attributed::{
    AGENTS, CHANNEL, DIRECT, HERE, LISTEN, MESSAGE, NOTICE, REACTION, THREAD, WATCH,
};
use crate::{Followed, Notices};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const CY: &[u8] = b"cy-key";

fn chain() -> MockChain {
    seating(attribution::PROGRAM)
}

fn seating(notifications: &'static str) -> MockChain {
    let roles = MockHost::roles_with(notifications_trait::NAME, notifications);
    let mut chain = MockChain::founded(roles);
    chain.seat::<Attribution>(notifications);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.register(notifications, 900);
    chain.register(crate::PROGRAM, 901);
    super::rooms::seat(&mut chain);
    for (key, number, name) in [(ADA, 1, "Ada"), (BO, 2, "Bo"), (CY, 3, "Cy")] {
        chain.hold(key.to_vec(), number);
        chain.profile(Profile {
            number,
            name: name.into(),
            kind: Kind::User,
        });
    }
    chain
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn chat_source(message: &str) -> Source {
    Source {
        program: crate::PROGRAM.into(),
        object: Object::new(MESSAGE, message).unwrap(),
    }
}

fn relations(chain: &MockChain, source: Source) -> Option<Relations> {
    let asked = attribution::Query::Relations { source };
    let attribution::Reply::Relations(relations) =
        chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    relations
}

fn held(chain: &MockChain, source: Source) -> Vec<(u64, Reason)> {
    relations(chain, source)
        .map(|row| {
            row.relations
                .into_iter()
                .map(|relation| (relation.recipient, relation.reason))
                .collect()
        })
        .unwrap_or_default()
}

fn changes(chain: &MockChain, asked: attribution::Query) -> Vec<Change> {
    let attribution::Reply::Changes(page) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    page.items
}

fn changes_to(chain: &MockChain, recipient: u64) -> Vec<(String, Reason, Changed)> {
    let page = PageRequest::every();
    changes(chain, attribution::Query::Changes { page })
        .into_iter()
        .filter(|change| change.recipient == recipient)
        .map(|change| {
            (
                change.source.object.id().to_owned(),
                change.reason,
                change.kind,
            )
        })
        .collect()
}

fn post(chain: &MockChain, key: &[u8], channel: &str, id: &str, text: &str) {
    post_in(chain, key, channel, id, text, None);
}

fn post_in(
    chain: &MockChain,
    key: &[u8],
    channel: &str,
    id: &str,
    text: &str,
    thread: Option<u64>,
) {
    let op = Op::Post {
        at: at(channel, thread),
        message_id: id.into(),
        blocks: crate::parse_message(text),
        in_timeline: false,
    };
    chain.submit(signed(key), crate::PROGRAM, &op).unwrap();
}

fn direct() -> Reason {
    Reason::Defined(DIRECT.into())
}

fn agent_on(chain: &MockChain, key: &[u8], number: u64) {
    chain.hold(key.to_vec(), number);
    chain.profile(Profile {
        number,
        name: format!("Agent {number}"),
        kind: Kind::Program {
            script: None,
            manager: 1,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Active,
        },
    });
}

fn in_thread() -> Reason {
    Reason::Defined(THREAD.into())
}

fn listening() -> Reason {
    Reason::Defined(LISTEN.into())
}

fn open_general(chain: &MockChain) {
    open_on(
        chain,
        "general",
        super::open(crate::Posting::Anyone),
        crate::Principal::Account(1),
    );
}

#[test]
fn chat_reports_each_messages_mentions_and_a_direct_messages_counterpart() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "plain", "no one in particular");
    assert_eq!(relations(&chain, chat_source("plain")), None);

    post(&chain, ADA, "general", "m1", "hi <@2> and <@1>");
    assert_eq!(held(&chain, chat_source("m1")), [(2, Reason::Mention)]);
    let edit = Op::Edit {
        resource: room("general"),
        seq: 2,
        blocks: crate::parse_message("only you, <@3>"),
        base_rev: Some(0),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &edit).unwrap();
    assert_eq!(held(&chain, chat_source("m1")), [(3, Reason::Mention)]);
    let delete = Op::Delete {
        resource: room("general"),
        seq: 2,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &delete).unwrap();
    let row = relations(&chain, chat_source("m1")).unwrap();
    assert_eq!((row.revision, row.relations), (3, Vec::new()));
    assert_eq!(
        changes_to(&chain, 2),
        [
            ("m1".to_owned(), Reason::Mention, Changed::Added),
            ("m1".to_owned(), Reason::Mention, Changed::Withdrawn)
        ]
    );
    assert_eq!(
        changes_to(&chain, 3),
        [
            ("m1".to_owned(), Reason::Mention, Changed::Added),
            ("m1".to_owned(), Reason::Mention, Changed::Withdrawn)
        ]
    );

    let room = dm_on(&chain, 1, 2);
    post(&chain, ADA, &room, "d1", "a word");
    post(&chain, BO, &room, "d2", "back to you, <@1>");
    assert_eq!(held(&chain, chat_source("d1")), [(2, direct())]);
    assert_eq!(
        held(&chain, chat_source("d2")),
        [(1, Reason::Mention), (1, direct())]
    );
    let asked = attribution::Query::ChangesOf {
        source: chat_source("d2"),
        page: PageRequest::every(),
    };
    let Change { actor, cause, .. } = changes(&chain, asked).remove(0);
    assert_eq!(actor, Actor::Account(2));
    assert!(matches!(cause, Cause::Message(_)));
}

#[test]
fn a_typed_name_reaches_attribution_as_a_picked_mention_does() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "typed", "thanks @bo.");
    assert_eq!(held(&chain, chat_source("typed")), [(2, Reason::Mention)]);
    post(&chain, ADA, "general", "unknown", "thanks @nobody");
    assert_eq!(relations(&chain, chat_source("unknown")), None);
    let edit = Op::Edit {
        resource: room("general"),
        seq: 2,
        blocks: crate::parse_message("thanks @Ada and @bo"),
        base_rev: Some(0),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &edit).unwrap();
    assert_eq!(held(&chain, chat_source("unknown")), [(2, Reason::Mention)]);
}

#[test]
fn a_thread_reply_relates_everyone_who_took_part_before_it() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    assert_eq!(relations(&chain, chat_source("root")), None);
    post_in(&chain, BO, "general", "b1", "an answer", Some(1));
    assert_eq!(held(&chain, chat_source("b1")), [(1, in_thread())]);
    post_in(&chain, CY, "general", "c1", "another", Some(1));
    assert_eq!(
        held(&chain, chat_source("c1")),
        [(1, in_thread()), (2, in_thread())]
    );
    post_in(&chain, BO, "general", "b2", "and <@1>", Some(1));
    assert_eq!(
        held(&chain, chat_source("b2")),
        [(1, Reason::Mention), (1, in_thread()), (3, in_thread())]
    );
    let edit = Op::Edit {
        resource: room("general"),
        seq: 3,
        blocks: crate::parse_message("another, edited"),
        base_rev: Some(0),
    };
    chain.submit(signed(CY), crate::PROGRAM, &edit).unwrap();
    assert_eq!(
        held(&chain, chat_source("c1")),
        [(1, in_thread()), (2, in_thread())]
    );
    post(&chain, CY, "general", "elsewhere", "a new topic");
    assert_eq!(relations(&chain, chat_source("elsewhere")), None);
}

fn listen(chain: &MockChain, key: &[u8], channel: &str, listening: bool) -> Result<(), String> {
    let op = Op::Listen {
        resource: room(channel),
        listening,
    };
    chain
        .submit(signed(key), crate::PROGRAM, &op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn listened(chain: &MockChain, account: u64) -> Vec<crate::Resource> {
    let asked = crate::Query::Listening {
        account,
        page: PageRequest::every(),
    };
    let crate::Reply::Listening(page) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

#[test]
fn a_listener_is_related_to_each_new_message_in_its_channel_it_relates_to_in_no_other_way() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "before", "before anyone listens");
    chain.at(2, 0);
    listen(&chain, BO, "general", true).unwrap();
    listen(&chain, CY, "general", true).unwrap();
    listen(&chain, CY, "general", true).unwrap();
    assert_eq!(listened(&chain, 2), [room("general")]);
    assert!(listened(&chain, 1).is_empty());

    post(&chain, ADA, "general", "m1", "a plain message");
    assert_eq!(
        held(&chain, chat_source("m1")),
        [(2, listening()), (3, listening())]
    );
    post(&chain, BO, "general", "m2", "hi <@3>");
    assert_eq!(
        held(&chain, chat_source("m2")),
        [(3, Reason::Mention)],
        "a mention wins, and the author hears nothing of its own"
    );
    post_in(&chain, CY, "general", "m3", "a reply", Some(1));
    assert_eq!(
        held(&chain, chat_source("m3")),
        [(1, in_thread()), (2, listening())]
    );
    let edit = Op::Edit {
        resource: room("general"),
        seq: 1,
        blocks: crate::parse_message("before anyone listens, edited"),
        base_rev: Some(0),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &edit).unwrap();
    assert_eq!(relations(&chain, chat_source("before")), None);

    listen(&chain, BO, "general", false).unwrap();
    assert!(listened(&chain, 2).is_empty());
    post(&chain, ADA, "general", "m4", "after Bo stopped");
    assert_eq!(held(&chain, chat_source("m4")), [(3, listening())]);
    open_on(
        &chain,
        "random",
        super::open(crate::Posting::Anyone),
        crate::Principal::Account(1),
    );
    post(&chain, ADA, "random", "r1", "nobody listens here");
    assert_eq!(relations(&chain, chat_source("r1")), None);
    assert_eq!(
        listen(&chain, BO, "nowhere", true),
        Err(code::NOT_FOUND.to_owned())
    );
}

#[test]
fn off_silences_a_person_in_a_direct_room_but_never_an_agent() {
    let chain = chain();
    chain.profile(Profile {
        number: 4,
        name: "Scout".into(),
        kind: Kind::Program {
            script: None,
            manager: 1,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Active,
        },
    });
    let person = dm_on(&chain, 1, 2);
    set_notices(&chain, BO, &person, Some(Notices::Off));
    post(&chain, ADA, &person, "d1", "a word, <@2>");
    assert_eq!(relations(&chain, chat_source("d1")), None);

    let agent = dm_on(&chain, 2, 4);
    let off = Op::ChooseForMany {
        accounts: vec![4],
        resource: room(&agent),
        listening: false,
        notices: Some(Notices::Off),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &off).unwrap();
    post(&chain, BO, &agent, "d2", "a word");
    assert_eq!(held(&chain, chat_source("d2")), [(4, direct())]);
}

fn set_notices(chain: &MockChain, key: &[u8], channel: &str, notices: Option<Notices>) {
    let op = Op::SetNotices {
        resource: room(channel),
        notices,
    };
    chain.submit(signed(key), crate::PROGRAM, &op).unwrap();
}

fn notices_cut(chain: &MockChain, account: u64) -> Vec<(crate::Resource, Notices)> {
    let asked = crate::Query::Notices {
        account,
        page: PageRequest::every(),
    };
    let crate::Reply::Notices(page) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

#[test]
fn a_rooms_notices_are_one_choice_listening_among_them() {
    let chain = chain();
    open_general(&chain);
    let general = |notices| vec![(room("general"), notices)];
    listen(&chain, BO, "general", true).unwrap();
    set_notices(&chain, BO, "general", Some(Notices::Mentions));
    assert_eq!(notices_cut(&chain, 2), general(Notices::Mentions));
    assert!(listened(&chain, 2).is_empty(), "cut, Bo no longer listens");
    set_notices(&chain, BO, "general", Some(Notices::Off));
    assert_eq!(notices_cut(&chain, 2), general(Notices::Off));
    assert!(notices_cut(&chain, 3).is_empty());

    listen(&chain, BO, "general", true).unwrap();
    assert!(
        notices_cut(&chain, 2).is_empty(),
        "listening takes the cut off"
    );
    assert_eq!(listened(&chain, 2), [room("general")]);
    set_notices(&chain, BO, "general", None);
    assert!(notices_cut(&chain, 2).is_empty());
    assert!(listened(&chain, 2).is_empty(), "the default is neither");
}

fn followed(chain: &MockChain, channel: &str, account: u64, roots: &[u64]) -> Followed {
    let asked = Query::Followed {
        resource: room(channel),
        account,
        roots: roots.to_vec(),
    };
    let crate::Reply::Followed(followed) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    followed
}

#[test]
fn where_an_account_is_comes_from_its_seat_and_what_mentioned_it() {
    let chain = chain();
    open_general(&chain);
    post(&chain, BO, "general", "m1", "a topic");
    post_in(&chain, ADA, "general", "m2", "a reply", Some(1));
    post_in(
        &chain,
        ADA,
        "general",
        "m3",
        "what do you think, <@3>?",
        Some(1),
    );
    post(&chain, CY, "general", "m4", "hello");
    post(&chain, CY, "general", "m5", "again");
    post(&chain, ADA, "general", "m6", "<@2> have a look");
    post_in(&chain, CY, "general", "m7", "a reply", Some(6));
    let at = |room, threads| Followed {
        room,
        threads,
        direct: false,
    };
    let general = |account| followed(&chain, "general", account, &[1, 6]);
    assert_eq!(
        general(1),
        at(Some(0), vec![(1, 2), (6, 6)]),
        "Ada opened it"
    );
    assert_eq!(
        general(2),
        at(None, vec![(1, 1), (6, 6)]),
        "posting follows no one: the resource's program does"
    );
    assert_eq!(general(3), at(None, vec![(1, 3), (6, 7)]));

    open_on(
        &chain,
        "team",
        super::open(crate::Posting::Asked),
        crate::Principal::Account(1),
    );
    seat_on(&chain, "team", 2, true);
    assert_eq!(followed(&chain, "team", 2, &[]), at(Some(0), vec![]));
    assert_eq!(followed(&chain, "team", 3, &[]), at(None, vec![]));
}

#[test]
fn a_post_stands_when_no_attribution_is_seated() {
    let mut chain = MockChain::default();
    identity_role::mock::answer_identity(&chain);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    super::rooms::seat(&mut chain);
    chain.hold(ADA.to_vec(), 1);
    open_on(
        &chain,
        "general",
        super::open(crate::Posting::Anyone),
        crate::Principal::Account(1),
    );
    post(&chain, ADA, "general", "m1", "hi <@2>");
    let asked = crate::Query::MessageById {
        message_id: "m1".into(),
    };
    let crate::Reply::Message(Some(_)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!()
    };
}

#[test]
fn a_mention_is_reported_to_whichever_program_fills_the_notifications_role() {
    const SEATED: &str = "notices";
    let chain = seating(SEATED);
    open_general(&chain);
    post(&chain, ADA, "general", "m1", "hi <@2>");
    let asked = attribution::Query::LiveNotices {
        recipient: 2,
        page: PageRequest::every(),
    };
    let answer = chain.query(SEATED, &asked).unwrap();
    let attribution::Reply::Notices(page) = answer else {
        panic!()
    };
    let told: Vec<_> = (page.items.into_iter())
        .map(|notice| (notice.change.source.object.id().to_owned(), notice.strength))
        .collect();
    let alert = notifications_trait::Strength::Alert;
    assert_eq!(told, [("m1".to_owned(), alert)]);
}

fn told_at(chain: &MockChain, recipient: u64) -> Vec<(String, Strength)> {
    let asked = attribution::Query::LiveNotices {
        recipient,
        page: PageRequest::every(),
    };
    let answer = chain.query(attribution::PROGRAM, &asked).unwrap();
    let attribution::Reply::Notices(page) = answer else {
        panic!()
    };
    (page.items.into_iter())
        .map(|notice| (notice.change.source.object.id().to_owned(), notice.strength))
        .collect()
}

#[test]
fn only_a_tag_alerts_and_a_thread_reply_is_listed_quietly() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "m1", "hi <@2>");
    post_in(&chain, BO, "general", "b1", "an answer", Some(1));
    assert_eq!(told_at(&chain, 2), [("m1".to_owned(), Strength::Alert)]);
    assert_eq!(told_at(&chain, 1), [("b1".to_owned(), Strength::Quiet)]);
}

#[test]
fn a_direct_message_that_names_its_counterpart_alerts_them_once_however_it_is_edited() {
    let chain = chain();
    let dm = dm_on(&chain, 1, 2);
    let alerts = || -> Vec<String> {
        (told_at(&chain, 2).into_iter())
            .filter(|(_, strength)| *strength == Strength::Alert)
            .map(|(message, _)| message)
            .collect()
    };
    let edit = |text: &str, rev| {
        let op = Op::Edit {
            resource: room(&dm),
            seq: 1,
            blocks: crate::parse_message(text),
            base_rev: Some(rev),
        };
        chain.submit(signed(ADA), crate::PROGRAM, &op).unwrap();
    };
    let named = || held(&chain, chat_source("d1")).contains(&(2, Reason::Mention));
    post(&chain, ADA, &dm, "d1", "a word for <@2>");
    assert!(named());
    assert_eq!(alerts(), ["d1"]);
    edit("a word", 0);
    assert!(!named());
    assert_eq!(alerts(), ["d1"]);
    edit("a word, <@2>", 1);
    assert!(named());
    assert_eq!(alerts(), ["d1"]);
}

#[test]
fn a_mention_relates_no_one_who_may_not_read_the_place() {
    let chain = chain();
    let room = dm_on(&chain, 1, 2);
    post(&chain, ADA, &room, "d1", "a word for <@3>");
    assert_eq!(held(&chain, chat_source("d1")), [(2, direct())]);
}

fn watch(chain: &MockChain, key: &[u8], channel: &str, watching: bool) -> Result<(), String> {
    let op = Op::Watch {
        resource: room(channel),
        watching,
    };
    chain
        .submit(signed(key), crate::PROGRAM, &op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn watched(chain: &MockChain, account: u64) -> Vec<crate::Resource> {
    let asked = crate::Query::Watching {
        account,
        page: PageRequest::every(),
    };
    let crate::Reply::Watching(page) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

fn chosen(chain: &MockChain, account: u64, channel: &str) -> (bool, Option<Notices>) {
    let asked = Query::Chosen {
        account,
        resource: room(channel),
    };
    let crate::Reply::Chosen { listening, notices } = chain.query(crate::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    (listening, notices)
}

#[test]
fn a_watcher_is_related_to_new_messages_and_its_choice_stays() {
    let chain = chain();
    open_general(&chain);
    chain.at(2, 0);
    set_notices(&chain, BO, "general", Some(Notices::Off));
    watch(&chain, BO, "general", true).unwrap();
    listen(&chain, CY, "general", true).unwrap();
    watch(&chain, CY, "general", true).unwrap();
    assert_eq!(watched(&chain, 2), [room("general")]);
    assert_eq!(chosen(&chain, 2, "general"), (false, Some(Notices::Off)));
    assert_eq!(chosen(&chain, 3, "general"), (true, None));

    let watching = || Reason::Defined(WATCH.into());
    post(&chain, ADA, "general", "m1", "a plain message");
    assert_eq!(
        held(&chain, chat_source("m1")),
        [(2, watching()), (3, listening())]
    );
    post(&chain, ADA, "general", "m2", "hi <@2>");
    assert_eq!(
        held(&chain, chat_source("m2")),
        [(2, watching()), (3, listening())],
        "Bo turned general off: a mention there is not for Bo, who still watches it"
    );
    watch(&chain, BO, "general", false).unwrap();
    assert!(watched(&chain, 2).is_empty());
    assert_eq!(chosen(&chain, 2, "general"), (false, Some(Notices::Off)));
    post(&chain, ADA, "general", "m3", "after Bo stopped");
    assert_eq!(held(&chain, chat_source("m3")), [(3, listening())]);
    assert_eq!(
        watch(&chain, BO, "nowhere", true),
        Err(code::NOT_FOUND.to_owned())
    );
}

#[test]
fn an_account_that_turned_a_conversation_off_is_related_to_nothing_said_there() {
    let chain = chain();
    open_general(&chain);
    chain.at(2, 0);
    set_notices(&chain, BO, "general", Some(Notices::Off));
    set_notices(&chain, CY, "general", Some(Notices::Mentions));
    post(&chain, ADA, "general", "m1", "hi <@2> and <@3>");
    assert_eq!(held(&chain, chat_source("m1")), [(3, Reason::Mention)]);
    assert!(changes_to(&chain, 2).is_empty());

    set_notices(&chain, BO, "general", None);
    post(&chain, ADA, "general", "m2", "again <@2>");
    assert_eq!(held(&chain, chat_source("m2")), [(2, Reason::Mention)]);
}

fn live_to(chain: &MockChain, recipient: u64) -> Vec<String> {
    let asked = attribution::Query::LiveNotices {
        recipient,
        page: PageRequest::every(),
    };
    let attribution::Reply::Notices(page) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    (page.items.into_iter())
        .map(|notice| notice.change.source.object.id().to_owned())
        .collect()
}

#[test]
fn a_message_deleted_after_its_recipient_turned_the_conversation_off_lets_the_recipient_go() {
    let chain = chain();
    open_general(&chain);
    chain.at(2, 0);
    post(&chain, ADA, "general", "m1", "hi <@2>");
    assert_eq!(live_to(&chain, 2), ["m1"]);
    set_notices(&chain, BO, "general", Some(Notices::Off));
    let delete = Op::Delete {
        resource: room("general"),
        seq: 1,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &delete).unwrap();
    assert!(held(&chain, chat_source("m1")).is_empty());
    assert!(
        live_to(&chain, 2).is_empty(),
        "attribution lets the mention go though Bo turned general off before the delete"
    );
}

#[test]
fn choose_for_many_for_one_account_chooses_as_its_manager_or_itself() {
    let chain = chain();
    chain.profile(Profile {
        number: 4,
        name: "Scout".into(),
        kind: Kind::Program {
            script: None,
            manager: 1,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Active,
        },
    });
    open_general(&chain);
    let choose_for = |key: &[u8], account: u64, listening, notices| {
        let op = Op::ChooseForMany {
            accounts: vec![account],
            resource: room("general"),
            listening,
            notices,
        };
        chain
            .submit(signed(key), crate::PROGRAM, &op)
            .map(drop)
            .map_err(|refusal| refusal.code)
    };
    choose_for(ADA, 4, true, None).unwrap();
    assert_eq!(listened(&chain, 4), [room("general")]);
    choose_for(ADA, 4, false, Some(Notices::Off)).unwrap();
    assert_eq!(chosen(&chain, 4, "general"), (false, Some(Notices::Off)));
    assert!(listened(&chain, 4).is_empty(), "one choice");
    let refused = [
        (BO, 4, true, None),
        (CY, 4, false, None),
        (ADA, 2, false, Some(Notices::Off)),
    ];
    for (key, account, listening, notices) in refused {
        let unauthorized = Err(code::UNAUTHORIZED.to_owned());
        assert_eq!(choose_for(key, account, listening, notices), unauthorized);
    }
    assert_eq!(chosen(&chain, 4, "general"), (false, Some(Notices::Off)));
    assert_eq!(chosen(&chain, 2, "general"), (false, None));
    choose_for(BO, 2, false, Some(Notices::Mentions)).unwrap();
    assert_eq!(
        chosen(&chain, 2, "general"),
        (false, Some(Notices::Mentions))
    );
    choose_for(ADA, 4, false, None).unwrap();
    assert_eq!(chosen(&chain, 4, "general"), (false, None));

    let hear = |key: &[u8], level| {
        let op = messaging_trait::Op::Hear {
            accounts: vec![4],
            resource: room("general"),
            level,
        };
        let op = ::program::within::Sealed::of::<messaging_trait::Op>(&op);
        chain
            .submit(signed(key), crate::PROGRAM, &op)
            .map(drop)
            .map_err(|refusal| refusal.code)
    };
    hear(ADA, messaging_trait::Level::All).unwrap();
    assert_eq!(chosen(&chain, 4, "general"), (true, None));
    let of_another = hear(BO, messaging_trait::Level::Off);
    assert_eq!(of_another, Err(code::UNAUTHORIZED.to_owned()));
}

#[test]
fn a_manager_chooses_for_several_accounts_at_once() {
    let chain = chain();
    for number in [4, 5] {
        chain.profile(Profile {
            number,
            name: format!("Scout {number}"),
            kind: Kind::Program {
                script: None,
                manager: 1,
                category: identity_role::Category::Agent,
                standing: identity_role::Standing::Active,
            },
        });
    }
    open_general(&chain);
    let choose = |key: &[u8], accounts: Vec<u64>, listening, notices| {
        let op = Op::ChooseForMany {
            accounts,
            resource: room("general"),
            listening,
            notices,
        };
        chain
            .submit(signed(key), crate::PROGRAM, &op)
            .map(drop)
            .map_err(|refusal| refusal.code)
    };
    let chosen_by = |accounts: Vec<u64>| {
        let asked = Query::ChosenBy {
            resource: room("general"),
            accounts,
        };
        let crate::Reply::ChosenBy(chosen) = chain.query(crate::PROGRAM, &asked).unwrap() else {
            panic!()
        };
        chosen
            .into_iter()
            .map(|chosen| (chosen.account, chosen.listening, chosen.notices))
            .collect::<Vec<_>>()
    };
    choose(ADA, vec![4, 5], true, None).unwrap();
    assert_eq!(chosen_by(vec![5, 4]), [(5, true, None), (4, true, None)]);
    let mentions = Some(Notices::Mentions);
    choose(ADA, vec![4, 5], false, mentions).unwrap();
    assert_eq!(
        chosen_by(vec![4, 5]),
        [(4, false, mentions), (5, false, mentions)]
    );
    assert!(listened(&chain, 4).is_empty(), "one choice");
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    let hush = Op::ChooseForMany {
        accounts: vec![4],
        resource: room("general"),
        listening: false,
        notices: None,
    };
    let refusal = chain.submit(signed(BO), crate::PROGRAM, &hush);
    let refusal = refusal.map(drop).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED);
    assert!(
        refusal.message.contains("Ask account 1 "),
        "it names who may: {}",
        refusal.message
    );
    assert_eq!(
        choose(ADA, vec![4, 2], false, Some(Notices::Off)),
        unauthorized
    );
    assert_eq!(chosen_by(vec![4]), [(4, false, mentions)], "none written");
    assert_eq!(
        choose(ADA, vec![4], true, Some(Notices::Off)),
        Err(code::INVALID_INPUT.to_owned())
    );
    choose(ADA, vec![4, 5], false, None).unwrap();
    assert_eq!(chosen_by(vec![4, 5]), [(4, false, None), (5, false, None)]);
}

fn notify(chain: &MockChain, key: &[u8], id: &str, concerns: Vec<u64>) -> Result<(), String> {
    let op = Op::Notify {
        at: at("general", None),
        message_id: id.into(),
        notice: crate::Notice {
            kind: "pod".into(),
            group: "builds-1".into(),
            subject: "pod builds-1".into(),
            link: None,
            status: crate::message::Status::Failed,
            detail: "exit code 1".into(),
            concerns,
        },
        by: None,
        text: None,
    };
    chain
        .submit(signed(key), crate::PROGRAM, &op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

#[test]
fn a_notice_is_told_to_the_accounts_it_concerns_and_to_no_listener() {
    let chain = chain();
    open_general(&chain);
    chain.at(2, 0);
    listen(&chain, BO, "general", true).unwrap();
    watch(&chain, CY, "general", true).unwrap();
    let noticed = || Reason::Defined(NOTICE.into());
    notify(&chain, ADA, "n1", vec![3, 2]).unwrap();
    assert_eq!(
        held(&chain, chat_source("n1")),
        [(2, noticed()), (3, noticed())]
    );
    notify(&chain, ADA, "n2", vec![1]).unwrap();
    assert_eq!(
        held(&chain, chat_source("n2")),
        [(3, Reason::Defined(WATCH.into()))],
        "its author is told nothing of its own, Bo only listens, and Cy's wait still sees it"
    );
    let asked = crate::Query::MessageById {
        message_id: "n1".into(),
    };
    let crate::Reply::Message(Some(row)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(row.text, "pod builds-1 failed — exit code 1");
    let submit = |op: crate::Op| {
        chain
            .submit(signed(ADA), crate::PROGRAM, &op)
            .map(drop)
            .map_err(|refusal| refusal.code)
    };
    let as_block = Op::Post {
        at: at("general", None),
        message_id: "forged".into(),
        blocks: row.blocks.clone(),
        in_timeline: false,
    };
    assert_eq!(submit(as_block), Err(code::INVALID_INPUT.to_owned()));
    let edit = Op::Edit {
        resource: room("general"),
        seq: row.seq,
        blocks: crate::parse_message("changed"),
        base_rev: Some(0),
    };
    assert_eq!(submit(edit), Err(code::WRONG_STATE.to_owned()));
    assert_eq!(
        notify(&chain, ADA, "n3", vec![99]),
        Err(code::INVALID_INPUT.to_owned()),
        "a notice concerns accounts that exist"
    );
}

#[test]
fn notify_with_by_makes_its_account_follow_the_lines_thread_and_tells_it_nothing_of_the_line() {
    let chain = chain();
    open_general(&chain);
    chain.at(2, 0);
    let notice = crate::Notice {
        kind: "change".into(),
        group: "merged project 1".into(),
        subject: "project #1".into(),
        link: None,
        status: crate::message::Status::Passed,
        detail: "merged into main".into(),
        concerns: vec![2],
    };
    let line = Op::Notify {
        at: at("general", None),
        message_id: "merged".into(),
        notice,
        by: Some(crate::Principal::Account(3)),
        text: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &line).unwrap();
    let noticed = Reason::Defined(NOTICE.into());
    assert_eq!(held(&chain, chat_source("merged")), [(2, noticed)]);
    post_in(&chain, BO, "general", "why", "why this way?", Some(1));
    assert_eq!(
        held(&chain, chat_source("why")),
        [(1, in_thread()), (3, in_thread())]
    );
    let by_whom = |message_id: &str, by| Op::Notify {
        at: at("general", None),
        message_id: message_id.into(),
        notice: crate::Notice {
            kind: "change".into(),
            group: "g".into(),
            subject: "s".into(),
            link: None,
            status: crate::message::Status::Note,
            detail: String::new(),
            concerns: Vec::new(),
        },
        by: Some(by),
        text: None,
    };
    let unknown = by_whom("nobody", crate::Principal::Account(99));
    let refused = chain
        .submit(signed(ADA), crate::PROGRAM, &unknown)
        .unwrap_err();
    assert_eq!(
        refused.code,
        code::INVALID_INPUT,
        "by is an account that exists"
    );
    let root = by_whom("root", crate::Principal::Root);
    let refused = chain
        .submit(signed(ADA), crate::PROGRAM, &root)
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "by is never root");
}

#[test]
fn notify_with_text_writes_it_under_the_notice_and_tells_only_its_concerns() {
    let chain = chain();
    open_general(&chain);
    chain.at(2, 0);
    let notice = || crate::Notice {
        kind: "change".into(),
        group: "review 1 project 1".into(),
        subject: "project #1".into(),
        link: None,
        status: crate::message::Status::Note,
        detail: "review 1: commented".into(),
        concerns: vec![2],
    };
    let said = |message_id: &str, text: Option<&str>| Op::Notify {
        at: at("general", None),
        message_id: message_id.into(),
        notice: notice(),
        by: Some(crate::Principal::Account(3)),
        text: text.map(str::to_owned),
    };
    let row_of = |message_id: &str| {
        let asked = crate::Query::MessageById {
            message_id: message_id.into(),
        };
        let crate::Reply::Message(Some(row)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
            panic!("{message_id} was written")
        };
        row
    };
    let text = "Name the **reason**, <@3>.\n`a:1`\nWhy 2?";
    let reviewed = said("reviewed", Some(text));
    chain
        .submit(signed(ADA), crate::PROGRAM, &reviewed)
        .unwrap();
    let row = row_of("reviewed");
    let mut blocks = vec![crate::Block::Notice(notice())];
    blocks.extend(crate::parse_message(text));
    assert_eq!(row.blocks, blocks);
    assert_eq!(row.notice(), Some(&notice()));
    assert_eq!(
        held(&chain, chat_source("reviewed")),
        [(2, Reason::Defined(NOTICE.into()))],
        "a mention in a notice's text tells no one"
    );
    for (id, nothing) in [("bare", None), ("blank", Some(" \n "))] {
        chain
            .submit(signed(ADA), crate::PROGRAM, &said(id, nothing))
            .unwrap();
        assert_eq!(row_of(id).blocks, [crate::Block::Notice(notice())]);
    }
    let edit = Op::Edit {
        resource: room("general"),
        seq: row.seq,
        blocks: crate::parse_message("changed"),
        base_rev: Some(0),
    };
    let refused = chain
        .submit(signed(ADA), crate::PROGRAM, &edit)
        .unwrap_err();
    assert_eq!(
        refused.code,
        code::WRONG_STATE,
        "a notice with text is never edited"
    );
}

fn react(chain: &MockChain, key: &[u8], seq: u64, on: bool) {
    let emoji = "👍".to_owned();
    let op = match on {
        true => Op::React {
            resource: room("general"),
            seq,
            emoji,
            on: true,
        },
        false => Op::React {
            resource: room("general"),
            seq,
            emoji,
            on: false,
        },
    };
    chain.submit(signed(key), crate::PROGRAM, &op).unwrap();
}

fn reaction_source(id: &str) -> Source {
    Source {
        program: crate::PROGRAM.into(),
        object: Object::new(REACTION, id).unwrap(),
    }
}

#[test]
fn a_reaction_on_a_namespaced_programs_place_is_an_object_attribution_names() {
    let kept = crate::attributed::reaction_id("rooms room general", 1, 1, "👍");
    assert_eq!(kept, "rooms room general:1:1:f09f918d");
    let namespaced = "ducktape-industries/chat room general";
    let id = crate::attributed::reaction_id(namespaced, 1, 1, "👍");
    assert!(!id.contains('/'), "{id}");
    assert_ne!(
        id,
        crate::attributed::reaction_id("ducktape-industries/chat room other", 1, 1, "👍")
    );
}

#[test]
fn a_reaction_relates_its_reactor_to_the_messages_author_until_it_is_taken_back() {
    let chain = chain();
    open_general(&chain);
    post(&chain, BO, "general", "m1", "a topic");
    react(&chain, ADA, 1, true);
    let ada = "rooms room general:1:1:f09f918d";
    let reacted = crate::attributed::Reacted {
        message_id: "m1".into(),
        emoji: "👍".into(),
    };
    let row = relations(&chain, reaction_source(ada)).expect("the reaction is reported");
    assert_eq!(row.revision, 1);
    assert_eq!(
        row.relations,
        [Relation {
            recipient: 2,
            reason: Reason::Defined(REACTION.into()),
            detail: abi::encode(&reacted),
        }]
    );
    react(&chain, ADA, 1, true);
    react(&chain, ADA, 1, false);
    react(&chain, ADA, 1, true);
    let reaction = || Reason::Defined(REACTION.into());
    assert_eq!(
        changes_to(&chain, 2),
        [
            (ada.into(), reaction(), Changed::Added),
            (ada.into(), reaction(), Changed::Withdrawn),
            (ada.into(), reaction(), Changed::Added)
        ]
    );
    assert!(
        changes_to(&chain, 1).is_empty(),
        "the reactor hears nothing"
    );
    react(&chain, BO, 1, true);
    assert_eq!(
        relations(&chain, reaction_source("rooms room general:1:2:f09f918d")),
        None,
        "a reaction on one's own message tells no one"
    );
    let delete = Op::Delete {
        resource: room("general"),
        seq: 1,
    };
    chain.submit(signed(BO), crate::PROGRAM, &delete).unwrap();
    let row = relations(&chain, reaction_source(ada)).unwrap();
    assert_eq!(
        (row.revision, row.relations),
        (4, Vec::new()),
        "a deleted message takes its reactions back"
    );
}

#[test]
fn a_reaction_tells_nothing_to_an_author_who_turned_the_conversation_off() {
    let chain = chain();
    open_general(&chain);
    chain.at(2, 0);
    post(&chain, BO, "general", "m1", "a topic");
    set_notices(&chain, BO, "general", Some(Notices::Off));
    react(&chain, ADA, 1, true);
    assert_eq!(
        relations(&chain, reaction_source("rooms room general:1:1:f09f918d")),
        None
    );
    assert!(changes_to(&chain, 2).is_empty());
    assert!(live_to(&chain, 2).is_empty());
}

#[test]
fn a_reaction_stands_when_no_attribution_is_seated() {
    let mut chain = MockChain::default();
    identity_role::mock::answer_identity(&chain);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    super::rooms::seat(&mut chain);
    chain.hold(ADA.to_vec(), 1);
    chain.hold(BO.to_vec(), 2);
    open_general(&chain);
    post(&chain, BO, "general", "m1", "a topic");
    react(&chain, ADA, 1, true);
    let asked = crate::Query::MessageById {
        message_id: "m1".into(),
    };
    let crate::Reply::Message(Some(row)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(row.reactions.len(), 1);
}

#[test]
fn an_account_the_root_or_an_earlier_reply_mentions_takes_part_in_the_thread() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question for <@2>");
    post_in(&chain, ADA, "general", "r1", "and <@3> too", Some(1));
    post_in(&chain, ADA, "general", "r2", "anyone?", Some(1));
    assert_eq!(
        held(&chain, chat_source("r2")),
        [(2, in_thread()), (3, in_thread())]
    );
}

#[test]
fn a_call_to_agents_relates_each_agent_in_the_room_wherever_it_is_said_and_no_person() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    for (key, number) in [(scout, 4), (b"ranger-key".as_slice(), 5)] {
        chain.hold(key.to_vec(), number);
        chain.profile(Profile {
            number,
            name: format!("Agent {number}"),
            kind: Kind::Program {
                script: None,
                manager: 1,
                category: identity_role::Category::Agent,
                standing: identity_role::Standing::Active,
            },
        });
    }
    open_general(&chain);
    listen(&chain, scout, "general", true).unwrap();
    listen(&chain, BO, "general", true).unwrap();
    post(&chain, ADA, "general", "m1", "@agents look");
    let agents = Reason::Defined(AGENTS.into());
    assert_eq!(
        held(&chain, chat_source("m1")),
        [(2, listening()), (4, agents.clone())]
    );
    post_in(&chain, ADA, "general", "m2", "@agents in a thread", Some(1));
    assert_eq!(
        held(&chain, chat_source("m2")),
        [(2, listening()), (4, agents.clone())]
    );
    post_in(&chain, scout, "general", "m3", "on it", Some(1));
    post_in(&chain, ADA, "general", "m4", "@agents and then?", Some(1));
    assert_eq!(
        held(&chain, chat_source("m4")),
        [(2, listening()), (4, agents.clone()), (4, in_thread())],
        "one that took part in the thread before is called too"
    );
    post_in(&chain, ADA, "general", "m5", "@agents <@4>", Some(1));
    assert!(
        !held(&chain, chat_source("m5")).contains(&(4, agents)),
        "one tagged beside the call is tagged"
    );
}

#[test]
fn a_call_to_agents_relates_only_the_agents_the_rooms_program_counts_in_it() {
    let chain = chain();
    agent_on(&chain, b"scout-key", 4);
    agent_on(&chain, b"ranger-key", 5);
    open_general(&chain);
    let members = Op::RegisterMembers {
        members: super::rooms::members_tags(),
    };
    let rooms = Origin::Program(super::rooms::ROOMS.into());
    chain.submit(rooms, crate::PROGRAM, &members).unwrap();
    listen(&chain, b"scout-key", "general", true).unwrap();
    seat_on(&chain, "general", 5, true);
    post(&chain, ADA, "general", "m1", "@agents look");
    let agents = Reason::Defined(AGENTS.into());
    assert_eq!(
        held(&chain, chat_source("m1")),
        [(4, listening()), (5, agents)]
    );
}

#[test]
fn a_call_to_the_room_relates_each_person_in_it_and_a_persons_here_each_agent_too() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    chain.hold(scout.to_vec(), 4);
    chain.profile(Profile {
        number: 4,
        name: "Scout".into(),
        kind: Kind::Program {
            script: None,
            manager: 1,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Active,
        },
    });
    open_general(&chain);
    listen(&chain, scout, "general", true).unwrap();
    let seat = Op::Follow {
        resource: room("general"),
        account: 3,
        following: true,
    };
    chain.submit(signed(CY), crate::PROGRAM, &seat).unwrap();
    let channel = Reason::Defined(CHANNEL.into());
    let here = Reason::Defined(HERE.into());
    let agents = Reason::Defined(AGENTS.into());
    post(&chain, ADA, "general", "m1", "@channel look");
    assert_eq!(
        held(&chain, chat_source("m1")),
        [(3, channel.clone()), (4, listening())]
    );
    post(&chain, ADA, "general", "m2", "@here look");
    assert_eq!(
        held(&chain, chat_source("m2")),
        [(3, here.clone()), (4, agents.clone())]
    );
    agent_on(&chain, b"ranger-key", 5);
    let words = "@here @agents look";
    post(&chain, b"ranger-key", "general", "by-agent", words);
    let by_agent = held(&chain, chat_source("by-agent"));
    assert!(by_agent.contains(&(3, here)), "{by_agent:?}");
    assert!(!by_agent.contains(&(4, agents)), "{by_agent:?}");
    for (id, words) in [("all", "@all look"), ("everyone", "@everyone look")] {
        post(&chain, ADA, "general", id, words);
        let called = [(3, channel.clone()), (4, listening())];
        assert_eq!(held(&chain, chat_source(id)), called, "{words}");
    }
    set_notices(&chain, CY, "general", Some(Notices::Off));
    post(&chain, ADA, "general", "m3", "@all look");
    assert_eq!(held(&chain, chat_source("m3")), [(4, listening())]);
}

#[test]
fn a_message_reaches_a_listener_as_an_answer_or_a_call_before_it_does_as_listened_to() {
    let chain = chain();
    open_general(&chain);
    listen(&chain, BO, "general", true).unwrap();
    listen(&chain, CY, "general", true).unwrap();
    let seat = Op::Follow {
        resource: room("general"),
        account: 3,
        following: true,
    };
    chain.submit(signed(CY), crate::PROGRAM, &seat).unwrap();
    post(&chain, ADA, "general", "root", "a question");
    post_in(&chain, CY, "general", "answer", "an answer", Some(1));
    post_in(&chain, ADA, "general", "thanks", "thank you", Some(1));
    assert_eq!(
        held(&chain, chat_source("thanks")),
        [(2, listening()), (3, in_thread())],
        "Cy listens too, and is in the thread"
    );
    post(&chain, ADA, "general", "call", "@here look");
    let here = Reason::Defined(HERE.into());
    assert_eq!(
        held(&chain, chat_source("call")),
        [(2, here.clone()), (3, here)]
    );
}

#[test]
fn reached_answers_the_people_a_post_relates_and_whom_it_tags() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    let quiet: &[u8] = b"quiet-key";
    agent_on(&chain, scout, 4);
    agent_on(&chain, quiet, 5);
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    post_in(&chain, scout, "general", "answer", "an answer", Some(1));
    post_in(&chain, quiet, "general", "aside", "an aside", Some(1));
    post_in(&chain, BO, "general", "follow", "and then?", Some(1));
    post(&chain, CY, "general", "tag", "<@2> and <@5> look");
    listen(&chain, quiet, "general", true).unwrap();
    post_in(&chain, CY, "general", "call", "@here look", Some(1));
    let reached = |message_id: &str| {
        let asked = Query::Reached {
            message_id: message_id.into(),
            page: PageRequest::every(),
        };
        let reply: crate::Reply = chain.query(crate::PROGRAM, &asked).unwrap();
        match reply {
            crate::Reply::Reached(page) => page.items,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        reached("follow"),
        [1],
        "the thread's person, not an agent it only relates"
    );
    assert_eq!(reached("answer"), [1]);
    assert_eq!(reached("tag"), [2, 5]);
    assert_eq!(
        reached("call"),
        [1, 2, 5],
        "the thread's people and the agent called, not one that is not in the room"
    );
    listen(&chain, scout, "general", true).unwrap();
    post(&chain, quiet, "general", "by-agent", "@here look");
    assert_eq!(
        reached("by-agent"),
        [1],
        "an agent's call reaches the room's people and no agent in it"
    );
    assert!(reached("no-such-message").is_empty());
}

fn uses_no_threads(chain: &MockChain) {
    let switch = Op::Switch {
        switch: crate::Switch::Threads,
        on: false,
    };
    let rooms = Origin::Program(super::rooms::ROOMS.into());
    chain.submit(rooms, crate::PROGRAM, &switch).unwrap();
}

#[test]
fn a_place_that_uses_no_threads_is_one_discussion_told_to_who_wrote_there_before() {
    let chain = chain();
    open_general(&chain);
    uses_no_threads(&chain);
    post(&chain, BO, "general", "first", "a thought");
    post(&chain, CY, "general", "second", "another");
    post(&chain, BO, "general", "third", "and more");
    assert!(held(&chain, chat_source("second")).contains(&(2, in_thread())));
    let third = held(&chain, chat_source("third"));
    assert!(third.contains(&(3, in_thread())));
    assert!(
        !third.iter().any(|(account, _)| *account == 2),
        "never its own author"
    );
}

#[test]
fn a_call_reaches_a_person_who_took_part_before_as_a_call() {
    let chain = chain();
    open_general(&chain);
    uses_no_threads(&chain);
    let seat = Op::Follow {
        resource: room("general"),
        account: 3,
        following: true,
    };
    chain.submit(signed(CY), crate::PROGRAM, &seat).unwrap();
    post(&chain, CY, "general", "first", "a thought");
    post(&chain, ADA, "general", "call", "@channel look");
    let held = held(&chain, chat_source("call"));
    assert!(held.contains(&(3, in_thread())), "{held:?}");
    assert!(
        held.contains(&(3, Reason::Defined(CHANNEL.into()))),
        "{held:?}"
    );
}

#[test]
fn a_notice_addresses_the_accounts_it_concerns() {
    use crate::attributed::{NOTICE, addressed};
    assert!(addressed(&Reason::Defined(NOTICE.into())));
    assert!(addressed(&Reason::Mention));
    assert!(!addressed(&in_thread()));
    assert!(!addressed(&listening()));
}

#[test]
fn a_rooms_top_level_is_not_told_to_who_wrote_there() {
    let chain = chain();
    open_general(&chain);
    post(&chain, BO, "general", "first", "a thought");
    post(&chain, CY, "general", "second", "another");
    assert!(!held(&chain, chat_source("second")).contains(&(2, in_thread())));
}

struct Broken;

impl ::program::Program for Broken {
    const NAME: &'static str = attribution::PROGRAM;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Broken: notifications_trait));

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }
}

impl notifications_trait::Notifications for Broken {
    fn report(
        _: &::program::ExecCtx,
        _: Vec<notifications_trait::Report>,
    ) -> Result<(), ::program::Error> {
        Err(::program::wrong_state("no notice is taken today"))
    }

    notifications_trait::tells_no_one!();
}

fn refusals(chain: &MockChain, message_id: &str) -> Vec<crate::Refused> {
    let asked = Query::Refused {
        message_id: message_id.into(),
    };
    let crate::Reply::Refused(refused) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("Refused answers Refused");
    };
    refused
}

#[test]
fn a_message_the_notifications_program_refuses_stands_and_says_so_until_it_is_taken() {
    let mut chain = chain();
    open_general(&chain);
    chain.seat::<Broken>(attribution::PROGRAM);
    post(&chain, ADA, "general", "m1", "hi <@2>");
    let kept = crate::Refused {
        program: attribution::PROGRAM.into(),
        files: Vec::new(),
        why: "no notice is taken today".into(),
    };
    assert_eq!(refusals(&chain, "m1"), [kept]);
    chain.seat::<Attribution>(attribution::PROGRAM);
    let edit = Op::Edit {
        resource: room("general"),
        seq: 1,
        blocks: crate::parse_message("hello <@2>"),
        base_rev: Some(0),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &edit).unwrap();
    assert_eq!(held(&chain, chat_source("m1")), [(2, Reason::Mention)]);
    assert!(refusals(&chain, "m1").is_empty());
}

fn worded(chain: &MockChain, seq: u64) -> Option<attribution::Words> {
    let asked = attribution::Query::Worded { seq };
    let attribution::Reply::Worded(worded) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    worded.unwrap().words
}

#[test]
fn a_mentions_notice_reads_as_the_message_it_is_told_for() {
    let chain = chain();
    open_general(&chain);
    post(
        &chain,
        ADA,
        "general",
        "m1",
        "it is live, <@2>\n\nreadback below",
    );
    let words = worded(&chain, 1).unwrap();
    assert_eq!(words.body, "Ada: it is live, @Bo readback below");
    let filed = words.filed.unwrap();
    assert_eq!(words.title, filed.title);
    assert_eq!(filed.program, super::rooms::ROOMS);
    let place = crate::link::path(&at("general", None), None).join("/");
    assert_eq!(filed.conversation, Some(place));
    let path = crate::link::path(&at("general", None), Some(1));
    let segments: Vec<&str> = path.iter().map(String::as_str).collect();
    assert_eq!(words.link, ducklink::path(crate::PROGRAM, &segments));
    let delete = Op::Delete {
        resource: room("general"),
        seq: 1,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &delete).unwrap();
    assert_eq!(worded(&chain, 1), None);
}

#[test]
fn a_notice_leaves_out_the_code_and_the_screens_of_a_message_that_says_more() {
    let chain = chain();
    open_general(&chain);
    let screen = "```json-render\n{\"root\": \"card\"}\n```";
    let fold = "<details>\n<summary>How</summary>\nby hand\n```\nmake\n```\n</details>";
    let both = format!("Two things are new, <@2>\n\n{screen}\n\n{fold}");
    post(&chain, ADA, "general", "m1", &both);
    let told = "Two things are new, @Bo How by hand";
    assert_eq!(said(&chain, 1).text, told);
    assert_eq!(worded(&chain, 1).unwrap().body, format!("Ada: {told}"));
}

fn told_of(chain: &MockChain, seq: u64) -> attribution::Told {
    let asked = attribution::Query::Told { seq };
    let attribution::Reply::Told(Some(told)) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    told.read().unwrap()
}

fn said(chain: &MockChain, seq: u64) -> notifier_trait::Said {
    let (program, said) = told_of(chain, seq).said.0.unwrap();
    assert_eq!(program, crate::PROGRAM);
    said.read().unwrap()
}

/// The newest notice the account holds.
fn newest_told(chain: &MockChain, recipient: u64) -> attribution::Told {
    let asked = attribution::Query::LiveNotices {
        recipient,
        page: attribution::PageRequest::default(),
    };
    let attribution::Reply::Notices(live) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    told_of(chain, live.items[0].change.seq)
}

fn answer(chain: &MockChain, key: &[u8], answer: Vec<u8>, text: &str) -> crate::MsgRow {
    let whole = [answer, abi::encode(&text.to_owned())].concat();
    let op: Op = abi::decode(&whole).unwrap();
    let Op::PostText { message_id, .. } = op.clone() else {
        panic!("an answer is a post of text: {op:?}");
    };
    chain.submit(signed(key), crate::PROGRAM, &op).unwrap();
    let asked = Query::MessageById { message_id };
    let crate::Reply::Message(Some(row)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("an answer is posted");
    };
    row
}

#[test]
fn a_rooms_notice_is_answered_in_the_messages_thread_and_once() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "m1", "it is live, <@2>");
    let told = said(&chain, 1);
    assert_eq!(told.by, Some(1));
    assert_eq!(told.room.as_deref(), Some("Room general"));
    assert_eq!(told.text, "it is live, @Bo");
    assert_eq!(told.picture, None);
    let posted = answer(&chain, BO, told.answer.unwrap(), "seen it");
    assert_eq!(posted.author, crate::Principal::Account(2));
    assert_eq!((posted.thread, posted.text.as_str()), (Some(1), "seen it"));
    assert_eq!(said(&chain, 1).answer, None);
    let thread = told_of(&chain, 1).thread.0;
    assert_eq!(thread, None, "said beside the others");
    assert_eq!(newest_told(&chain, 1).thread.0, Some(1), "a reply names it");
}

#[test]
fn a_direct_notice_is_answered_beside_the_message() {
    let chain = chain();
    let room = dm_on(&chain, 1, 2);
    post(&chain, ADA, &room, "m1", "are you there");
    let told = said(&chain, 1);
    assert_eq!(told.room, None, "said to its reader alone");
    let posted = answer(&chain, BO, told.answer.unwrap(), "here");
    assert_eq!((posted.thread, posted.text.as_str()), (None, "here"));
}

#[test]
fn a_notice_of_a_place_its_reader_may_not_post_in_offers_no_answer() {
    let chain = chain();
    open_on(
        &chain,
        "news",
        super::open(crate::Posting::Asked),
        crate::Principal::Account(1),
    );
    seat_on(&chain, "news", 1, true);
    post(&chain, ADA, "news", "m1", "released, <@2>");
    let told = said(&chain, 1);
    assert_eq!((told.by, told.answer), (Some(1), None));
}

#[test]
fn a_reports_notice_reads_who_reported_what_and_opens_the_report() {
    let mut chain = chain();
    super::owned_by(&mut chain, CY);
    open_general(&chain);
    post(&chain, ADA, "general", "m1", "something vile");
    let report = Op::Report {
        resource: room("general"),
        seq: Some(1),
        note: None,
    };
    chain.submit(signed(BO), crate::PROGRAM, &report).unwrap();
    let asked = attribution::Query::LiveNotices {
        recipient: 3,
        page: PageRequest::every(),
    };
    let attribution::Reply::Notices(told) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    let told = told.items.last().expect("the operator is told").change.seq;
    let words = worded(&chain, told).unwrap();
    assert_eq!(words.body, "Bo reported a message");
    let link = words.link.expect("a report opens at its own link");
    assert!(link.ends_with("/report/1"), "{link}");
}

#[test]
fn a_messages_words_are_told_to_the_notifications_role_alone() {
    let chain = chain();
    open_on(
        &chain,
        "aside",
        super::peers(&[1, 2]),
        crate::Principal::Account(1),
    );
    seat_on(&chain, "aside", 2, true);
    post(&chain, ADA, "aside", "m1", "<@2> between us");
    let asked = attribution::Query::Notice { seq: 1 };
    let attribution::Reply::Notice(Some(notice)) =
        chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    assert!(worded(&chain, 1).unwrap().body.contains("between us"));
    let asked = Query::Words {
        change: Box::new(notifier_trait::Reported(notice.change)),
    };
    let refused = chain.query_as::<_, crate::Reply>(signed(CY), crate::PROGRAM, &asked);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn an_upgrade_notes_who_takes_part_in_the_discussions_kept_before_it_was_noted() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    post(&chain, ADA, "general", "alone", "no one answered this");
    post_in(&chain, CY, "general", "reply", "an answer", Some(1));
    let run = || chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let noted = TAKING_PART.all(&run()).unwrap();
    assert!(!noted.is_empty());
    for (key, _) in &noted {
        TAKING_PART.remove(&run(), key);
    }
    post_in(&chain, ADA, "general", "again", "still asking", Some(1));
    let noted_live = TAKING_PART.all(&run()).unwrap();
    assert!(
        noted_live
            .iter()
            .any(|(key, seq)| *key == noted[0].0 && *seq > noted[0].1),
        "posting on notes the first author again, later, before the walk has read a message"
    );
    for gone in ["participant/", "mentioned/", "hearing-top-level/"] {
        run().set(format!("{gone}a row an earlier build kept"), b"1".to_vec());
    }
    moves::walked(run, crate::upgrade::MOVES);
    assert_eq!(TAKING_PART.all(&run()).unwrap(), noted);
    for gone in ["participant/", "mentioned/", "hearing-top-level/"] {
        let left = run().scan(::program::Range::prefix(gone));
        assert!(left.is_empty(), "{gone}");
    }
    post_in(&chain, BO, "general", "follow", "and then?", Some(1));
    let follow = held(&chain, chat_source("follow"));
    assert!(follow.contains(&(1, in_thread())) && follow.contains(&(3, in_thread())));
}
