//! quickchat over a MockHost: numbering, both peers' lists newest first, what open says
//! to whoever keeps the conversations, what it answers of one, and who may name a quickchat and when.
use ::program::implements::Called;
use ::program::{Env, Error, MockHost, Origin, Program, ProgramId};
use identity_role::mock::{HostIdentity as _, Roster};
use identity_role::{Category, Kind, Profile, Standing};
use store::things::Thing;

use crate::*;

mod keyed;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const EDDY: u64 = 18;
const SCOUT: u64 = 40;
const WITH_TECH: &str = "Quickchat with account 21";

fn env() -> Env {
    Env {
        time: 1_800_000_000_000,
        height: 77,
        ..MockHost::env(PROGRAM)
    }
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let key = format!("key-{account}").into_bytes();
    let env = env().signed(key, Some(account));
    host.attempt(|| Quickchat::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    let the_chain = Env {
        origin: Origin::Root,
        ..env()
    };
    Quickchat::query(&host.query(the_chain), query).unwrap()
}

fn profiles() -> Vec<Profile> {
    let account = |number: u64, kind: Kind| Profile {
        number,
        name: format!("account {number}"),
        kind,
    };
    let agent = || Kind::Program {
        manager: ORTHORY,
        category: Category::Agent,
        script: None,
        standing: Standing::Active,
    };
    vec![
        account(ORTHORY, Kind::User),
        account(EDDY, Kind::User),
        account(TECH, agent()),
        account(SCOUT, agent()),
    ]
}

fn two_people_and_two_agents() -> MockHost {
    let host = MockHost::default();
    host.identity(profiles());
    keeps_conversations(&host, false);
    host
}

/// Whoever keeps the conversations, which says whether what is said in each quickchat is encrypted.
fn keeps_conversations(host: &MockHost, is_encrypted: bool) {
    let answer: ::program::Sibling = Box::new(move |_, asked| {
        let asked = Called::opened::<sealed_answers_trait::Op, sealed_answers_trait::Query>(asked);
        let Some(sealed_answers_trait::Query::AgentWords { .. }) = asked else {
            panic!("only what was said to an agent is asked: {asked:?}");
        };
        let said = is_encrypted.then(|| sealed_answers_trait::AgentWords {
            person: ORTHORY,
            agent: TECH,
            since: 0,
            said: Vec::new(),
        });
        Ok(abi::encode(&sealed_answers_trait::Reply::AgentWords(said)))
    });
    let mut state = host.borrow_mut();
    state.siblings.insert(conversations::PROGRAM.into(), answer);
}

fn said(text: &str) -> conversations::Block {
    conversations::Block::paragraph(text)
}

fn posted(host: &MockHost) -> Vec<conversations::Block> {
    let blocks_of = |op| match op {
        messaging_trait::Op::Post(messaging_trait::Post {
            said: messaging_trait::Said::Blocks(blocks),
            ..
        }) => Some(blocks),
        _ => None,
    };
    let mut posts = told(host).into_iter().filter_map(blocks_of);
    posts.next().unwrap()
}

fn open(host: &MockHost, opener: u64, agent: u64) -> QuickchatId {
    send(host, opener, Op::Open { agent }).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn say(host: &MockHost, account: u64, agent: u64, message_id: &str, text: &str) -> QuickchatId {
    let op = Op::Say {
        agent,
        message_id: message_id.into(),
        blocks: vec![said(text)],
    };
    send(host, account, op).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn go_on(host: &MockHost, account: u64, agent: u64) -> QuickchatId {
    send(host, account, Op::GoOn { agent }).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn going(host: &MockHost, account: u64, agent: u64) -> Option<QuickchatId> {
    match ask(host, Query::Going { account, agent }) {
        Reply::Going(row) => row.map(|row| row.id),
        other => panic!("{other:?}"),
    }
}

fn posts(host: &MockHost) -> Vec<(QuickchatId, String)> {
    let post_of = |op| match op {
        messaging_trait::Op::Post(post) => {
            let quickchat = post.at.resource.id.parse().unwrap();
            Some((quickchat, post.message_id))
        }
        _ => None,
    };
    told(host).into_iter().filter_map(post_of).collect()
}

fn retitle(
    host: &MockHost,
    account: u64,
    quickchat: QuickchatId,
    title: &str,
) -> Result<(), Error> {
    let op = Op::Retitle {
        quickchat,
        title: title.into(),
    };
    send(host, account, op)
}

fn row(host: &MockHost, quickchat: QuickchatId) -> QuickchatRow {
    match ask(host, Query::Quickchat { quickchat }) {
        Reply::Quickchat(Some(row)) => row,
        other => panic!("{other:?}"),
    }
}

fn mine(host: &MockHost, account: u64, page: PageRequest) -> PageResponse<QuickchatRow> {
    match ask(host, Query::Mine { account, page }) {
        Reply::Quickchats(rows) => rows,
        other => panic!("{other:?}"),
    }
}

fn ids(rows: &PageResponse<QuickchatRow>) -> Vec<QuickchatId> {
    rows.items.iter().map(|row| row.id).collect()
}

fn first(limit: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(limit),
    }
}

fn told(host: &MockHost) -> Vec<messaging_trait::Op> {
    let emitted = host
        .take_emitted()
        .into_iter()
        .map(|emitted| emitted.message);
    let opened = |message: ::program::Message| {
        assert!(!message.reply, "a refusal refuses the whole act");
        assert_eq!(message.target, ProgramId::from(conversations::PROGRAM));
        Called::opened::<messaging_trait::Op, _>(&message.payload).unwrap()
    };
    emitted.map(opened).collect()
}

fn joined(quickchat: QuickchatId, account: u64) -> messaging_trait::Op {
    messaging_trait::Op::Changed {
        resource: the_quickchat(quickchat),
        news: messaging_trait::News::Joined(account),
    }
}

fn the_quickchat(quickchat: QuickchatId) -> conversations::Resource {
    resource(PROGRAM, quickchat)
}

fn label(host: &MockHost, quickchat: QuickchatId) -> conversations::Label {
    let asked = Query::Label {
        kind: QUICKCHAT.into(),
        id: quickchat.to_string(),
    };
    match ask(host, asked) {
        Reply::Label(Some(label)) => label,
        other => panic!("{other:?}"),
    }
}

fn may_post(host: &MockHost, quickchat: QuickchatId, sender: Principal) -> bool {
    let asked = Query::MayPost {
        kind: QUICKCHAT.into(),
        id: quickchat.to_string(),
        sender,
    };
    match ask(host, asked) {
        Reply::MayPost(may) => may,
        other => panic!("{other:?}"),
    }
}

fn hearing(host: &MockHost, kind: &str, id: &str) -> Option<conversations::Hearing> {
    let asked = Query::Hearing {
        kind: kind.into(),
        id: id.into(),
    };
    match ask(host, asked) {
        Reply::Hearing(hearing) => hearing,
        other => panic!("{other:?}"),
    }
}

#[test]
fn its_agent_hears_every_message_of_a_quickchat_and_no_other_resource_is_stated() {
    let host = two_people_and_two_agents();
    let quickchat = open(&host, ORTHORY, TECH);
    assert_eq!(
        hearing(&host, QUICKCHAT, &quickchat.to_string()),
        Some(conversations::Hearing {
            owner: Some(TECH),
            level: conversations::Level::All,
        })
    );
    assert_eq!(hearing(&host, QUICKCHAT, "2"), None);
    assert_eq!(hearing(&host, "room", &quickchat.to_string()), None);
    let the_chain = Env {
        origin: Origin::Root,
        ..env()
    };
    let ctx = host.query(the_chain);
    let access = crate::discussed::access(&ctx, QUICKCHAT, &quickchat.to_string());
    let access = access.unwrap().unwrap();
    assert!(access.apart, "no two are answered out of one conversation");
}

#[test]
fn opening_numbers_from_one_has_the_opener_follow_and_refuses_an_account_that_is_no_agent() {
    let host = two_people_and_two_agents();
    assert_eq!(open(&host, ORTHORY, TECH), 1);
    assert_eq!(told(&host), [joined(1, ORTHORY)]);
    for no_agent in [EDDY, 99] {
        assert!(send(&host, ORTHORY, Op::Open { agent: no_agent }).is_err());
    }
    assert_eq!(open(&host, ORTHORY, TECH), 2);
    let second = row(&host, 2);
    assert_eq!(
        (second.opener, second.agent, second.title),
        (ORTHORY, TECH, None)
    );
    assert_eq!(second.opened.height, 77);
}

#[test]
fn a_question_is_refused_whole_where_nobody_keeps_conversations() {
    let host = two_people_and_two_agents();
    let everyone = env();
    let roles = everyone.roles.iter();
    let roles = roles.filter(|(role, _)| *role != messaging_trait::NAME);
    let roles = roles.map(|(role, program)| (role.to_owned(), program.clone()));
    let env = Env {
        roles: roles.collect(),
        ..env()
    };
    let env = env.signed(b"key-15".to_vec(), Some(ORTHORY));
    let op = Op::Ask {
        agent: TECH,
        message_id: "ask-15-1".into(),
        blocks: vec![said("Why is the release build slow?")],
    };
    let refused = host.attempt(|| Quickchat::execute(&host.exec(env), op));
    let refused = refused.expect_err("the question would be lost");
    assert!(
        refused.message.contains(messaging_trait::NAME),
        "{refused:?}"
    );
    assert_eq!(
        ask(&host, Query::Quickchat { quickchat: 1 }),
        Reply::Quickchat(None)
    );
}

#[test]
fn asking_opens_a_quickchat_and_posts_its_first_message_as_the_opener() {
    let host = two_people_and_two_agents();
    let blocks = vec![conversations::Block::Paragraph(vec![conversations::Span {
        marks: vec![],
        text: "Why is the release build slow?".into(),
    }])];
    let asked = |opener: u64, message_id: &str| {
        let op = Op::Ask {
            agent: TECH,
            message_id: message_id.into(),
            blocks: blocks.clone(),
        };
        send(&host, opener, op).unwrap();
        abi::decode::<QuickchatId>(&host.borrow().output).unwrap()
    };
    assert_eq!(asked(ORTHORY, "ask-15-1"), 1);
    let first_post = messaging_trait::Post {
        at: conversations::Address::of(the_quickchat(1)),
        message_id: "ask-15-1".into(),
        said: messaging_trait::Said::Blocks(blocks.clone()),
        author: Some(Principal::Account(ORTHORY)),
    };
    assert_eq!(
        told(&host),
        [joined(1, ORTHORY), messaging_trait::Op::Post(first_post)]
    );
    assert_eq!(asked(EDDY, "ask-18-1"), 2);
    let second = row(&host, 2);
    let question = Title {
        text: "Why is the release build slow?".into(),
        by: Titler::Question,
    };
    assert_eq!(
        (second.opener, second.agent, second.title),
        (EDDY, TECH, Some(question))
    );
    assert_eq!(ids(&mine(&host, TECH, first(10))), [2, 1]);
}

#[test]
fn nobody_asks_as_somebody_else() {
    let host = two_people_and_two_agents();
    let (agent, message_id) = (SCOUT, "ask-15-1".to_owned());
    let blocks = vec![said("Why is the release build slow?")];
    let ask = Op::Ask {
        agent,
        message_id: message_id.clone(),
        blocks: blocks.clone(),
    };
    let ask_aside = Op::AskAside {
        agent,
        message_id: message_id.clone(),
        blocks: blocks.clone(),
    };
    let say = Op::Say {
        agent,
        message_id,
        blocks,
    };
    for op in [ask, ask_aside, say] {
        let sent = host.sent_for(ORTHORY, TECH, env());
        let refused = host.refused(|| Quickchat::execute(&host.exec(sent), op));
        assert_eq!(refused.code, ::program::code::UNAUTHORIZED);
    }
}

#[test]
fn an_asked_quickchat_takes_its_first_line_as_its_title_until_a_peer_names_it() {
    let host = two_people_and_two_agents();
    let ask_with = |message_id: &str, blocks: Vec<conversations::Block>| {
        let op = Op::Ask {
            agent: TECH,
            message_id: message_id.into(),
            blocks,
        };
        send(&host, EDDY, op).unwrap();
        abi::decode::<QuickchatId>(&host.borrow().output).unwrap()
    };
    let tidy = vec![
        conversations::Block::Divider,
        said("\n  Tidy my desk  \nthe rest of it"),
        said("duck://example-0a1b2c3d/@studio/sketch/7"),
    ];
    let asked = ask_with("ask-18-1", tidy);
    assert_eq!(
        row(&host, asked).title,
        Some(Title {
            text: "Tidy my desk".into(),
            by: Titler::Question,
        })
    );
    assert_eq!(label(&host, asked).title, "Tidy my desk");
    retitle(&host, TECH, asked, "Desk tidy").unwrap();
    assert_eq!(
        row(&host, asked).title.map(|title| title.by),
        Some(Titler::Agent)
    );
    let renamed = ask_with("ask-18-2", vec![said("Why is the release build slow?")]);
    retitle(&host, EDDY, renamed, "Build speed").unwrap();
    assert!(retitle(&host, TECH, renamed, "Release build").is_err());
    let wordless = ask_with("ask-18-3", vec![conversations::Block::Divider]);
    assert_eq!(row(&host, wordless).title, None);
}

#[test]
fn an_agent_that_asks_another_tags_it_once_and_the_title_keeps_its_own_words() {
    let host = two_people_and_two_agents();
    let ask_as = |opener: u64, message_id: &str, blocks: Vec<conversations::Block>| {
        let op = Op::Ask {
            agent: SCOUT,
            message_id: message_id.into(),
            blocks,
        };
        send(&host, opener, op).unwrap();
        let quickchat = abi::decode::<QuickchatId>(&host.borrow().output).unwrap();
        (quickchat, posted(&host))
    };
    let tag = conversations::Span {
        text: "<@40>".into(),
        marks: vec![conversations::Mark::Mention(Principal::Account(SCOUT))],
    };
    let question = "How many rooms are open?";
    let (asked, first) = ask_as(TECH, "ask-21-1", vec![said(question)]);
    let tagged = conversations::Block::Paragraph(vec![
        tag.clone(),
        conversations::Span::plain(" "),
        conversations::Span::plain(question),
    ]);
    assert_eq!(first, [tagged]);
    assert_eq!(label(&host, asked).title, question);

    let own_tag = vec![conversations::Block::Paragraph(vec![
        conversations::Span::plain("Look, "),
        tag.clone(),
    ])];
    let (_, first) = ask_as(TECH, "ask-21-2", own_tag.clone());
    assert_eq!(first, own_tag);

    let wordless = vec![conversations::Block::Divider];
    let (empty, first) = ask_as(TECH, "ask-21-3", wordless.clone());
    let tag_alone = conversations::Block::Paragraph(vec![tag]);
    assert_eq!(first[0], tag_alone);
    assert_eq!(first[1..], wordless);
    wrote(&host, empty, TECH, post(first, false));
    assert_eq!(row(&host, empty).title, None);

    let (_, first) = ask_as(EDDY, "ask-18-1", vec![said(question)]);
    assert_eq!(first, [said(question)]);

    let from_a_person = go_on(&host, EDDY, SCOUT);
    wrote(&host, from_a_person, EDDY, post(vec![tag_alone], false));
    assert_eq!(
        row(&host, from_a_person).title.unwrap().text,
        format!("<@{SCOUT}>")
    );
}

#[test]
fn each_peer_lists_its_quickchats_newest_first_a_page_at_a_time() {
    let host = two_people_and_two_agents();
    open(&host, ORTHORY, TECH);
    open(&host, EDDY, TECH);
    open(&host, ORTHORY, TECH);
    assert_eq!(ids(&mine(&host, ORTHORY, first(10))), [3, 1]);
    let page = mine(&host, TECH, first(2));
    assert_eq!(ids(&page), [3, 2]);
    let rest = mine(
        &host,
        TECH,
        PageRequest {
            after: page.next.clone(),
            limit: Some(2),
        },
    );
    assert_eq!(ids(&rest), [1]);
    assert!(rest.next.is_none());
    assert!(mine(&host, 99, first(10)).items.is_empty());
}

#[test]
fn only_the_two_peers_read_and_post_and_the_label_says_whom_it_is_with_until_named() {
    let host = two_people_and_two_agents();
    let quickchat = open(&host, ORTHORY, TECH);
    let asked = Query::Discussable {
        kind: QUICKCHAT.into(),
        id: quickchat.to_string(),
    };
    let Reply::Discussable(Some(access)) = ask(&host, asked) else {
        panic!("no access");
    };
    assert_eq!(
        access.readers,
        conversations::Readers::Peers(vec![ORTHORY, TECH])
    );
    assert_eq!(access.posting, conversations::Posting::Asked);
    assert!(may_post(&host, quickchat, Principal::Account(ORTHORY)));
    assert!(may_post(&host, quickchat, Principal::Account(TECH)));
    assert!(!may_post(&host, quickchat, Principal::Account(EDDY)));
    assert!(!may_post(&host, 9, Principal::Account(ORTHORY)));
    assert_eq!(
        label(&host, quickchat),
        conversations::Label {
            title: WITH_TECH.into(),
            path: vec!["1".into()],
        }
    );
    let elsewhere = Query::Discussable {
        kind: "room".into(),
        id: quickchat.to_string(),
    };
    assert_eq!(ask(&host, elsewhere), Reply::Discussable(None));
}

#[test]
fn the_agent_names_and_renames_until_the_opener_names_it_and_then_only_the_opener_does() {
    let host = two_people_and_two_agents();
    let quickchat = open(&host, ORTHORY, TECH);
    retitle(&host, TECH, quickchat, "  Slow release build ").unwrap();
    assert_eq!(label(&host, quickchat).title, "Slow release build");
    retitle(&host, TECH, quickchat, "Release build cache").unwrap();
    assert_eq!(
        row(&host, quickchat).title,
        Some(Title {
            text: "Release build cache".into(),
            by: Titler::Agent,
        })
    );
    retitle(&host, ORTHORY, quickchat, "Build cache").unwrap();
    let refused = retitle(&host, TECH, quickchat, "Something else").unwrap_err();
    assert!(
        refused.to_string().contains("only they rename it"),
        "{refused}"
    );
    retitle(&host, ORTHORY, quickchat, "Build cache, again").unwrap();
    assert_eq!(label(&host, quickchat).title, "Build cache, again");
}

#[test]
fn the_persons_name_stands_whichever_of_the_two_names_it_first() {
    for order in [[ORTHORY, TECH], [TECH, ORTHORY]] {
        let host = two_people_and_two_agents();
        let quickchat = open(&host, ORTHORY, TECH);
        for who in order {
            let title = match who {
                ORTHORY => "Build cache",
                _ => "Slow release build",
            };
            let named = retitle(&host, who, quickchat, title);
            let is_late = (who == TECH) & (order[0] == ORTHORY);
            assert_eq!(named.is_err(), is_late, "{named:?}");
        }
        assert_eq!(label(&host, quickchat).title, "Build cache");
    }
}

#[test]
fn a_title_sent_back_unchanged_writes_nothing_so_the_agent_still_names_it() {
    let host = two_people_and_two_agents();
    let quickchat = open(&host, ORTHORY, TECH);
    retitle(&host, TECH, quickchat, "Slow release build").unwrap();
    retitle(&host, ORTHORY, quickchat, " Slow release build ").unwrap();
    assert_eq!(
        row(&host, quickchat).title,
        Some(Title {
            text: "Slow release build".into(),
            by: Titler::Agent,
        })
    );
    retitle(&host, TECH, quickchat, "Release build cache").unwrap();
    assert_eq!(label(&host, quickchat).title, "Release build cache");
    retitle(&host, ORTHORY, quickchat, "Build cache").unwrap();
    retitle(&host, TECH, quickchat, "Build cache").unwrap();
    assert_eq!(
        row(&host, quickchat).title.map(|title| title.by),
        Some(Titler::Opener)
    );
}

#[test]
fn a_blank_title_a_third_account_and_an_unknown_quickchat_are_refused() {
    let host = two_people_and_two_agents();
    let quickchat = open(&host, ORTHORY, TECH);
    assert!(retitle(&host, ORTHORY, quickchat, "   ").is_err());
    assert!(retitle(&host, EDDY, quickchat, "Mine now").is_err());
    assert!(retitle(&host, ORTHORY, 9, "Nothing").is_err());
    assert_eq!(row(&host, quickchat).title, None);
}

#[test]
fn one_asked_aside_is_asked_as_any_other_and_is_on_its_agents_list_alone() {
    let host = two_people_and_two_agents();
    let kept = open(&host, ORTHORY, TECH);
    host.take_emitted();
    let blocks = vec![said("Put these rooms in folders.")];
    let op = Op::AskAside {
        agent: TECH,
        message_id: "tidy-15-1".into(),
        blocks: blocks.clone(),
    };
    send(&host, ORTHORY, op).unwrap();
    let aside = abi::decode::<QuickchatId>(&host.borrow().output).unwrap();
    let first_post = messaging_trait::Post {
        at: conversations::Address::of(the_quickchat(aside)),
        message_id: "tidy-15-1".into(),
        said: messaging_trait::Said::Blocks(blocks),
        author: Some(Principal::Account(ORTHORY)),
    };
    assert_eq!(
        told(&host),
        [
            joined(aside, ORTHORY),
            messaging_trait::Op::Post(first_post)
        ]
    );
    assert_eq!(label(&host, aside).title, "Put these rooms in folders.");
    assert_eq!(ids(&mine(&host, ORTHORY, first(10))), [kept]);
    assert_eq!(ids(&mine(&host, TECH, first(10))), [aside, kept]);
    let listed = |account: u64| {
        let quickchats = vec![aside, 9, kept];
        let asked = Query::Listed {
            account,
            quickchats,
        };
        match ask(&host, asked) {
            Reply::Listed(rows) => rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(listed(ORTHORY), [kept]);
    assert_eq!(listed(TECH), [aside, kept]);
}

#[test]
fn what_is_said_to_an_agent_goes_on_in_one_quickchat_until_its_opener_renews_it() {
    let host = two_people_and_two_agents();
    let first_one = say(&host, ORTHORY, TECH, "say-1", "Is the build slow?");
    let on_in_it = say(&host, ORTHORY, TECH, "say-2", "And the debug one?");
    assert_eq!(on_in_it, first_one);
    let with_another = say(&host, ORTHORY, SCOUT, "say-3", "Any news?");
    let anothers = say(&host, EDDY, TECH, "say-4", "Hello");
    assert_eq!([first_one, with_another, anothers], [1, 2, 3]);
    let went = [(1, "say-1"), (1, "say-2"), (2, "say-3"), (3, "say-4")];
    assert_eq!(posts(&host), went.map(|(at, id)| (at, id.to_owned())));
    let its_title = row(&host, first_one).title.unwrap();
    assert_eq!(its_title.text, "Is the build slow?");

    send(&host, ORTHORY, Op::Renew { quickchat: 1 }).unwrap();
    assert_eq!(going(&host, ORTHORY, TECH), None);
    assert_eq!(going(&host, ORTHORY, SCOUT), Some(with_another));
    assert_eq!(going(&host, EDDY, TECH), Some(anothers));
    let anew = say(&host, ORTHORY, TECH, "say-5", "Something else");
    assert_eq!((anew, going(&host, ORTHORY, TECH)), (4, Some(4)));
    let listed = mine(&host, ORTHORY, first(10));
    assert_eq!(
        ids(&listed),
        [4, 2, 1],
        "the one before is on the list still"
    );
}

#[test]
fn renewing_one_that_another_took_the_place_of_leaves_that_one_going() {
    let host = two_people_and_two_agents();
    let before = say(&host, ORTHORY, TECH, "say-1", "Is the build slow?");
    let renew = Op::Renew { quickchat: before };
    send(&host, ORTHORY, renew.clone()).unwrap();
    let now = say(&host, ORTHORY, TECH, "say-2", "Something else");
    send(&host, ORTHORY, renew.clone()).unwrap();
    assert_eq!(going(&host, ORTHORY, TECH), Some(now));
    for not_its_opener in [TECH, EDDY] {
        let refused = send(&host, not_its_opener, Op::Renew { quickchat: now });
        assert_eq!(refused.unwrap_err().code, ::program::code::UNAUTHORIZED);
    }
    assert_eq!(going(&host, ORTHORY, TECH), Some(now));
}

#[test]
fn going_on_opens_one_empty_quickchat_and_the_first_words_name_it() {
    let host = two_people_and_two_agents();
    let empty = go_on(&host, ORTHORY, TECH);
    assert_eq!(go_on(&host, ORTHORY, TECH), empty);
    assert_eq!(ids(&mine(&host, ORTHORY, first(10))), [empty]);
    assert_eq!(told(&host), [joined(empty, ORTHORY)]);
    assert_eq!(row(&host, empty).title, None);
    let spoken_in = say(&host, ORTHORY, TECH, "say-1", "Is the build slow?");
    assert_eq!(spoken_in, empty);
    let named = row(&host, empty).title.unwrap();
    assert_eq!(
        (named.text.as_str(), named.by),
        ("Is the build slow?", Titler::Question)
    );
    assert!(send(&host, ORTHORY, Op::GoOn { agent: EDDY }).is_err());
}

fn wrote(host: &MockHost, quickchat: QuickchatId, author: u64, did: written_trait::Did) {
    let sent = Env {
        origin: Origin::Program(conversations::PROGRAM.into()),
        ..env()
    };
    let op = written_trait::Op::Written(written_trait::Written {
        resource: the_quickchat(quickchat),
        seq: 1,
        message_id: "question".into(),
        author: Principal::Account(author),
        did: did.into(),
    });
    written_trait::take::<Quickchat>(&host.exec(sent), op).unwrap();
}

fn post(blocks: Vec<messaging_trait::Block>, notice: bool) -> written_trait::Did {
    written_trait::Did::Posted {
        thread: None,
        blocks: blocks.into(),
        notice,
        mentions: vec![],
    }
}

#[test]
fn an_older_messaging_program_still_leaves_a_public_quickchat_with_a_title() {
    let host = two_people_and_two_agents();
    let id = go_on(&host, ORTHORY, TECH);
    let older: ::program::Sibling =
        Box::new(|_, _| Err(Error::new(::program::code::UNSUPPORTED, "no such query")));
    host.borrow_mut()
        .siblings
        .insert(conversations::PROGRAM.into(), older);
    wrote(
        &host,
        id,
        ORTHORY,
        post(vec![said("Menus for Friday")], false),
    );
    assert_eq!(row(&host, id).title.unwrap().text, "Menus for Friday");
    retitle(&host, ORTHORY, id, "Lunch").unwrap();
    assert_eq!(row(&host, id).title.unwrap().text, "Lunch");
    let broken: ::program::Sibling =
        Box::new(|_, _| Err(Error::new(::program::code::WRONG_STATE, "could not read")));
    host.borrow_mut()
        .siblings
        .insert(conversations::PROGRAM.into(), broken);
    let failure = retitle(&host, ORTHORY, id, "Dinner").unwrap_err();
    assert_eq!(failure.code, ::program::code::WRONG_STATE);
}

#[test]
fn the_first_post_can_be_a_file_and_only_the_openers_question_names_the_talk() {
    let host = two_people_and_two_agents();
    let id = go_on(&host, EDDY, TECH);
    let reply = post(vec![said("What would you like me to read?")], false);
    wrote(&host, id, TECH, reply);
    wrote(&host, id, EDDY, post(vec![said("Opened")], true));
    wrote(
        &host,
        id,
        EDDY,
        post(vec![messaging_trait::Block::Divider], false),
    );
    let edit = written_trait::Did::Edited {
        blocks: vec![said("Edited")].into(),
    };
    wrote(&host, id, EDDY, edit);
    assert_eq!(row(&host, id).title, None);
    let file = messaging_trait::Attachment {
        path: "/shared/spring/menus.pdf".into(),
        snapshot: [4; 32],
        name: "menus.pdf".into(),
        size: 1200,
        content_type: "application/pdf".into(),
    };
    let question = post(vec![messaging_trait::Block::Attachment(file)], false);
    wrote(&host, id, EDDY, question);
    let more = post(vec![said("What did these cost?")], false);
    wrote(&host, id, EDDY, more.clone());
    assert_eq!(
        row(&host, id).title,
        Some(Title {
            text: "menus.pdf".into(),
            by: Titler::Question
        })
    );
    retitle(&host, TECH, id, "Menu costs").unwrap();
    wrote(&host, id, EDDY, more.clone());
    assert_eq!(label(&host, id).title, "Menu costs");
    retitle(&host, EDDY, id, "Spring opening").unwrap();
    wrote(&host, id, EDDY, more);
    assert_eq!(label(&host, id).title, "Spring opening");
    assert!(retitle(&host, TECH, id, "Menus").is_err());
}

#[test]
fn a_post_in_the_conversation_titles_a_new_quickchat_and_one_opened_before_the_upgrade() {
    use identity_role::mock::Profiles as _;
    let mut chain = ::program::MockChain::default();
    identity_role::mock::answer_identity(&chain);
    let host = chain.seat::<Quickchat>(PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.register(PROGRAM, 900);
    chain.register(conversations::PROGRAM, 901);
    for profile in profiles() {
        chain.profile(profile);
    }
    let key = b"opener".to_vec();
    chain.hold(key.clone(), EDDY);
    let signed = || Origin::Signed(key.clone());
    let begin = || {
        let opened = chain
            .submit(signed(), PROGRAM, &Op::GoOn { agent: TECH })
            .unwrap();
        abi::decode::<QuickchatId>(&opened).unwrap()
    };
    let ask_in = |id, message_id: &str| {
        let post = conversations::Op::PostText {
            at: conversations::Address::of(the_quickchat(id)),
            message_id: message_id.into(),
            text: "  The spring menus  \nHow much did we pay?".into(),
        };
        chain
            .submit(signed(), conversations::PROGRAM, &post)
            .unwrap();
        let title = row(&host, id).title.unwrap();
        assert_eq!(
            (title.text.as_str(), title.by),
            ("The spring menus", Titler::Question)
        );
    };
    let old = begin();
    let untitled = row(&host, old);
    retitle(&host, EDDY, old, "Named").unwrap();
    let cache_without_hearing = conversations::Op::Retell {
        kind: QUICKCHAT.into(),
        id: old.to_string(),
    };
    chain
        .submit(
            Origin::Program(PROGRAM.into()),
            conversations::PROGRAM,
            &cache_without_hearing,
        )
        .unwrap();
    let ctx = host.exec(chain.env(PROGRAM));
    crate::state::QUICKCHATS.put(&ctx, &old, &untitled);
    moves::founded(&ctx, &crate::upgrade::MOVES[..1]);
    chain.submit(signed(), PROGRAM, &Op::CarryOn).unwrap();
    assert_eq!(row(&host, old), untitled);
    ask_in(old, "first-after-upgrade");
    chain
        .submit(signed(), PROGRAM, &Op::Renew { quickchat: old })
        .unwrap();
    let fresh = begin();
    assert_ne!(fresh, old);
    ask_in(fresh, "first-after-renew");
}

#[test]
fn an_agent_that_goes_on_with_another_tags_it_in_each_message() {
    let host = two_people_and_two_agents();
    for message_id in ["say-1", "say-2"] {
        say(&host, TECH, SCOUT, message_id, "Any news?");
        let words = messaging_trait::plain_text(&posted(&host));
        assert!(words.contains(&format!("<@{SCOUT}>")), "{words}");
    }
}

#[test]
fn a_question_that_stands_apart_takes_no_ones_place() {
    let host = two_people_and_two_agents();
    let kept = say(&host, ORTHORY, TECH, "say-1", "Is the build slow?");
    let ask = Op::Ask {
        agent: TECH,
        message_id: "ask-1".into(),
        blocks: vec![said("Tidy this board")],
    };
    let aside = Op::AskAside {
        agent: TECH,
        message_id: "tidy-1".into(),
        blocks: vec![said("Tidy my desk")],
    };
    for op in [ask, aside, Op::Open { agent: TECH }] {
        send(&host, ORTHORY, op).unwrap();
    }
    assert_eq!(going(&host, ORTHORY, TECH), Some(kept));
}

#[test]
fn an_upgrade_goes_on_with_the_newest_each_account_opened_with_an_agent() {
    let host = two_people_and_two_agents();
    let older = open(&host, ORTHORY, TECH);
    let newest = open(&host, ORTHORY, TECH);
    let with_scout = open(&host, ORTHORY, SCOUT);
    let by_an_agent = open(&host, TECH, SCOUT);
    let aside = Op::AskAside {
        agent: SCOUT,
        message_id: "tidy-18-1".into(),
        blocks: vec![said("Put these rooms in folders.")],
    };
    send(&host, EDDY, aside).unwrap();
    let renewed = say(&host, EDDY, TECH, "say-1", "Hello");
    send(&host, EDDY, Op::Renew { quickchat: renewed }).unwrap();
    let mut height = 77;
    let each_block = || {
        height += 1;
        let at = Env { height, ..env() };
        host.exec(at)
    };
    moves::walked(each_block, crate::upgrade::MOVES);
    assert_eq!(going(&host, ORTHORY, TECH), Some(newest));
    assert_eq!(going(&host, ORTHORY, SCOUT), Some(with_scout));
    assert_eq!(going(&host, TECH, SCOUT), Some(by_an_agent));
    assert_eq!(going(&host, TECH, TECH), None);
    let nothing_goes_on = [going(&host, EDDY, SCOUT), going(&host, EDDY, TECH)];
    assert_eq!(nothing_goes_on, [None, None], "one aside, one renewed");
    assert!(older < newest);
}

#[test]
fn titles_answer_the_quickchats_asked_in_order_and_leave_out_unknown_ones() {
    let host = two_people_and_two_agents();
    let named = open(&host, ORTHORY, TECH);
    let untitled = open(&host, ORTHORY, TECH);
    retitle(&host, TECH, named, "Spec review").unwrap();
    let asked = Query::Titles {
        quickchats: vec![untitled, 9, named],
    };
    assert_eq!(
        ask(&host, asked),
        Reply::Titles(vec![(untitled, None), (named, Some("Spec review".into()))])
    );
}

#[test]
fn a_link_to_a_quickchat_reads_as_its_title() {
    let host = two_people_and_two_agents();
    let named = open(&host, ORTHORY, TECH);
    let untitled = open(&host, ORTHORY, TECH);
    retitle(&host, TECH, named, "Spec review").unwrap();
    let path = |parts: &[&str]| {
        parts
            .iter()
            .map(|part| (*part).to_owned())
            .collect::<Vec<_>>()
    };
    let paths = [
        (path(&[&named.to_string()]), Some("Spec review")),
        (path(&[&untitled.to_string()]), Some(WITH_TECH)),
        (path(&[]), None),
        (path(&["9"]), None),
        (path(&["history"]), None),
        (path(&[&named.to_string(), "3"]), None),
    ];
    let asked = Query::LinkPreviews(store::labels::LinkPreviews {
        paths: paths.iter().map(|(path, _)| path.clone()).collect(),
        page: first(10),
    });
    let Reply::LinkPreviews(said) = ask(&host, asked) else {
        panic!("quickchat says what its links are called");
    };
    assert_eq!(said.items.len(), paths.len());
    for (path, title) in paths {
        assert!(said.items.contains(&(path, title.map(str::to_owned))));
    }
}

#[test]
fn a_quickchat_is_read_by_its_two_peers_whichever_query_names_it() {
    let host = two_people_and_two_agents();
    let key = |account: u64| format!("key-{account}").into_bytes();
    host.identity(Roster {
        keys: [ORTHORY, TECH, EDDY].map(|one| (key(one), one)).into(),
        profiles: profiles()
            .into_iter()
            .map(|one| (one.number, one))
            .collect(),
    });
    let quickchat = go_on(&host, ORTHORY, TECH);
    retitle(&host, ORTHORY, quickchat, "the words it opened with").unwrap();
    let asked = |origin: Origin, query: Query| {
        let env = Env { origin, ..env() };
        Quickchat::query(&host.query(env), query).unwrap()
    };
    let (kind, id) = (QUICKCHAT.to_owned(), quickchat.to_string());
    let hooks = || {
        let (kind, id) = (kind.clone(), id.clone());
        [
            Query::Label {
                kind: kind.clone(),
                id: id.clone(),
            },
            Query::Hearing {
                kind: kind.clone(),
                id: id.clone(),
            },
            Query::Discussable { kind, id },
        ]
    };
    let shows = |reply: Reply| match reply {
        Reply::Quickchat(row) => row.is_some(),
        Reply::Titles(titles) => !titles.is_empty(),
        Reply::Quickchats(page) => !page.items.is_empty(),
        Reply::Listed(rows) => !rows.is_empty(),
        Reply::Label(label) => label.is_some(),
        Reply::Hearing(hearing) => hearing.is_some(),
        Reply::Discussable(access) => access.is_some(),
        Reply::MayPost(may) => may,
        Reply::LinkPreviews(page) => page.items.iter().any(|(_, title)| title.is_some()),
        Reply::LinkThings(things) => things.items.iter().any(|(_, thing)| thing.is_some()),
        Reply::LinksListed(listed) => !listed.items.is_empty(),
        Reply::Going(row) => row.is_some(),
        Reply::Names(names) => !names.items.is_empty(),
    };
    let queries = || {
        let mut queries = vec![
            Query::Quickchat { quickchat },
            Query::Titles {
                quickchats: vec![quickchat],
            },
            Query::Mine {
                account: ORTHORY,
                page: first(10),
            },
            Query::Listed {
                account: ORTHORY,
                quickchats: vec![quickchat],
            },
            Query::LinkPreviews(store::labels::LinkPreviews {
                paths: vec![vec![quickchat.to_string()]],
                page: first(10),
            }),
            Query::Going {
                account: ORTHORY,
                agent: TECH,
            },
            Query::Names {
                quickchats: vec![quickchat],
                page: first(1),
            },
        ];
        queries.extend(hooks());
        queries
    };
    for query in queries() {
        assert!(shows(asked(Origin::Signed(key(ORTHORY)), query)));
    }
    for stranger in [key(EDDY), b"a key of no account".to_vec(), Vec::new()] {
        for query in queries() {
            let shown = shows(asked(Origin::Signed(stranger.clone()), query.clone()));
            assert!(!shown, "{query:?}");
        }
    }
    for query in hooks() {
        let conversations = Origin::Program(conversations::PROGRAM.into());
        assert!(shows(asked(conversations, query)));
    }
    let [title, hearing, access] = hooks();
    let an_agents_runner = || Origin::Program("ducktape-industries/harness".into());
    for who_reads_it in [hearing, access] {
        let told = shows(asked(an_agents_runner(), who_reads_it));
        assert!(told, "a program told of no quickchat takes it for anyone's");
    }
    assert!(!shows(asked(an_agents_runner(), title)));
}

fn told_as(account: u64) -> Env {
    env().signed(format!("key-{account}").into_bytes(), None)
}

#[test]
fn a_link_into_a_quickchat_leads_to_its_line_for_its_two_peers_alone_as_their_lists_do() {
    let host = MockHost::default();
    let keys =
        [ORTHORY, EDDY, TECH].map(|account| (format!("key-{account}").into_bytes(), account));
    host.identity(Roster {
        keys: keys.into(),
        ..Roster::from(profiles())
    });
    open(&host, ORTHORY, TECH);
    open(&host, EDDY, TECH);
    retitle(&host, TECH, 1, "Release build").unwrap();
    let line = |id: &str, title: &str| Thing::named(vec![id.into()], title);
    let (first, second) = (line("1", "Release build"), line("2", WITH_TECH));
    let said = |account| {
        let paths: [&[&str]; 4] = [&["1", "12"], &["2"], &["9"], &["mine"]];
        conformance::things::of::<Quickchat>(&host, told_as(account), &paths)
    };
    let not_theirs = |id| Some(line(id, "").leaves_lists());
    let nowhere = Some(Thing::default());
    assert_eq!(
        said(ORTHORY),
        [Some(first.clone()), not_theirs("2"), None, nowhere.clone()]
    );
    assert_eq!(
        said(EDDY),
        [not_theirs("1"), Some(second.clone()), None, nowhere]
    );
    for limit in [1, 20] {
        let listed =
            |account| conformance::things::listed::<Quickchat>(&host, told_as(account), limit);
        assert_eq!(listed(TECH), [second.clone(), first.clone()]);
        assert_eq!(listed(EDDY), std::slice::from_ref(&second));
        assert_eq!(listed(99), []);
    }
}

#[test]
fn a_screen_puts_a_question_by_the_trait_and_is_told_where_it_stands() {
    use questions_trait::{Op as Asked, Opened, Talk};
    let host = two_people_and_two_agents();
    let sends = |op: Asked| {
        let env = env().signed(b"key-15".to_vec(), Some(ORTHORY));
        host.attempt(|| questions_trait::take::<Quickchat>(&host.exec(env), op))?;
        let opened = abi::decode::<Opened>(&host.borrow().output).unwrap();
        Ok::<_, Error>(opened.at)
    };
    let to = |agent: u64, talk: Talk, message_id: &str, words: &[&str]| Asked::Ask {
        agent,
        message_id: message_id.into(),
        blocks: words.iter().copied().map(said).collect(),
        talk,
    };
    let why = ["Why is the build slow?"];
    let own = sends(to(TECH, Talk::Own, "ask-1", &why));
    assert_eq!(own, Ok(the_quickchat(1)));
    let aside = sends(to(TECH, Talk::Aside, "ask-2", &why));
    assert_eq!(aside, Ok(the_quickchat(2)));
    let going = sends(to(TECH, Talk::Going, "ask-3", &[]));
    assert_eq!(going, Ok(the_quickchat(3)));
    for message_id in ["ask-4", "ask-5"] {
        let goes_on = sends(to(TECH, Talk::Going, message_id, &why));
        assert_eq!(goes_on, Ok(the_quickchat(3)));
    }
    let empty = sends(to(TECH, Talk::Own, "ask-6", &[]));
    assert_eq!(empty, Ok(the_quickchat(4)));
    assert_eq!(sends(to(TECH, Talk::Own, "ask-6", &[])), empty);
    assert_eq!(ids(&mine(&host, ORTHORY, first(10))), [4, 3, 1]);

    let refused = |op: Asked| sends(op).unwrap_err().code;
    let to_nobody = to(EDDY, Talk::Going, "ask-7", &[]);
    assert_eq!(refused(to_nobody), ::program::code::NOT_FOUND);
    let of_nothing = to(TECH, Talk::Aside, "ask-8", &[]);
    assert_eq!(refused(of_nothing), ::program::code::INVALID_INPUT);
}

#[test]
fn only_peers_learn_that_a_title_is_local() {
    use sealed_questions_trait::{Query as Asks, Reply as Said};
    let host = two_people_and_two_agents();
    let keys = [ORTHORY, EDDY, TECH].map(|one| (format!("key-{one}").into_bytes(), one));
    host.identity(Roster {
        keys: keys.into(),
        ..Roster::from(profiles())
    });
    let quickchat = go_on(&host, ORTHORY, TECH);
    let asks = |reader, query: Asks| {
        let env = told_as(reader);
        let roles = MockHost::roles_and(env.roles.clone(), encryption_role::ROLE, "example/keys");
        sealed_questions_trait::answer::<Quickchat>(&host.query(Env { roles, ..env }), query)
            .unwrap()
    };
    let paths = vec![vec![], vec![quickchat.to_string()], vec!["9".into()]];
    let titles = |reader, after| {
        let page = PageRequest::resume(after, 2);
        let query = Asks::LocalTitles {
            paths: paths.clone(),
            page,
        };
        let Said::LocalTitles(titles) = asks(reader, query);
        titles
    };
    for peer in [ORTHORY, TECH] {
        let page = titles(peer, None);
        assert_eq!(page.items, [false, true]);
        let last = titles(peer, Some(page.next.unwrap()));
        assert_eq!(last.items, [false]);
        assert!(last.next.is_none());
    }
    assert_eq!(titles(EDDY, None).items, [false, false]);
}

#[test]
fn a_question_by_the_trait_is_told_as_quickchats_own_is() {
    use questions_trait::Op as Asked;
    let opens = Asked::Ask {
        agent: TECH,
        message_id: "ask-1".into(),
        blocks: Vec::new(),
        talk: questions_trait::Talk::Going,
    };
    let sealed = ::program::within::Sealed::of::<Asked>(&opens);
    let own = crate::describe(&Op::GoOn { agent: TECH });
    assert_eq!(crate::describe_by_trait(&sealed.bytes()), Some(own));
    use sealed_questions_trait::Op as Sealed;
    let names = Sealed::Name {
        at: the_quickchat(12),
        words: "encrypted".into(),
    };
    let sealed = ::program::within::Sealed::of::<Sealed>(&names);
    let own = crate::describe(&Op::Name {
        quickchat: 12,
        words: "encrypted".into(),
    });
    assert_eq!(crate::describe_by_trait(&sealed.bytes()), Some(own));
}
