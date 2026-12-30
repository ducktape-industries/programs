//! A room told what happens at another program's address: chat beside conversations and subscriptions
//! on one chain, with a stand-in program whose resources things happen to.
use ::program::within::Sealed;
use ::program::{BlobId, interface_code};
use ::program::{Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Reply as Wanted};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations::{Address, Block, MsgRow, Resource};
use identity_contract::USER_CREATED_KIND;
use store::labels::{Labels, LinkPreviews};
use subscriptions::{Announced, Op as Subscriptions};

use crate::{Op, PageRequest, PostPolicy, Principal, Query, Reply, heard_from};

const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const FEEDS: &str = "feeds";
const FEEDS_ACCOUNT: u64 = 903;
const FEED: &str = "feeds/3";
const NIGHT: &str = "feeds/3/e/hackland-1";
const NAMED: &str = "hackland-2";
const ELSEWHERE: &str = "feeds/4/e/other-1";

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asked {
    LinkPreviews(LinkPreviews),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Told {
    LinkPreviews(Labels),
}

/// A program chat knows nothing of but the query every program answers alike.
struct Feeds;

impl Program for Feeds {
    const NAME: &'static str = FEEDS;
    const TABLES: &'static [::program::schema::Table] = &[];
    type Op = Subscriptions;
    type Query = Asked;
    type Reply = Told;

    fn execute(ctx: &ExecCtx, op: Subscriptions) -> Result<(), Error> {
        ctx.emit(subscriptions::PROGRAM, &op, Wanted::None);
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Asked) -> Result<Told, Error> {
        let Asked::LinkPreviews(ask) = asked;
        let labels = store::labels::answer(ctx, ask, |path| {
            Ok(path
                .ends_with(&[NAMED.into()])
                .then(|| "Makers Night".into()))
        });
        labels.map(Told::LinkPreviews)
    }
}

fn chain() -> MockChain {
    chain_answering(interface_code::<Feeds>())
}

/// A chain with no roster names one code for every program on it, so each is asked by its interface.
fn chain_answering(interface: Vec<u8>) -> MockChain {
    let roles = MockHost::roles_with(subscriptions_trait::NAME, subscriptions::PROGRAM);
    let mut chain = MockChain::founded(roles);
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<Feeds>(FEEDS);
    for (program, account) in [
        (crate::PROGRAM, 900),
        ("access", 901),
        (conversations::PROGRAM, 902),
        (FEEDS, FEEDS_ACCOUNT),
        (subscriptions::PROGRAM, 904),
        (ownership::PROGRAM, 905),
    ] {
        chain.register(program, account);
    }
    chain.register(&MockHost::role(abi::role::VALIDATORS), 907);
    chain.hold(ADA.to_vec(), 1);
    chain.hold(BO.to_vec(), 2);
    let code = ::program::Blob {
        kind: "program".into(),
        body: interface,
    };
    let chat = chain.host(crate::PROGRAM);
    let everyones = BlobId::Sha256([0; 32]);
    chat.borrow_mut().blobs.insert(everyones, code);
    chain.init(crate::PROGRAM, &()).unwrap();
    for room in ["general", "makers"] {
        let create = Op::CreateChannel {
            channel_id: room.into(),
            name: room.into(),
            post_policy: PostPolicy::Open,
        };
        run(&chain, ADA, &create).unwrap();
    }
    chain
}

fn run(chain: &MockChain, key: &[u8], op: &Op) -> Result<(), String> {
    chain
        .submit(Origin::Signed(key.to_vec()), crate::PROGRAM, op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

fn hear(room: &str, address: &str, on: bool) -> Op {
    Op::Hear {
        channel_id: room.into(),
        address: address.into(),
        on,
    }
}

fn moved(address: &str, text: &str) -> Announced {
    Announced {
        addresses: vec![address.into()],
        kind: "changed".into(),
        by: None,
        text: text.into(),
        settles: false,
        asks: false,
        closed: false,
        related: vec![],
        event: vec![],
    }
}

fn announce(chain: &MockChain, op: Subscriptions) {
    chain
        .submit(Origin::Signed(ADA.to_vec()), FEEDS, &op)
        .unwrap();
}

fn lines(chain: &MockChain, room: &str) -> Vec<(MsgRow, String)> {
    let asked = conversations::Query::Roots {
        at: Address::of(Resource::new(crate::PROGRAM, crate::discussed::ROOM, room)),
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let rows = match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Roots(page) => page.items,
        other => panic!("roots answers a page: {other:?}"),
    };
    let heard = rows.into_iter().filter_map(|row| {
        let subject = row.blocks.iter().find_map(|block| match block {
            Block::Notice(notice) if notice.kind == crate::HEARD => Some(notice.subject.clone()),
            _ => None,
        });
        subject.map(|subject| (row, subject))
    });
    heard.collect()
}

fn subjects(chain: &MockChain, room: &str) -> Vec<String> {
    let mut said: Vec<_> = lines(chain, room)
        .into_iter()
        .map(|(_, said)| said)
        .collect();
    said.sort();
    said
}

fn subscribed(chain: &MockChain, address: &str) -> bool {
    let asked = subscriptions::Query::Subscribers {
        address: address.into(),
        page: PageRequest::every(),
    };
    match chain.query(subscriptions::PROGRAM, &asked).unwrap() {
        subscriptions::Reply::Subscribers(page) => !page.items.is_empty(),
        other => panic!("Subscribers answers a page: {other:?}"),
    }
}

fn heard_by(chain: &MockChain, room: &str) -> Vec<String> {
    let asked = Query::Hears {
        channel_id: room.into(),
        page: PageRequest::every(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::Hears(page) => page.items,
        other => panic!("Hears answers a page: {other:?}"),
    }
}

fn hearing(chain: &MockChain, address: &str) -> Vec<String> {
    let asked = Query::HeardIn {
        address: address.into(),
        page: PageRequest::every(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::RoomNames(page) => page.items.into_iter().map(|room| room.id).collect(),
        other => panic!("HeardIn answers the rooms by name: {other:?}"),
    }
}

#[test]
fn a_room_shows_what_moves_below_what_it_hears_as_its_programs_news() {
    let chain = chain();
    run(&chain, ADA, &hear("general", FEED, true)).unwrap();
    for (address, text) in [(NIGHT, "Makers Night moved"), (ELSEWHERE, "Not ours")] {
        announce(&chain, Subscriptions::Announce(moved(address, text)));
    }

    assert_eq!(subjects(&chain, "general"), ["Makers Night moved"]);
    assert!(subjects(&chain, "makers").is_empty());
    let (row, _) = lines(&chain, "general").remove(0);
    assert_eq!(row.author, Principal::Account(900));
    assert_eq!(
        heard_from(crate::PROGRAM, &row.message_id),
        Some(FEEDS_ACCOUNT)
    );
    let link = row.blocks.iter().find_map(|block| match block {
        Block::Notice(notice) => notice.link.clone(),
        _ => None,
    });
    assert_eq!(link.as_deref(), Some(NIGHT));
}

#[test]
fn a_line_is_headed_by_what_its_program_calls_the_thing() {
    let chain = chain();
    run(&chain, ADA, &hear("general", FEED, true)).unwrap();
    let moved = moved("feeds/3/e/hackland-2", "Moved to 18 January");
    announce(&chain, Subscriptions::Announce(moved));
    let (row, subject) = lines(&chain, "general").remove(0);
    assert_eq!(subject, "Makers Night");
    let detail = row.blocks.iter().find_map(|block| match block {
        Block::Notice(notice) => Some(notice.detail.as_str()),
        _ => None,
    });
    assert_eq!(detail, Some("Moved to 18 January"));
}

#[test]
fn a_line_is_headed_with_no_code_read_in_the_block_that_writes_it() {
    let chain = chain();
    run(&chain, ADA, &hear("general", FEED, true)).unwrap();
    let read = || {
        let work = chain.host(crate::PROGRAM).borrow().work;
        (work.blob_gets, work.blob_reads)
    };
    let before = read();
    let moved = moved("feeds/3/e/hackland-2", "Moved to 18 January");
    announce(&chain, Subscriptions::Announce(moved));
    assert_eq!(subjects(&chain, "general"), ["Makers Night"]);
    assert_eq!(read(), before);
}

#[test]
fn an_activity_a_room_hears_twice_over_is_one_line() {
    let chain = chain();
    run(&chain, ADA, &hear("general", FEED, true)).unwrap();
    run(&chain, ADA, &hear("general", NIGHT, true)).unwrap();
    let related = Announced {
        related: vec![ELSEWHERE.into(), FEED.into()],
        ..moved(NIGHT, "Makers Night moved")
    };
    announce(&chain, Subscriptions::Announce(related));
    assert_eq!(subjects(&chain, "general"), ["Makers Night moved"]);
}

#[test]
fn what_only_some_may_read_stands_in_no_room() {
    let chain = chain();
    run(&chain, ADA, &hear("general", FEED, true)).unwrap();
    let kept_to_ada = Subscriptions::AnnounceTo {
        announced: moved(NIGHT, "Only Ada may read this"),
        readers: vec![1],
    };
    announce(&chain, kept_to_ada);
    assert!(subjects(&chain, "general").is_empty());
}

#[test]
fn an_address_is_let_go_as_the_last_room_stops_hearing_it() {
    let chain = chain();
    for room in ["general", "makers"] {
        run(&chain, ADA, &hear(room, FEED, true)).unwrap();
    }
    assert_eq!(heard_by(&chain, "general"), [FEED]);
    assert_eq!(hearing(&chain, FEED), ["general", "makers"]);
    assert!(hearing(&chain, NIGHT).is_empty());

    run(&chain, ADA, &hear("general", FEED, false)).unwrap();
    assert!(subscribed(&chain, FEED));
    announce(
        &chain,
        Subscriptions::Announce(moved(NIGHT, "Makers Night moved")),
    );
    assert!(subjects(&chain, "general").is_empty());
    assert_eq!(subjects(&chain, "makers"), ["Makers Night moved"]);

    run(&chain, ADA, &hear("makers", FEED, false)).unwrap();
    assert!(!subscribed(&chain, FEED));
    assert!(heard_by(&chain, "makers").is_empty());
}

#[test]
fn a_room_and_the_one_newcomers_are_seated_in_hear_identity_apart() {
    let chain = chain();
    let identity = MockHost::role(abi::role::IDENTITY);
    let name = |room: Option<&str>| {
        let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        let op = Op::SetNewcomersRoom {
            channel_id: room.map(str::to_owned),
        };
        chain.submit(validators, crate::PROGRAM, &op).unwrap();
    };
    name(Some("general"));
    run(&chain, ADA, &hear("makers", &identity, true)).unwrap();
    name(None);
    assert!(subscribed(&chain, &identity));

    name(Some("general"));
    run(&chain, ADA, &hear("makers", &identity, false)).unwrap();
    assert!(subscribed(&chain, &identity));

    name(None);
    assert!(!subscribed(&chain, &identity));
}

#[test]
fn a_newcomer_is_told_of_in_a_room_that_hears_identity() {
    let chain = chain_answering(interface_code::<subscriptions::Subscriptions>());
    let identity = MockHost::role(abi::role::IDENTITY);
    run(&chain, ADA, &hear("makers", &identity, true)).unwrap();
    let activity = subscriptions::Announcement {
        n: 1,
        addresses: vec![format!("{identity}/account/2")],
        kind: USER_CREATED_KIND.into(),
        by: Some(2),
        height: 1,
        text: "bo joined".into(),
        settles: false,
        asks: false,
        closed: false,
        related: vec![],
        event: vec![],
    };
    let subscriptions = Origin::Program(subscriptions::PROGRAM.into());
    chain
        .submit(subscriptions, crate::PROGRAM, &Op::Announced(activity))
        .unwrap();
    assert_eq!(subjects(&chain, "makers"), ["bo joined"]);
}

#[test]
fn a_room_hears_only_where_everyone_reads_it_and_never_itself() {
    let chain = chain();
    let refused = |key: &[u8], op: Op| run(&chain, key, &op).err().unwrap_or_default();
    assert_eq!(
        refused(BO, hear("general", FEED, true)),
        ::program::code::UNAUTHORIZED
    );
    let itself = ducklink::path(conversations::PROGRAM, &[]).unwrap();
    assert_eq!(
        refused(ADA, hear("general", &itself, true)),
        ::program::code::INVALID_INPUT
    );
    assert_eq!(
        refused(ADA, hear("general", "", true)),
        ::program::code::INVALID_INPUT
    );

    let direct = Op::CreateDmChannel {
        counterpart: 2,
        name: "bo".into(),
    };
    run(&chain, ADA, &direct).unwrap();
    let direct = crate::dm_channel_id(1, 2);
    assert!(run(&chain, ADA, &hear(&direct, FEED, true)).is_err());

    let archive = Op::SetChannelArchived {
        channel_id: "makers".into(),
        archived: true,
    };
    run(&chain, ADA, &hear("makers", FEED, true)).unwrap();
    run(&chain, ADA, &archive).unwrap();
    announce(
        &chain,
        Subscriptions::Announce(moved(NIGHT, "Makers Night moved")),
    );
    assert!(subjects(&chain, "makers").is_empty());
    assert_eq!(
        refused(ADA, hear("makers", NIGHT, true)),
        ::program::code::WRONG_STATE
    );
    assert_eq!(
        refused(BO, hear("makers", FEED, false)),
        ::program::code::UNAUTHORIZED
    );
    run(&chain, ADA, &hear("makers", FEED, false)).unwrap();
}

#[test]
fn a_room_hears_on_when_the_program_it_hears_is_renamed() {
    const RENAMED: &str = "o/feeds";
    let mut chain = chain();
    run(&chain, ADA, &hear("general", FEED, true)).unwrap();
    chain.seat::<Feeds>(RENAMED);
    chain.register(RENAMED, 906);
    for hearing in [crate::PROGRAM, subscriptions::PROGRAM] {
        chain.host(hearing).renamed(FEEDS, RENAMED);
    }
    chain.rename(FEEDS, RENAMED).unwrap();

    let again = Subscriptions::Announce(moved("@o/feeds/3/e/hackland-1", "Makers Night moved"));
    chain
        .submit(Origin::Signed(ADA.to_vec()), RENAMED, &again)
        .unwrap();
    assert_eq!(subjects(&chain, "general"), ["Makers Night moved"]);
    assert_eq!(heard_by(&chain, "general"), ["@o/feeds/3"]);

    run(&chain, ADA, &hear("general", "@o/feeds/3", false)).unwrap();
    assert!(heard_by(&chain, "general").is_empty());
    assert!(!subscribed(&chain, "@o/feeds/3"));
}

#[test]
fn whoever_may_change_a_room_has_it_hear_by_the_trait_and_nobody_else() {
    use rooms_trait::{Op as Asked, Query as Question, Reply as Told};
    let chain = chain();
    let hears = |key: &[u8], on| {
        let hear = Asked::Hear {
            room: "general".into(),
            address: FEED.into(),
            on,
        };
        let sealed = Sealed::of::<Asked>(&hear);
        let ran = chain.submit(Origin::Signed(key.to_vec()), crate::PROGRAM, &sealed);
        ran.map(drop).map_err(|refusal| refusal.code)
    };
    let rooms = |question: Question| {
        let sealed = Sealed::of::<Asked>(&question);
        let told: Told = chain.query(crate::PROGRAM, &sealed).unwrap();
        let Told::Rooms(rooms) = told else {
            panic!("the trait answers rooms by name: {told:?}")
        };
        let ids = rooms.items.into_iter().map(|room| room.id);
        ids.collect::<Vec<_>>()
    };
    let heard_in = || {
        rooms(Question::HeardIn {
            address: FEED.into(),
            page: PageRequest::every(),
        })
    };
    assert_eq!(
        hears(BO, true),
        Err(::program::code::UNAUTHORIZED.to_owned())
    );
    assert!(heard_in().is_empty());
    hears(ADA, true).unwrap();
    assert_eq!(heard_in(), ["general"]);
    assert_eq!(heard_by(&chain, "general"), [FEED]);
    hears(ADA, false).unwrap();
    assert!(heard_in().is_empty());
    let named = Question::Named {
        starts: "mak".into(),
        page: PageRequest::every(),
    };
    assert_eq!(rooms(named), ["makers"]);
}

#[test]
fn a_hear_by_the_trait_is_told_as_chats_own_is() {
    let asked = rooms_trait::Op::Hear {
        room: "general".into(),
        address: FEED.into(),
        on: true,
    };
    let sealed = Sealed::of::<rooms_trait::Op>(&asked).bytes();
    let own = crate::describe(&hear("general", FEED, true));
    assert_eq!(crate::describe_by_trait(&sealed), Some(own));
}
