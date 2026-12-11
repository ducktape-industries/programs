//! What chat tells attribution, with attribution seated beside it on a `MockChain`: each
//! message's mentions, a direct message's counterpart, and who took part in a thread before
//! a reply.
use super::rooms::{dm_on, open_on, seat_on};
use super::{at, room};
use crate::{Op, Query};
use ::program::{MockChain, Origin, code};
use attribution::{
    Actor, Attribution, Cause, Change, Kind as Changed, Object, PageRequest, Reason, Relation,
    Relations, Source,
};
use identity_contract::mock::Profiles as _;
use identity_contract::{Kind, Profile};

use crate::attributed::{
    AGENTS, CHANNEL, DIRECT, HERE, LISTEN, MESSAGE, NOTICE, REACTION, THREAD, TURN, WATCH,
};
use crate::state::{LAST_RESPONDERS, PARTICIPANTS, TAKING_PART};
use crate::{Followed, Notices};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const CY: &[u8] = b"cy-key";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Attribution>(attribution::PROGRAM);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.register(attribution::PROGRAM, 900);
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
        object: Object {
            kind: MESSAGE.into(),
            id: message.into(),
        },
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
    let asked = attribution::Query::ChangesTo {
        recipient,
        page: PageRequest::every(),
    };
    changes(chain, asked)
        .into_iter()
        .map(|change| (change.source.object.id, change.reason, change.kind))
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

fn turn() -> Reason {
    Reason::Defined(TURN.into())
}

fn agent_on(chain: &MockChain, key: &[u8], number: u64) {
    chain.hold(key.to_vec(), number);
    chain.profile(Profile {
        number,
        name: format!("Agent {number}"),
        kind: Kind::Program {
            script: None,
            manager: 1,
            category: identity_contract::Category::Agent,
            standing: identity_contract::Standing::Active,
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
            category: identity_contract::Category::Agent,
            standing: identity_contract::Standing::Active,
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
    assert_eq!(
        held(&chain, chat_source("d2")),
        [(4, direct()), (4, turn())]
    );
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
    identity_contract::mock::answer_identity(&chain);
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
    let asked = attribution::Query::LiveTo {
        recipient,
        page: PageRequest::every(),
    };
    changes(chain, asked)
        .into_iter()
        .map(|change| change.source.object.id)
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
            category: identity_contract::Category::Agent,
            standing: identity_contract::Standing::Active,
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
                category: identity_contract::Category::Agent,
                standing: identity_contract::Standing::Active,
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
    assert_eq!(choose(BO, vec![4], false, None), unauthorized);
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
        object: Object {
            kind: REACTION.into(),
            id: id.into(),
        },
    }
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
    identity_contract::mock::answer_identity(&chain);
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
fn a_top_level_call_to_agents_relates_each_agent_in_the_room_once_and_no_person() {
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
                category: identity_contract::Category::Agent,
                standing: identity_contract::Standing::Active,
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
        [(2, listening()), (4, agents), (4, turn())]
    );
    post_in(&chain, ADA, "general", "m2", "@agents in a thread", Some(1));
    assert_eq!(
        held(&chain, chat_source("m2")),
        [(2, listening()), (4, listening())]
    );
}

#[test]
fn a_call_to_the_room_relates_each_person_in_it_and_no_agent() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    chain.hold(scout.to_vec(), 4);
    chain.profile(Profile {
        number: 4,
        name: "Scout".into(),
        kind: Kind::Program {
            script: None,
            manager: 1,
            category: identity_contract::Category::Agent,
            standing: identity_contract::Standing::Active,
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
    post(&chain, ADA, "general", "m1", "@channel look");
    assert_eq!(
        held(&chain, chat_source("m1")),
        [(3, channel.clone()), (4, listening()), (4, turn())]
    );
    post(&chain, ADA, "general", "m2", "@here look");
    assert_eq!(
        held(&chain, chat_source("m2")),
        [(3, here), (4, listening()), (4, turn())]
    );
    set_notices(&chain, CY, "general", Some(Notices::Off));
    post(&chain, ADA, "general", "m3", "@all look");
    assert_eq!(
        held(&chain, chat_source("m3")),
        [(4, listening()), (4, turn())]
    );
}

#[test]
fn an_untagged_reply_passes_its_turn_to_the_threads_last_agent_once_however_it_is_edited() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    agent_on(&chain, scout, 4);
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    post_in(&chain, scout, "general", "answer", "an answer", Some(1));
    assert!(!held(&chain, chat_source("answer")).contains(&(1, turn())));
    post_in(&chain, BO, "general", "follow", "and then?", Some(1));
    assert!(held(&chain, chat_source("follow")).contains(&(4, turn())));
    let edit = Op::Edit {
        resource: room("general"),
        seq: 3,
        blocks: crate::parse_message("and then, really?"),
        base_rev: Some(0),
    };
    chain.submit(signed(BO), crate::PROGRAM, &edit).unwrap();
    assert!(held(&chain, chat_source("follow")).contains(&(4, turn())));
    let turns_to_scout = |kind: Changed| {
        (changes_to(&chain, 4).into_iter())
            .filter(|(_, reason, changed)| *reason == turn() && *changed == kind)
            .count()
    };
    assert_eq!(turns_to_scout(Changed::Added), 1);
    let delete = Op::Delete {
        resource: room("general"),
        seq: 3,
    };
    chain.submit(signed(BO), crate::PROGRAM, &delete).unwrap();
    assert_eq!(turns_to_scout(Changed::Withdrawn), 1);
}

#[test]
fn reached_answers_the_people_a_post_relates_whom_it_tags_and_the_agent_its_turn_went_to() {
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
        [1, 5],
        "the thread's person and the agent its turn went to, not an agent it only relates"
    );
    assert_eq!(reached("answer"), [1]);
    assert_eq!(reached("tag"), [2, 5]);
    assert!(reached("no-such-message").is_empty());
}

#[test]
fn fill_discussions_notes_who_takes_part_and_the_last_agent_of_each_discussion_kept_before() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    agent_on(&chain, scout, 4);
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    post_in(&chain, scout, "general", "answer", "an answer", Some(1));
    {
        let mut host = chain.host(crate::PROGRAM).borrow_mut();
        host.state
            .retain(|key, _| !LAST_RESPONDERS.owns(key) && !TAKING_PART.owns(key));
    }
    let mut from = None;
    let mut sent = 0;
    loop {
        let fill = Op::FillDiscussions { from, limit: 1 };
        let returned = chain.submit(signed(BO), crate::PROGRAM, &fill).unwrap();
        sent += 1;
        from = abi::decode::<Option<(String, u64)>>(&returned).unwrap();
        if from.is_none() {
            break;
        }
    }
    assert_eq!(sent, 2);
    post_in(&chain, BO, "general", "follow", "and then?", Some(1));
    let follow = held(&chain, chat_source("follow"));
    assert!(follow.contains(&(4, turn())));
    assert!(follow.contains(&(1, in_thread())));
}

#[test]
fn an_untagged_reply_after_an_agents_reply_that_tagged_another_agent_passes_to_its_author() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    let other: &[u8] = b"other-key";
    agent_on(&chain, scout, 4);
    agent_on(&chain, other, 5);
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    post_in(
        &chain,
        scout,
        "general",
        "answer",
        "<@5> has the rest",
        Some(1),
    );
    assert!(held(&chain, chat_source("answer")).contains(&(5, turn())));
    post_in(&chain, BO, "general", "follow", "and then?", Some(1));
    let follow = held(&chain, chat_source("follow"));
    assert!(follow.contains(&(4, turn())));
    assert!(!follow.contains(&(5, turn())));
}

#[test]
fn a_persons_untagged_reply_passes_to_the_agent_that_wrote_last_in_its_thread_over_one_answering() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    let quiet: &[u8] = b"quiet-key";
    agent_on(&chain, scout, 4);
    agent_on(&chain, quiet, 5);
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    let answer = |answering: bool| Op::Answer {
        resource: room("general"),
        thread: Some(1),
        answering,
    };
    chain
        .submit(signed(scout), crate::PROGRAM, &answer(true))
        .unwrap();
    let answering = || {
        let asked = Query::Answering {
            resource: room("general"),
            thread: Some(1),
            page: PageRequest::every(),
        };
        let reply: crate::Reply = chain.query(crate::PROGRAM, &asked).unwrap();
        match reply {
            crate::Reply::Answering(page) => page.items,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(answering(), [4]);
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
    post_in(&chain, BO, "general", "first", "anyone?", Some(1));
    assert_eq!(
        reached("first"),
        [1, 4],
        "no agent wrote there yet: the agent answering there"
    );
    post_in(&chain, quiet, "general", "aside", "an aside", Some(1));
    post_in(&chain, BO, "general", "follow", "and then?", Some(1));
    assert_eq!(
        reached("follow"),
        [1, 5],
        "the agent that wrote last there, over the one answering there"
    );
    chain
        .submit(signed(scout), crate::PROGRAM, &answer(false))
        .unwrap();
    assert!(answering().is_empty());
}

#[test]
fn a_reply_goes_to_the_agent_it_answers_before_the_agent_answering_at_its_room() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    let quiet: &[u8] = b"quiet-key";
    agent_on(&chain, scout, 4);
    agent_on(&chain, quiet, 5);
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    let answer = Op::Answer {
        resource: room("general"),
        thread: None,
        answering: true,
    };
    chain
        .submit(signed(scout), crate::PROGRAM, &answer)
        .unwrap();
    post_in(&chain, BO, "general", "unanswered", "anyone?", Some(1));
    assert!(held(&chain, chat_source("unanswered")).contains(&(4, turn())));
    post_in(&chain, quiet, "general", "asked", "which one?", Some(1));
    post_in(&chain, BO, "general", "reply", "the first", Some(1));
    let reply = held(&chain, chat_source("reply"));
    assert!(reply.contains(&(5, turn())));
    assert!(!reply.contains(&(4, turn())));
}

#[test]
fn a_persons_tag_hands_the_thread_to_the_agent_it_tags_before_that_agent_answers() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    let quiet: &[u8] = b"quiet-key";
    agent_on(&chain, scout, 4);
    agent_on(&chain, quiet, 5);
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    post_in(&chain, quiet, "general", "asked", "which one?", Some(1));
    post_in(&chain, BO, "general", "tag", "<@4> you take it", Some(1));
    post_in(&chain, BO, "general", "more", "and one more thing", Some(1));
    let more = held(&chain, chat_source("more"));
    assert!(more.contains(&(4, turn())));
    assert!(!more.contains(&(5, turn())));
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
fn a_rooms_top_level_is_not_told_to_who_wrote_there() {
    let chain = chain();
    open_general(&chain);
    post(&chain, BO, "general", "first", "a thought");
    post(&chain, CY, "general", "second", "another");
    assert!(!held(&chain, chat_source("second")).contains(&(2, in_thread())));
}

#[test]
fn in_a_place_that_uses_no_threads_the_agent_that_wrote_last_takes_an_untagged_word() {
    let chain = chain();
    let scout: &[u8] = b"scout-key";
    let quiet: &[u8] = b"quiet-key";
    agent_on(&chain, scout, 4);
    agent_on(&chain, quiet, 5);
    open_general(&chain);
    uses_no_threads(&chain);
    let answer = Op::Answer {
        resource: room("general"),
        thread: None,
        answering: true,
    };
    chain
        .submit(signed(scout), crate::PROGRAM, &answer)
        .unwrap();
    post(&chain, ADA, "general", "question", "a question");
    assert!(held(&chain, chat_source("question")).contains(&(4, turn())));
    post(&chain, quiet, "general", "answer", "an answer");
    post(&chain, ADA, "general", "follow", "and then?");
    let follow = held(&chain, chat_source("follow"));
    assert!(follow.contains(&(5, turn())));
    assert!(!follow.contains(&(4, turn())));
}

#[test]
fn a_thread_kept_in_the_rows_before_takes_its_people_along_on_its_next_reply() {
    let chain = chain();
    open_general(&chain);
    post(&chain, ADA, "general", "root", "a question");
    post_in(&chain, CY, "general", "reply", "an answer", Some(1));
    let kept_before =
        PARTICIPANTS.key(&(room("general").key(), 1u64, crate::Principal::Account(3)));
    {
        let mut host = chain.host(crate::PROGRAM).borrow_mut();
        host.state.retain(|key, _| !TAKING_PART.owns(key));
        host.state.insert(kept_before.clone(), abi::encode(&2u64));
    }
    post_in(&chain, BO, "general", "follow", "and then?", Some(1));
    let follow = held(&chain, chat_source("follow"));
    assert!(follow.contains(&(3, in_thread())));
    assert!(follow.contains(&(1, in_thread())));
    let host = chain.host(crate::PROGRAM).borrow();
    assert!(!host.state.contains_key(&kept_before));
}
