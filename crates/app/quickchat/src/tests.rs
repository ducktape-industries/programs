//! quickchat over a MockHost: numbering, both peers' lists newest first, what open sends
//! conversations and harness, the hooks' answers, and who may name a quickchat and when.
use ::program::{Env, Error, MockHost, Origin, Program, ProgramId};
use identity_contract::mock::{HostIdentity as _, Roster};
use identity_contract::{Category, Kind, Profile, Standing};

use crate::*;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const EDDY: u64 = 18;
const SCOUT: u64 = 40;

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

fn two_people_and_two_agents() -> MockHost {
    let host = MockHost::default();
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
    host.identity(vec![
        account(ORTHORY, Kind::User),
        account(EDDY, Kind::User),
        account(TECH, agent()),
        account(SCOUT, agent()),
    ]);
    host
}

fn said(text: &str) -> conversations::Block {
    conversations::Block::paragraph(text)
}

fn posted(host: &MockHost) -> Vec<conversations::Block> {
    let relayed = |op| match op {
        conversations::Op::Relay {
            write: conversations::Carried::Post { blocks, .. },
            ..
        } => Some(blocks),
        _ => None,
    };
    let mut posts = sent_to_conversations(host).into_iter().filter_map(relayed);
    posts.next().unwrap()
}

fn open(host: &MockHost, opener: u64, agent: u64) -> QuickchatId {
    send(host, opener, Op::Open { agent }).unwrap();
    abi::decode(&host.borrow().output).unwrap()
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

fn sent_to(host: &MockHost, program: &str) -> Vec<(Vec<u8>, bool)> {
    let to = ProgramId::from(program);
    host.take_emitted()
        .into_iter()
        .filter(|emitted| emitted.message.target == to)
        .map(|emitted| (emitted.message.payload, emitted.message.reply))
        .collect()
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

fn sent_to_conversations(host: &MockHost) -> Vec<conversations::Op> {
    sent_to(host, conversations::PROGRAM)
        .iter()
        .map(|(payload, _)| abi::decode(payload).unwrap())
        .collect()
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
fn init_registers_its_hooks_and_its_agents_hearing_and_switches_threads_off() {
    let host = MockHost::default();
    host.attempt(|| Quickchat::init(&host.exec(env()), &[]))
        .unwrap();
    let sent = sent_to_conversations(&host);
    let [
        conversations::Op::Register { hooks },
        conversations::Op::RegisterHearing { hearing },
        conversations::Op::Switch { switch, on },
    ] = sent.as_slice()
    else {
        panic!("{sent:?}");
    };
    assert!(hooks.may_post.is_some());
    assert!(hooks.label.is_some());
    assert_eq!(*hearing, crate::discussed::hearing_tags());
    assert_eq!((*switch, *on), (conversations::Switch::Threads, false));
}

#[test]
fn register_sends_what_init_sends_from_anyone() {
    let host = MockHost::default();
    host.attempt(|| Quickchat::init(&host.exec(env()), &[]))
        .unwrap();
    let at_init = sent_to_conversations(&host);
    send(&host, EDDY, Op::Register).unwrap();
    assert_eq!(sent_to_conversations(&host), at_init);
}

#[test]
fn its_agent_hears_every_message_of_a_quickchat_and_no_other_resource_is_stated() {
    let host = MockHost::default();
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
}

#[test]
fn the_hook_tags_are_the_variants_conversations_asks_by() {
    let hooks = crate::discussed::hooks();
    let may_post = hooks.may_post.unwrap();
    let label = hooks.label.unwrap();
    let asked = abi::encode(&crate::examples::may_post());
    assert_eq!(asked[0], may_post.query);
    assert_eq!(abi::encode(&Reply::MayPost(true))[0], may_post.reply);
    assert_eq!(abi::encode(&crate::examples::label())[0], label.query);
    let hearing = crate::discussed::hearing_tags();
    assert_eq!(abi::encode(&crate::examples::hearing())[0], hearing.query);
    assert_eq!(abi::encode(&Reply::Hearing(None))[0], hearing.reply);
    assert_eq!(
        abi::encode(&crate::examples::discussable())[0],
        hooks.discussable.query
    );
}

#[test]
fn opening_numbers_from_one_follows_the_opener_and_binds_the_agent_so_its_refusal_refuses_the_open()
{
    let host = MockHost::default();
    assert_eq!(open(&host, ORTHORY, TECH), 1);
    let followed: Vec<conversations::Op> = sent_to(&host, conversations::PROGRAM)
        .into_iter()
        .map(|(payload, wanted)| {
            assert!(!wanted, "a refused follow refuses the open");
            abi::decode(&payload).unwrap()
        })
        .collect();
    assert_eq!(
        followed,
        [conversations::Op::Follow {
            resource: the_quickchat(1),
            account: ORTHORY,
            following: true,
        }]
    );
    open(&host, ORTHORY, TECH);
    let bound = sent_to(&host, harness::PROGRAM);
    let [(payload, wanted)] = bound.as_slice() else {
        panic!("{bound:?}");
    };
    assert!(!wanted, "harness's refusal refuses the open");
    assert_eq!(
        abi::decode::<harness::Op>(payload).unwrap(),
        harness::Op::OpenThread {
            agent: TECH,
            place: harness::Place::of(conversations::Address::of(the_quickchat(2)), None),
        }
    );
    let second = row(&host, 2);
    assert_eq!(
        (second.opener, second.agent, second.title),
        (ORTHORY, TECH, None)
    );
    assert_eq!(second.opened.height, 77);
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
    let sent: Vec<conversations::Op> = sent_to(&host, conversations::PROGRAM)
        .into_iter()
        .map(|(payload, wanted)| {
            assert!(!wanted, "a refused follow or post refuses the ask");
            abi::decode(&payload).unwrap()
        })
        .collect();
    assert_eq!(
        sent,
        [
            conversations::Op::Follow {
                resource: the_quickchat(1),
                account: ORTHORY,
                following: true,
            },
            conversations::Op::Relay {
                resource: the_quickchat(1),
                author: Principal::Account(ORTHORY),
                write: conversations::Carried::Post {
                    blocks: blocks.clone(),
                    message_id: "ask-15-1".into(),
                    thread: None,
                },
            },
        ]
    );
    assert_eq!(asked(EDDY, "ask-18-1"), 2);
    let bound = sent_to(&host, harness::PROGRAM);
    let [(payload, wanted)] = bound.as_slice() else {
        panic!("{bound:?}");
    };
    assert!(!wanted, "harness's refusal refuses the ask");
    assert_eq!(
        abi::decode::<harness::Op>(payload).unwrap(),
        harness::Op::OpenThread {
            agent: TECH,
            place: harness::Place::of(conversations::Address::of(the_quickchat(2)), None),
        }
    );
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
    let (_, first) = ask_as(TECH, "ask-21-3", wordless.clone());
    assert_eq!(first[0], conversations::Block::Paragraph(vec![tag]));
    assert_eq!(first[1..], wordless);

    let (_, first) = ask_as(EDDY, "ask-18-1", vec![said(question)]);
    assert_eq!(first, [said(question)]);
}

#[test]
fn each_peer_lists_its_quickchats_newest_first_a_page_at_a_time() {
    let host = MockHost::default();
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
fn only_the_two_peers_read_and_post_and_the_label_reads_new_until_named() {
    let host = MockHost::default();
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
            title: UNTITLED.into(),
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
    let host = MockHost::default();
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
        let host = MockHost::default();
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
    let host = MockHost::default();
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
    let host = MockHost::default();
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
    let sent = host.take_emitted();
    let to = |program: &str| -> Vec<Vec<u8>> {
        let to = ProgramId::from(program);
        let sent = sent.iter().filter(|sent| sent.message.target == to);
        sent.map(|sent| sent.message.payload.clone()).collect()
    };
    let followed = conversations::Op::Follow {
        resource: the_quickchat(aside),
        account: ORTHORY,
        following: true,
    };
    let posted = conversations::Op::Relay {
        resource: the_quickchat(aside),
        author: Principal::Account(ORTHORY),
        write: conversations::Carried::Post {
            blocks,
            message_id: "tidy-15-1".into(),
            thread: None,
        },
    };
    let bound = harness::Op::OpenThread {
        agent: TECH,
        place: harness::Place::of(conversations::Address::of(the_quickchat(aside)), None),
    };
    assert_eq!(
        to(conversations::PROGRAM),
        [abi::encode(&followed), abi::encode(&posted)]
    );
    assert_eq!(to(harness::PROGRAM), [abi::encode(&bound)]);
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
fn titles_answer_the_quickchats_asked_in_order_and_leave_out_unknown_ones() {
    let host = MockHost::default();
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
    let host = MockHost::default();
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
        (path(&[&untitled.to_string()]), Some("New quickchat")),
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
    let host = MockHost::default();
    let key = |account: u64| format!("key-{account}").into_bytes();
    host.identity(Roster {
        keys: [ORTHORY, TECH, EDDY].map(|one| (key(one), one)).into(),
        profiles: std::collections::BTreeMap::new(),
    });
    let quickchat = open(&host, ORTHORY, TECH);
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
}
