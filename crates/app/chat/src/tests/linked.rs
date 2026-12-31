//! A channel linked to its peer on another network, on a `MockChain` beside conversations,
//! crosspond, access and attribution: what an account here writes there is one packet, what
//! arrives from the peer lands in conversations as its author and is sent nowhere.
use std::collections::BTreeMap;

use ::program::within::Sealed;
use ::program::{AccountNumber, Error, MockChain, MockHost, NetworkId, Origin, Roles, code};
use attribution::{Actor, Attribution, PageRequest as Paged, Reason};
use conversations::message::Attachment;
use conversations::{Address, Block, Mark, MsgRow, Part, Resource, Span};
use crosspond::{self as role, LinkId, Packet};
use identity_role::mock::Profiles as _;
use identity_role::{Category, FOREIGN, Kind, Nature, Profile, Standing};
use messaging_protocol::{Chunk, File, Named, Op as Wire};
use protocol::{Delivered, Envelope, Protocol as _, Version};

use crate::{Op, PageRequest, Peer, PostPolicy, Principal, Query, Reply, SentWrite};

mod other_messaging;
mod put_here;
mod taken_out;
mod waiting;

fn copy_id(link: crate::LinkId, id: &str) -> String {
    crate::copy_id(crate::PROGRAM, link, id)
}

const ADA: &[u8] = &[0xad; 32];
const BO: &[u8] = &[0xb0; 32];
const HERE: NetworkId = [0x11; 32];
const THERE: NetworkId = [0x22; 32];
const LINK: LinkId = 1;
const THERE_LINK: LinkId = 7;
const ELSEWHERE: LinkId = 2;
const CHIEF: AccountNumber = FOREIGN | 1;
const DEV: AccountNumber = FOREIGN | 2;
const STRANGER: AccountNumber = FOREIGN | 3;

fn roles() -> Roles {
    MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (
                abi::role::CROSSPOND.to_owned(),
                crosspond::PROGRAM.to_owned(),
            ),
            (crate::ROLE.to_owned(), crate::PROGRAM.to_owned()),
            (messaging_role(), crate::PROGRAM.to_owned()),
            (
                notifications_trait::NAME.to_owned(),
                attribution::PROGRAM.to_owned(),
            ),
        ])
        .collect()
}

fn without_accounts() -> MockChain {
    let mut chain = MockChain::founded(roles());
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    let crosspond = chain.seat_awaiting::<crosspond::Crosspond>(crosspond::PROGRAM);
    crosspond.borrow_mut().verifier = Some(Box::new(waiting::verify));
    chain.seat::<crosspond_rig::halo::Halo>(MockHost::role(abi::role::HALO));
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<FilesHere>(files::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<Attribution>(attribution::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain
}

fn chain() -> MockChain {
    let chain = without_accounts();
    chain.register(crosspond::PROGRAM, 900);
    chain.register(crate::PROGRAM, 901);
    chain.register(attribution::PROGRAM, 902);
    chain.register(conversations::PROGRAM, 903);
    for (key, number, name) in [(ADA, 1, "Ada"), (BO, 2, "Bo")] {
        chain.hold(key.to_vec(), number);
        chain.profile(Profile {
            number,
            name: name.into(),
            kind: Kind::User,
        });
    }
    let afar = [
        (CHIEF, LINK, 18, "chief"),
        (DEV, LINK, 19, "dev"),
        (STRANGER, ELSEWHERE, 18, "chief"),
    ];
    for (number, link, account, name) in afar {
        chain.profile(Profile {
            number,
            name: name.into(),
            kind: Kind::Foreign { link, account },
        });
    }
    let standing = Standing::Active;
    chain.nature(CHIEF, Nature::Agent { standing });
    chain.home(LINK, "there");
    opened(chain)
}

fn opening(chain: &MockChain, network: [u8; 32], peer: Option<LinkId>) -> LinkId {
    let open = role::Op::Open {
        network,
        name: "there".into(),
        epoch_length: 4,
        epoch: 0,
        kind: role::CertificateKind::Ed25519SimplexFinalize,
        validators: crosspond_rig::seat_keys(&waiting::SEATED),
        peer,
    };
    let validators = MockHost::role(abi::role::VALIDATORS);
    let opened = chain
        .submit(Origin::Program(validators), crosspond::PROGRAM, &open)
        .unwrap();
    abi::decode(&opened).unwrap()
}

fn opened(chain: MockChain) -> MockChain {
    chain.init(crosspond::PROGRAM, &HERE).unwrap();
    assert_eq!(opening(&chain, THERE, Some(THERE_LINK)), LINK);
    let held_by_ada = role::Op::Hold {
        holder: role::Holder::Account(1),
    };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain
        .submit(vote, crosspond::PROGRAM, &held_by_ada)
        .unwrap();
    chain.init(crate::PROGRAM, &()).unwrap();
    for id in ["general", "quiet"] {
        let create = Op::CreateChannel {
            channel_id: id.into(),
            name: id.into(),
            post_policy: PostPolicy::Open,
        };
        chain.submit(signed(ADA), crate::PROGRAM, &create).unwrap();
    }
    heard_to_speak(&chain, Some(Wire::VERSIONS));
    chain
        .submit(signed(ADA), crate::PROGRAM, &link("general", LINK))
        .unwrap();
    chain
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn heard_to_speak(chain: &MockChain, versions: Option<&[Version]>) {
    let key = store::Map::<(LinkId, String), ()>::new("heard/").key(&(LINK, messaging_role()));
    let rows = &mut chain.host(crosspond::PROGRAM).borrow_mut().state;
    match versions {
        Some(versions) => rows.insert(key, abi::encode(&(1u64, versions.to_vec()))),
        None => rows.remove(&key),
    };
}

fn ported(chain: &MockChain, from: Vec<LinkId>) {
    let port = role::Op::Port {
        role: messaging_role(),
        from,
    };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, crosspond::PROGRAM, &port).unwrap();
}

fn let_in_by_the_door(chain: &MockChain) {
    let key = store::Map::<LinkId, Vec<String>>::new("joined-roles/").key(&LINK);
    let rows = &mut chain.host(crosspond::PROGRAM).borrow_mut().state;
    rows.insert(key, abi::encode(&vec![messaging_role()]));
}

fn opened_by(chain: &MockChain) -> Option<role::OpenedBy> {
    let asked = role::Query::OpenedBy {
        link: LINK,
        role: messaging_role(),
    };
    match chain.query(crosspond::PROGRAM, &asked).unwrap() {
        role::Reply::OpenedBy(opened_by) => opened_by,
        other => panic!("OpenedBy answers what opened the role, not {other:?}"),
    }
}

fn handed(via: Option<&str>, op: &Wire) -> Delivered {
    let envelope = Envelope {
        version: *Wire::VERSIONS.last().expect("messaging has a version"),
        op: abi::encode(op),
    };
    Delivered {
        via: via.map(str::to_owned),
        op: abi::encode(&envelope),
    }
}

fn their_chat(chain: &MockChain, op: &Wire) -> Result<Vec<u8>, Error> {
    let packet = handed(None, op).op;
    crosspond_rig::delegated::run(chain, LINK, Wire::ROLE, CHIEF, packet)
}

fn afar(chain: &MockChain, account: AccountNumber, op: &Wire) -> Result<Vec<u8>, Error> {
    let delivered = handed(Some(Wire::ROLE), op);
    chain.submit_acting(crosspond::PROGRAM, account, crate::PROGRAM, &delivered)
}

fn code_of<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    result.expect_err("the op was refused").code
}

fn link(channel: &str, link: LinkId) -> Op {
    Op::Link {
        channel_id: channel.into(),
        peer: Some(Peer {
            link,
            channel_id: "lobby".into(),
        }),
    }
}

fn room(id: &str) -> Resource {
    Resource::new(crate::PROGRAM, crate::discussed::ROOM, id)
}

fn write(chain: &MockChain, key: &[u8], op: &conversations::Op) -> Result<Vec<u8>, Error> {
    chain.submit(signed(key), conversations::PROGRAM, op)
}

fn post(channel: &str, id: &str, text: &str, thread: Option<u64>) -> conversations::Op {
    let anchor = thread
        .map(|seq| vec![Part::new("message", &seq.to_string())])
        .unwrap_or_default();
    conversations::Op::PostText {
        at: Address::at(room(channel), anchor),
        message_id: id.into(),
        text: text.into(),
    }
}

fn posted(channel: &str, id: &str, blocks: Vec<Block>) -> conversations::Op {
    conversations::Op::Post {
        at: Address::of(room(channel)),
        message_id: id.into(),
        blocks,
        in_timeline: false,
    }
}

fn peer_post(id: &str, text: &str, thread: Option<Named>) -> Wire {
    Wire::Post {
        room: "general".into(),
        message_id: id.into(),
        thread,
        blocks: conversations::parse_message(text),
        files: Vec::new(),
    }
}

fn packets_there(chain: &MockChain) -> Vec<Packet> {
    let asked = role::Query::Outbound {
        to: LINK,
        after: 0,
        limit: None,
    };
    let role::Reply::Outbound { packets, .. } = chain.query(crosspond::PROGRAM, &asked).unwrap()
    else {
        panic!("Outbound answers packets");
    };
    packets
}

fn outbound(chain: &MockChain) -> Vec<Packet> {
    packets_there(chain)
        .into_iter()
        .filter(|packet| !matches!(sent(packet), Wire::Seats { .. }))
        .collect()
}

fn seats_sent(chain: &MockChain) -> Vec<(AccountNumber, Wire)> {
    packets_there(chain)
        .iter()
        .map(|packet| (packet.from, sent(packet)))
        .filter(|(_, op)| matches!(op, Wire::Seats { .. }))
        .collect()
}

fn seated(chain: &MockChain, channel_id: &str, number: AccountNumber) -> bool {
    let key = crate::state::MEMBERS.key(&(channel_id.to_owned(), Principal::Account(number)));
    chain.host(crate::PROGRAM).borrow().state.contains_key(&key)
}

fn seats(first: bool, seated: Vec<AccountNumber>, risen: Vec<AccountNumber>) -> Wire {
    Wire::Seats {
        room: "lobby".into(),
        first,
        seated,
        risen,
    }
}

fn sent(packet: &Packet) -> Wire {
    let role = messaging_role();
    assert_eq!((packet.via.as_ref(), &packet.port), (Some(&role), &role));
    let envelope: Envelope = abi::decode(&packet.op).unwrap();
    assert!(Wire::VERSIONS.contains(&envelope.version));
    abi::decode(&envelope.op).unwrap()
}

fn room_there(packet: &Packet) -> String {
    let (Wire::Post { room, .. }
    | Wire::Notify { room, .. }
    | Wire::Edit { room, .. }
    | Wire::Delete { room, .. }
    | Wire::React { room, .. }
    | Wire::Seats { room, .. }
    | Wire::News { room, .. }
    | Wire::Sealed { room, .. }) = sent(packet);
    room
}

fn by_id(chain: &MockChain, id: &str) -> MsgRow {
    let asked = conversations::Query::MessageById {
        message_id: id.into(),
    };
    match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Message(Some(row)) => row,
        other => panic!("conversations holds no message {id}: {other:?}"),
    }
}

fn held(chain: &MockChain, id: &str) -> bool {
    let asked = conversations::Query::MessageById {
        message_id: id.into(),
    };
    let reply: conversations::Reply = chain.query(conversations::PROGRAM, &asked).unwrap();
    reply != conversations::Reply::Message(None)
}

fn lands_in(row: &MsgRow, channel: &str) -> bool {
    row.root_key.starts_with(&room(channel).key())
}

fn foreign_dm(counterpart: AccountNumber) -> Op {
    Op::CreateForeignDm {
        counterpart,
        name: "chief".into(),
    }
}

fn from_afar(room: &str, id: &str, text: &str) -> Wire {
    posting(room, id, conversations::parse_message(text), Vec::new())
}

fn deliveries(chain: &MockChain, ids: &[&str]) -> Vec<(String, crate::PeerDelivery)> {
    deliveries_in(chain, "general", ids)
}

fn deliveries_in(
    chain: &MockChain,
    channel: &str,
    ids: &[&str],
) -> Vec<(String, crate::PeerDelivery)> {
    let asked = Query::Deliveries {
        channel_id: channel.into(),
        message_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::Deliveries(told) => told,
        other => panic!("Deliveries answered {other:?}"),
    }
}

fn delivered_over(chain: &MockChain, ids: &[&str]) -> Vec<(String, LinkId)> {
    let asked = Query::DeliveredOver {
        channel_id: "general".into(),
        message_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::DeliveredOver(over) => over,
        other => panic!("DeliveredOver answered {other:?}"),
    }
}

fn told_back(chain: &MockChain, seq: u64, result: Result<Vec<u8>, abi::Refusal>) -> Op {
    let key = [
        b"tells/".as_slice(),
        &LINK.to_be_bytes(),
        &seq.to_be_bytes(),
    ]
    .concat();
    let kept = chain
        .host(crosspond::PROGRAM)
        .borrow()
        .state
        .get(&key)
        .cloned()
        .expect("crosspond keeps the told op beside the packet");
    let told: Vec<u8> = abi::decode(&kept).unwrap();
    let delivery = role::Delivery {
        to: LINK,
        seq,
        result,
    };
    abi::decode(&[told, abi::encode(&delivery)].concat()).unwrap()
}

fn welcome(link: LinkId) -> Op {
    let greeting = conversations::parse_message("Hello from duckpond.");
    abi::decode(&[crate::pond_welcome(greeting), abi::encode(&link)].concat()).unwrap()
}

fn pond_post(id: &str, text: &str) -> Wire {
    from_afar(&crate::pond_channel_id(LINK), id, text)
}

fn naming(number: AccountNumber, text: &str) -> Span {
    Span {
        text: text.into(),
        marks: vec![Mark::Mention(Principal::Account(number))],
    }
}

#[test]
fn a_local_post_in_a_linked_channel_sends_one_packet_and_a_foreign_post_sends_none() {
    let chain = chain();
    let hi = posted(
        "general",
        "a1",
        vec![Block::Paragraph(vec![
            naming(2, "<@2>"),
            naming(CHIEF, "<@chief>"),
        ])],
    );
    write(&chain, ADA, &hi).unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one post sends one packet, not {}", packets.len());
    };
    assert_eq!((packet.from, packet.name.as_str()), (1, "Ada"));
    let Wire::Post {
        room,
        message_id,
        thread: None,
        blocks,
        ..
    } = sent(packet)
    else {
        panic!("a root post is sent as a post");
    };
    assert_eq!((room.as_str(), message_id.as_str()), ("lobby", "a1"));
    let [Block::Paragraph(spans)] = blocks.as_slice() else {
        panic!("one paragraph");
    };
    let mentioned: Vec<Vec<Mark>> = spans.iter().map(|span| span.marks.clone()).collect();
    assert_eq!(
        mentioned,
        [
            vec![Mark::Mention(Principal::Account(FOREIGN | 2))],
            vec![Mark::Mention(Principal::Account(18))],
        ]
    );

    afar(&chain, CHIEF, &peer_post("b1", "from the lobby", None)).unwrap();
    let liked = Wire::React {
        room: "general".into(),
        message: Named::Here("a1".into()),
        emoji: "👍".into(),
        on: true,
    };
    afar(&chain, CHIEF, &liked).unwrap();
    assert_eq!(
        outbound(&chain).len(),
        1,
        "what came from there is not sent on"
    );

    write(&chain, BO, &post("quiet", "q1", "an unlinked room", None)).unwrap();
    assert_eq!(outbound(&chain).len(), 1);
}

#[test]
fn a_post_holding_a_block_chat_cannot_read_lands_and_only_its_sending_on_is_refused() {
    let chain = chain();
    let posted = written_trait::Did::Posted {
        thread: None,
        blocks: abi::open::Open::carried(vec![1, 0, 0, 0, 250, 7]),
        notice: false,
        mentions: Vec::new(),
    };
    let written = written_trait::Op::Written(written_trait::Written {
        resource: room("general"),
        seq: 9,
        message_id: "later-1".into(),
        author: Principal::Account(1),
        did: posted.into(),
    });
    let conversations = Origin::Program(conversations::PROGRAM.into());
    let told = Sealed::of::<written_trait::Op>(&written);
    chain.submit(conversations, crate::PROGRAM, &told).unwrap();
    assert!(outbound(&chain).is_empty());
    let told = deliveries(&chain, &["later-1"]);
    let [(_, crate::PeerDelivery::Refused(refusal))] = told.as_slice() else {
        panic!("the post is told as not sent on: {told:?}");
    };
    assert_eq!(refusal.reason, code::UNSUPPORTED);
}

#[test]
fn a_mention_of_an_account_there_arrives_as_the_account_issued_it_here_or_as_text() {
    let chain = chain();
    let mentions = vec![Block::Paragraph(vec![
        naming(FOREIGN | 19, "@19@there"),
        naming(FOREIGN | 404, "@404@there"),
        naming(2, "<@2>"),
    ])];
    let arriving = posting("general", "b1", mentions, Vec::new());
    afar(&chain, CHIEF, &arriving).unwrap();
    let Some(Block::Paragraph(spans)) = by_id(&chain, &copy_id(LINK, "b1")).blocks.first().cloned()
    else {
        panic!("one paragraph");
    };
    let marks: Vec<(String, Vec<Mark>)> = (spans.into_iter())
        .map(|span| (span.text, span.marks))
        .collect();
    assert_eq!(
        marks,
        [
            (
                "@19@there".to_owned(),
                vec![Mark::Mention(Principal::Account(DEV))]
            ),
            ("@404@there".to_owned(), Vec::new()),
            (
                "<@2>".to_owned(),
                vec![Mark::Mention(Principal::Account(2))]
            ),
        ]
    );
}

#[test]
fn edits_deletes_reactions_and_replies_name_each_message_where_it_began() {
    let chain = chain();
    write(&chain, ADA, &post("general", "a1", "mine", None)).unwrap();
    let mine = by_id(&chain, "a1").seq;
    afar(&chain, CHIEF, &peer_post("b1", "theirs", None)).unwrap();
    let theirs = by_id(&chain, &copy_id(LINK, "b1")).seq;
    let edit = conversations::Op::Edit {
        resource: room("general"),
        seq: mine,
        blocks: conversations::parse_message("mine, edited"),
        base_rev: Some(0),
    };
    write(&chain, ADA, &edit).unwrap();
    let react = conversations::Op::React {
        resource: room("general"),
        seq: theirs,
        emoji: "👍".into(),
        on: true,
    };
    write(&chain, BO, &react).unwrap();
    write(&chain, BO, &post("general", "a2", "a reply", Some(theirs))).unwrap();
    let delete = conversations::Op::Delete {
        resource: room("general"),
        seq: mine,
    };
    write(&chain, ADA, &delete).unwrap();
    let writes: Vec<Wire> = outbound(&chain).iter().map(sent).collect();
    let there = |id: &str| Named::There(id.into());
    let here = |id: &str| Named::Here(id.into());
    let lobby = || "lobby".to_owned();
    assert_eq!(
        writes,
        [
            Wire::Post {
                room: lobby(),
                message_id: "a1".into(),
                thread: None,
                blocks: conversations::parse_message("mine"),
                files: Vec::new(),
            },
            Wire::Edit {
                room: lobby(),
                message: there("a1"),
                blocks: conversations::parse_message("mine, edited"),
                base_rev: None,
                files: Vec::new(),
            },
            Wire::React {
                room: lobby(),
                message: here("b1"),
                emoji: "👍".into(),
                on: true,
            },
            Wire::Post {
                room: lobby(),
                message_id: "a2".into(),
                thread: Some(here("b1")),
                blocks: conversations::parse_message("a reply"),
                files: Vec::new(),
            },
            Wire::Delete {
                room: lobby(),
                message: there("a1"),
            },
        ]
    );
}

#[test]
fn a_write_from_the_peer_runs_as_its_author_on_the_message_it_names() {
    let chain = chain();
    write(&chain, ADA, &post("general", "a1", "here first", None)).unwrap();
    afar(&chain, CHIEF, &peer_post("b1", "there first", None)).unwrap();
    let copy = by_id(&chain, &copy_id(LINK, "b1"));
    assert_eq!(copy.author, Principal::Account(CHIEF));
    let reply = peer_post("b2", "a reply there", Some(Named::There("b1".into())));
    afar(&chain, DEV, &reply).unwrap();
    assert_eq!(by_id(&chain, &copy_id(LINK, "b2")).thread, Some(copy.seq));
    let on_ours = Wire::React {
        room: "general".into(),
        message: Named::Here("a1".into()),
        emoji: "🎉".into(),
        on: true,
    };
    afar(&chain, DEV, &on_ours).unwrap();
    assert_eq!(by_id(&chain, "a1").reactions[0].emoji, "🎉");
    let edit = |text: &str| Wire::Edit {
        room: "general".into(),
        message: Named::There("b1".into()),
        blocks: conversations::parse_message(text),
        base_rev: None,
        files: Vec::new(),
    };
    let not_theirs = afar(&chain, DEV, &edit("taken"));
    assert_eq!(code_of(not_theirs), code::UNAUTHORIZED);
    afar(&chain, CHIEF, &edit("there first, edited")).unwrap();
    assert_eq!(by_id(&chain, &copy.message_id).text, "there first, edited");
    let missing = peer_post("b3", "under nothing", Some(Named::There("b9".into())));
    let missing = afar(&chain, CHIEF, &missing);
    assert_eq!(code_of(missing), code::NOT_FOUND);
    let named_by_hand = post("general", &copy_id(LINK, "b5"), "squatting", None);
    assert_eq!(
        code_of(write(&chain, BO, &named_by_hand)),
        code::UNAUTHORIZED
    );
    let delete = Wire::Delete {
        room: "general".into(),
        message: Named::There("b1".into()),
    };
    afar(&chain, CHIEF, &delete).unwrap();
    assert!(by_id(&chain, &copy.message_id).deleted);
}

#[test]
fn an_op_of_chats_own_is_taken_from_no_user_of_another_network() {
    let chain = chain();
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    let over_the_link = chain.submit_acting(crosspond::PROGRAM, CHIEF, crate::PROGRAM, &join);
    let refused = over_the_link.expect_err("a delivery is an op of a protocol");
    assert!(refused.message.contains("by a protocol"), "{refused:?}");
    let by_another_program =
        chain.submit_acting(attribution::PROGRAM, CHIEF, crate::PROGRAM, &join);
    assert_eq!(code_of(by_another_program), code::UNAUTHORIZED);
    assert!(!seated(&chain, "general", CHIEF));
}

#[test]
fn a_write_goes_whatever_is_known_of_the_other_network_and_its_refusal_is_kept_here() {
    let chain = chain();
    let answers = [None, Some([].as_slice()), Some([[9; 32]].as_slice())];
    for (sent, versions) in answers.into_iter().enumerate() {
        heard_to_speak(&chain, versions);
        let id = format!("g{sent}");
        write(&chain, ADA, &post("general", &id, "anyone there?", None)).unwrap();
        assert_eq!(outbound(&chain).len(), sent + 1);
        let refusal = abi::Refusal::new(code::UNSUPPORTED, "no program fills the role");
        answer_all(&chain, sent, &Err(refusal.clone()));
        assert_eq!(
            deliveries(&chain, &[&id]),
            [(id, crate::PeerDelivery::Refused(refusal))]
        );
    }
}

#[test]
fn a_write_over_a_link_not_confirmed_yet_stands_here_and_says_why() {
    let chain = chain();
    let other = opening(&chain, [0x77; 32], None);
    chain
        .submit(signed(ADA), crate::PROGRAM, &link("quiet", other))
        .unwrap();
    write(&chain, ADA, &post("quiet", "q1", "anyone there?", None)).unwrap();
    assert_eq!(by_id(&chain, "q1").message_id, "q1");
    let told = deliveries_in(&chain, "quiet", &["q1"]);
    let [(_, crate::PeerDelivery::Refused(refusal))] = told.as_slice() else {
        panic!("the post says it was not sent: {told:?}");
    };
    assert_eq!(refusal.reason, code::NOT_YET);
    assert!(refusal.sentence.contains("not confirmed yet"), "{refusal}");
}

fn told_to(chain: &MockChain, recipient: AccountNumber) -> Vec<attribution::Change> {
    let page = Paged::default();
    let asked = attribution::Query::Changes { page };
    let attribution::Reply::Changes(page) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!("Changes answers changes");
    };
    (page.items.into_iter())
        .filter(|change| change.recipient == recipient)
        .collect()
}

#[test]
fn a_post_from_the_peer_reaches_whoever_listens_to_the_channel_here() {
    let chain = chain();
    let listen = conversations::Op::Listen {
        resource: room("general"),
        listening: true,
    };
    write(&chain, BO, &listen).unwrap();
    afar(&chain, CHIEF, &peer_post("b1", "anyone here?", None)).unwrap();
    let told = told_to(&chain, 2);
    let heard: Vec<(Reason, Actor)> = (told.into_iter())
        .map(|change| (change.reason, change.actor))
        .collect();
    assert_eq!(
        heard,
        [(
            Reason::Defined(conversations::attributed::LISTEN.into()),
            Actor::Account(CHIEF),
        )]
    );
}

#[test]
fn a_notice_names_whom_a_message_mentions_on_either_network() {
    let chain = chain();
    let mentions = vec![Block::Paragraph(vec![
        naming(2, "<@2>"),
        Span::plain(" ask "),
        naming(FOREIGN | 19, "@19@there"),
    ])];
    let arriving = posting("general", "b1", mentions, Vec::new());
    afar(&chain, CHIEF, &arriving).unwrap();
    let told = told_to(&chain, 2);
    let told = (told.iter())
        .find(|change| change.reason == Reason::Mention)
        .expect("Bo is told of the mention");
    let asked = attribution::Query::Worded { seq: told.seq };
    let attribution::Reply::Worded(Some(worded)) =
        chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!("Worded answers the notice");
    };
    assert_eq!(
        worded.words.unwrap().body,
        "there/chief: @Bo ask @there/dev"
    );
}

#[test]
fn only_whoever_may_rename_a_channel_links_it_and_only_to_an_open_link() {
    let chain = chain();
    let by_bo = chain.submit(signed(BO), crate::PROGRAM, &link("quiet", LINK));
    assert_eq!(code_of(by_bo), code::UNAUTHORIZED);
    let nowhere = chain.submit(signed(ADA), crate::PROGRAM, &link("quiet", 99));
    assert_eq!(code_of(nowhere), code::NOT_FOUND);
    let dm = Op::CreateDmChannel {
        counterpart: 2,
        name: "ada and bo".into(),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &dm).unwrap();
    let direct = chain.submit(signed(ADA), crate::PROGRAM, &link("dm-1-2", LINK));
    assert_eq!(code_of(direct), code::UNAUTHORIZED);
    let peer = |channel: &str| {
        let asked = Query::Peer {
            channel_id: channel.into(),
        };
        let Reply::Peer(peer) = chain.query(crate::PROGRAM, &asked).unwrap() else {
            panic!("Peer answers a peer");
        };
        peer
    };
    assert_eq!(peer("quiet"), None);
    assert_eq!(peer("general").map(|peer| peer.link), Some(LINK));
    let validators = MockHost::role(abi::role::VALIDATORS);
    let close = role::Op::Close { link: LINK };
    chain
        .submit(Origin::Program(validators), crosspond::PROGRAM, &close)
        .unwrap();
    let closed = chain.submit(signed(ADA), crate::PROGRAM, &link("quiet", LINK));
    assert_eq!(code_of(closed), code::WRONG_STATE);
    let unlink = Op::Link {
        channel_id: "general".into(),
        peer: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &unlink).unwrap();
    assert_eq!(peer("general"), None);
    write(&chain, ADA, &post("general", "a1", "hi", None)).unwrap();
}

fn notifying(room: &str) -> Wire {
    Wire::Notify {
        room: room.into(),
        message_id: "n1".into(),
        thread: None,
        notice: conversations::Notice {
            kind: "pod".into(),
            group: "builds-1".into(),
            subject: "pod builds-1".into(),
            link: None,
            status: conversations::message::Status::Failed,
            detail: "exit code 1".into(),
            concerns: Vec::new(),
        },
    }
}

#[test]
fn a_write_from_another_network_lands_only_in_a_channel_linked_to_that_network() {
    let chain = chain();
    let hello = |room: &str, id: &str| from_afar(room, id, "hello from there");
    let unlinked = afar(&chain, CHIEF, &hello("quiet", "q1"));
    assert_eq!(code_of(unlinked), code::UNAUTHORIZED);
    let notice = afar(&chain, CHIEF, &notifying("quiet"));
    assert_eq!(code_of(notice), code::UNAUTHORIZED);
    let other = afar(&chain, STRANGER, &hello("general", "g1"));
    assert_eq!(code_of(other), code::UNAUTHORIZED);
    for id in [
        copy_id(LINK, "q1"),
        copy_id(LINK, "n1"),
        copy_id(ELSEWHERE, "g1"),
    ] {
        assert!(!held(&chain, &id), "{id} was stored");
    }
    afar(&chain, CHIEF, &hello("general", "g2")).unwrap();
    afar(&chain, CHIEF, &notifying("general")).unwrap();
    assert!(held(&chain, &copy_id(LINK, "n1")));
    let unlink = Op::Link {
        channel_id: "general".into(),
        peer: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &unlink).unwrap();
    let after = afar(&chain, CHIEF, &hello("general", "g3"));
    assert_eq!(code_of(after), code::UNAUTHORIZED);
    let edit = Wire::Edit {
        room: "general".into(),
        message: Named::There("g2".into()),
        blocks: conversations::parse_message("changed after the unlink"),
        base_rev: None,
        files: Vec::new(),
    };
    let edited = afar(&chain, CHIEF, &edit);
    assert_eq!(code_of(edited), code::UNAUTHORIZED);
    assert_eq!(by_id(&chain, &copy_id(LINK, "g2")).text, "hello from there");
}

#[test]
fn a_local_write_names_a_user_of_another_network_only_in_a_linked_channel() {
    let chain = chain();
    let naming_chief = || vec![Block::Paragraph(vec![naming(CHIEF, "<@chief>")])];
    let mentioned = |id: &str| -> Vec<AccountNumber> {
        let row = by_id(&chain, id);
        (conversations::every_block(&row.blocks))
            .flat_map(Block::spans)
            .flat_map(|span| span.marks.clone())
            .filter_map(|mark| match mark {
                Mark::Mention(Principal::Account(number)) => Some(number),
                _ => None,
            })
            .collect()
    };
    write(&chain, ADA, &posted("quiet", "q1", naming_chief())).unwrap();
    assert_eq!(mentioned("q1"), Vec::<AccountNumber>::new());
    let seat = Op::SetMembership {
        channel_id: "quiet".into(),
        principal: Principal::Account(CHIEF),
        member: true,
    };
    let seated = chain.submit(signed(ADA), crate::PROGRAM, &seat);
    assert_eq!(code_of(seated), code::UNAUTHORIZED);
    write(&chain, ADA, &post("quiet", "q2", "no one from there", None)).unwrap();
    let edit = conversations::Op::Edit {
        resource: room("quiet"),
        seq: by_id(&chain, "q2").seq,
        blocks: naming_chief(),
        base_rev: None,
    };
    write(&chain, ADA, &edit).unwrap();
    assert_eq!(mentioned("q2"), Vec::<AccountNumber>::new());
    write(&chain, ADA, &posted("general", "g1", naming_chief())).unwrap();
    assert_eq!(mentioned("g1"), vec![CHIEF]);
}

#[test]
fn a_direct_room_with_a_user_of_another_network_carries_each_side_to_the_other() {
    let chain = chain();
    let opened = chain
        .submit(signed(ADA), crate::PROGRAM, &foreign_dm(CHIEF))
        .unwrap();
    let dm = crate::foreign_dm_channel_id(1, 18, LINK);
    let opened: crate::OpenedRoom = abi::decode(&opened).unwrap();
    assert_eq!(opened.channel_id, dm);
    assert_eq!(crate::foreign_dm_peers(&dm), Some((1, LINK, 18)));
    assert_eq!(crate::dm_peers(&dm), None);
    assert!(crate::is_direct(&dm));
    let local = chain.submit(signed(ADA), crate::PROGRAM, &foreign_dm(2));
    assert_eq!(code_of(local), code::INVALID_INPUT);
    let looked_for = Query::LinksFound(store::found::LinksFound {
        text: "chief".into(),
        page: PageRequest::first(20),
    });
    let found = chain.query_as(signed(ADA), crate::PROGRAM, &looked_for);
    let Reply::LinksFound(links) = found.unwrap() else {
        panic!("LinksFound answers links");
    };
    let links = links.items.iter().map(|link| link.read().unwrap());
    let called: Vec<(String, String)> = links.map(|link| (link.address, link.name)).collect();
    let address = ducklink::path(crate::PROGRAM, &[&dm]).unwrap();
    assert_eq!(called, [(address, "there/chief".to_owned())]);
    write(&chain, ADA, &post(&dm, "d1", "hello there", None)).unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one post sends one packet, not {}", packets.len());
    };
    let Wire::Post {
        room, thread: None, ..
    } = sent(packet)
    else {
        panic!("a root post is sent as a post");
    };
    assert_eq!(room, crate::foreign_dm_channel_id(18, 1, THERE_LINK));

    let by_bo = write(&chain, BO, &post(&dm, "b1", "me too", None));
    assert_eq!(code_of(by_bo), code::UNAUTHORIZED);
    let linked = chain.submit(signed(ADA), crate::PROGRAM, &link(&dm, LINK));
    assert_eq!(code_of(linked), code::UNAUTHORIZED);
    let from_dev = afar(&chain, DEV, &from_afar(&dm, "c0", "hi"));
    assert_eq!(code_of(from_dev), code::UNAUTHORIZED);

    afar(&chain, CHIEF, &from_afar(&dm, "c1", "hi Ada")).unwrap();
    assert!(lands_in(&by_id(&chain, &copy_id(LINK, "c1")), &dm));
    assert_eq!(
        outbound(&chain).len(),
        1,
        "what came from there is not sent on"
    );
}

#[test]
fn either_op_that_opens_a_direct_room_opens_the_one_shared_with_the_other_network() {
    let by_either = Op::CreateDmChannel {
        counterpart: CHIEF,
        name: "chief".into(),
    };
    for first in [by_either.clone(), foreign_dm(CHIEF)] {
        let chain = chain();
        for op in [first, by_either.clone()] {
            let opened = chain.submit(signed(ADA), crate::PROGRAM, &op).unwrap();
            let opened: crate::OpenedRoom = abi::decode(&opened).unwrap();
            assert_eq!(opened.channel_id, crate::foreign_dm_channel_id(1, 18, LINK));
        }
        let here = Query::Channel {
            channel_id: crate::dm_channel_id(1, CHIEF),
        };
        let here = chain.query(crate::PROGRAM, &here).unwrap();
        assert!(matches!(here, Reply::Channel(None)), "no room of its own");
    }
}

#[test]
fn a_direct_room_with_a_person_there_takes_nothing_in_the_clear_from_either_side() {
    let chain = chain();
    let open = foreign_dm(DEV);
    chain.submit(signed(ADA), crate::PROGRAM, &open).unwrap();
    let dm = crate::foreign_dm_channel_id(1, 19, LINK);
    let ours = write(&chain, ADA, &post(&dm, "d1", "in the clear", None));
    assert_eq!(code_of(ours), code::WRONG_STATE);
    let theirs = afar(&chain, DEV, &from_afar(&dm, "c1", "in the clear"));
    assert_eq!(code_of(theirs), code::WRONG_STATE);
    assert!(outbound(&chain).is_empty());

    let sealed_only = |id: &str| {
        let asked = Query::SealedOnly {
            kind: crate::discussed::ROOM.into(),
            id: id.into(),
        };
        match chain.query(crate::PROGRAM, &asked).unwrap() {
            Reply::SealedOnly(sealed_only) => sealed_only,
            other => panic!("SealedOnly answered {other:?}"),
        }
    };
    let told_by_conversations = |id: &str| {
        let asked = conversations::Query::SealedOnly {
            resource: crate::room(id),
        };
        match chain.query(conversations::PROGRAM, &asked).unwrap() {
            conversations::Reply::SealedOnly(sealed_only) => sealed_only,
            other => panic!("SealedOnly answered {other:?}"),
        }
    };
    let with_an_agent = crate::foreign_dm_channel_id(1, 18, LINK);
    for (id, is_sealed_only) in [(&*dm, true), (&with_an_agent, false), ("general", false)] {
        assert_eq!(sealed_only(id), is_sealed_only);
        assert_eq!(told_by_conversations(id), is_sealed_only);
    }

    let news = Wire::News {
        room: dm,
        news: conversations::News::Asked { package: None },
    };
    let by_an_account_alone = afar(&chain, DEV, &news);
    assert_eq!(code_of(by_an_account_alone), code::UNAUTHORIZED);
}

fn is_open(chain: &MockChain, channel_id: &str) -> bool {
    let key = crate::state::CHANNELS.key(&channel_id.to_owned());
    chain.host(crate::PROGRAM).borrow().state.contains_key(&key)
}

#[test]
fn a_network_the_door_let_in_has_the_shared_room_and_opens_no_direct_one() {
    let chain = chain();
    let_in_by_the_door(&chain);
    assert_eq!(opened_by(&chain), Some(role::OpenedBy::Door));
    let dm = crate::foreign_dm_channel_id(2, 18, LINK);
    let ask_for_keys = Wire::News {
        room: dm.clone(),
        news: conversations::News::Asked { package: None },
    };
    let refusals = [
        afar(&chain, CHIEF, &from_afar(&dm, "c1", "hi Bo")),
        their_chat(&chain, &ask_for_keys),
    ];
    for refused in refusals {
        let refused = refused.expect_err("no direct room opens from there");
        assert_eq!(refused.code, code::UNAUTHORIZED);
        for said in [
            "from there yet",
            "the room the two networks share",
            "Decide",
        ] {
            assert!(refused.message.contains(said), "{refused:?}");
        }
    }
    assert!(!is_open(&chain, &dm));
    assert!(!held(&chain, &copy_id(LINK, "c1")));

    let pond = crate::pond_channel_id(LINK);
    afar(&chain, CHIEF, &pond_post("w1", "anyone here?")).unwrap();
    assert!(lands_in(&by_id(&chain, &copy_id(LINK, "w1")), &pond));
    write(&chain, ADA, &post(&pond, "a1", "yes", None)).unwrap();
    let packets = outbound(&chain);
    let [answer] = packets.as_slice() else {
        panic!("one answer sends one packet, not {}", packets.len());
    };
    assert_eq!(room_there(answer), crate::pond_channel_id(THERE_LINK));
}

#[test]
fn a_direct_room_opened_here_takes_the_answers_of_a_network_the_door_let_in() {
    let chain = chain();
    let_in_by_the_door(&chain);
    chain
        .submit(signed(ADA), crate::PROGRAM, &foreign_dm(CHIEF))
        .unwrap();
    let with_ada = crate::foreign_dm_channel_id(1, 18, LINK);
    afar(&chain, CHIEF, &from_afar(&with_ada, "c1", "hi Ada")).unwrap();
    assert!(lands_in(&by_id(&chain, &copy_id(LINK, "c1")), &with_ada));
    let with_bo = crate::foreign_dm_channel_id(2, 18, LINK);
    let to_bo = afar(&chain, CHIEF, &from_afar(&with_bo, "c2", "hi Bo"));
    assert_eq!(code_of(to_bo), code::UNAUTHORIZED);
}

#[test]
fn a_network_named_for_messaging_opens_direct_rooms_until_its_name_is_taken_off() {
    let chain = chain();
    let_in_by_the_door(&chain);
    ported(&chain, vec![LINK]);
    let with_bo = crate::foreign_dm_channel_id(2, 18, LINK);
    afar(&chain, CHIEF, &from_afar(&with_bo, "c1", "hi Bo")).unwrap();
    ported(&chain, Vec::new());
    assert_eq!(opened_by(&chain), Some(role::OpenedBy::Door));
    afar(&chain, CHIEF, &from_afar(&with_bo, "c2", "still here?")).unwrap();
    assert!(lands_in(&by_id(&chain, &copy_id(LINK, "c2")), &with_bo));
    let with_ada = crate::foreign_dm_channel_id(1, 18, LINK);
    let to_ada = afar(&chain, CHIEF, &from_afar(&with_ada, "c3", "hi Ada"));
    assert_eq!(code_of(to_ada), code::UNAUTHORIZED);
}

#[test]
fn the_first_write_from_another_network_opens_the_direct_room_here() {
    let chain = chain();
    ported(&chain, vec![LINK]);
    let dm = crate::foreign_dm_channel_id(2, 18, LINK);
    afar(&chain, CHIEF, &from_afar(&dm, "c1", "hi Bo")).unwrap();
    let row = by_id(&chain, &copy_id(LINK, "c1"));
    assert!(lands_in(&row, &dm));
    assert_eq!(row.author, Principal::Account(CHIEF));
    let asked = Query::Channel {
        channel_id: dm.clone(),
    };
    let Reply::Channel(Some(opened)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("the direct room is open");
    };
    assert_eq!(opened.channel.name, "there/chief");
    write(&chain, BO, &post(&dm, "b1", "hi chief", None)).unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one post sends one packet, not {}", packets.len());
    };
    let there = crate::foreign_dm_channel_id(18, 2, THERE_LINK);
    assert_eq!(room_there(packet), there);
    let by_ada = write(&chain, ADA, &post(&dm, "a1", "hi", None));
    assert_eq!(code_of(by_ada), code::UNAUTHORIZED);

    let padded = format!("dm-02-18@{LINK}");
    assert_eq!(crate::foreign_dm_peers(&padded), None);
    let second = afar(&chain, CHIEF, &from_afar(&padded, "c3", "hi"));
    assert_eq!(code_of(second), code::UNAUTHORIZED);

    let nobody = crate::foreign_dm_channel_id(404, 18, LINK);
    let refused = afar(&chain, CHIEF, &from_afar(&nobody, "c2", "hi"));
    assert_eq!(code_of(refused), code::INVALID_INPUT);
}

#[test]
fn a_post_sent_to_the_peer_is_owed_until_crosspond_tells_of_its_ack() {
    let chain = chain();
    write(&chain, ADA, &post("general", "hi-1", "hi", None)).unwrap();
    write(&chain, ADA, &post("general", "hi-2", "again", None)).unwrap();
    assert_eq!(outbound(&chain).len(), 2);
    assert_eq!(
        deliveries(&chain, &["hi-1", "hi-2", "never"]),
        [
            ("hi-1".to_owned(), crate::PeerDelivery::Owed),
            ("hi-2".to_owned(), crate::PeerDelivery::Owed),
        ]
    );
    assert!(delivered_over(&chain, &["hi-1", "hi-2"]).is_empty());
    let seqs: Vec<u64> = outbound(&chain).iter().map(|packet| packet.seq).collect();
    let delivered = told_back(&chain, seqs[0], Ok(Vec::new()));
    assert_eq!(
        code_of(chain.submit(signed(ADA), crate::PROGRAM, &delivered)),
        code::UNAUTHORIZED
    );
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain
        .submit(crosspond.clone(), crate::PROGRAM, &delivered)
        .unwrap();
    let refusal = abi::Refusal::new(code::UNAUTHORIZED, "no port");
    let refused = told_back(&chain, seqs[1], Err(refusal.clone()));
    chain.submit(crosspond, crate::PROGRAM, &refused).unwrap();
    assert_eq!(
        deliveries(&chain, &["hi-1", "hi-2"]),
        [
            ("hi-1".to_owned(), crate::PeerDelivery::Delivered),
            ("hi-2".to_owned(), crate::PeerDelivery::Refused(refusal)),
        ]
    );
    assert_eq!(
        delivered_over(&chain, &["hi-1", "hi-2", "never"]),
        [("hi-1".to_owned(), LINK), ("hi-2".to_owned(), LINK)]
    );
}

fn untaken(chain: &MockChain) -> Vec<(SentWrite, String)> {
    let asked = Query::Untaken {
        channel_id: "general".into(),
        page: PageRequest::default(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::Untaken(page) => (page.items.into_iter())
            .map(|untaken| (untaken.write, untaken.refusal.sentence))
            .collect(),
        other => panic!("Untaken answered {other:?}"),
    }
}

fn answer_all(chain: &MockChain, sent: usize, result: &Result<Vec<u8>, abi::Refusal>) -> usize {
    let packets = outbound(chain);
    for packet in &packets[sent..] {
        let told = told_back(chain, packet.seq, result.clone());
        let crosspond = Origin::Program(crosspond::PROGRAM.into());
        chain.submit(crosspond, crate::PROGRAM, &told).unwrap();
    }
    packets.len()
}

fn deleting(chain: &MockChain, channel: &str, id: &str) -> conversations::Op {
    conversations::Op::Delete {
        resource: room(channel),
        seq: by_id(chain, id).seq,
    }
}

fn reacting(chain: &MockChain, id: &str, on: bool) -> conversations::Op {
    conversations::Op::React {
        resource: room("general"),
        seq: by_id(chain, id).seq,
        emoji: "👍".into(),
        on,
    }
}

#[test]
fn every_write_to_the_peer_is_told_back_and_one_it_refused_shows_until_a_later_one_is_taken() {
    let chain = chain();
    write(&chain, ADA, &post("general", "hi-1", "hi", None)).unwrap();
    let sent = answer_all(&chain, 0, &Ok(Vec::new()));
    let edit = |text: &str| conversations::Op::Edit {
        resource: room("general"),
        seq: by_id(&chain, "hi-1").seq,
        blocks: vec![Block::paragraph(text)],
        base_rev: None,
    };
    let react = |on| reacting(&chain, "hi-1", on);
    write(&chain, ADA, &edit("hello")).unwrap();
    write(&chain, BO, &react(true)).unwrap();
    let archived = abi::Refusal::new(code::UNAUTHORIZED, "the room is archived");
    let sent = answer_all(&chain, sent, &Err(archived));
    let edited = SentWrite::Edit {
        message_id: "hi-1".into(),
    };
    let reacted = SentWrite::Reaction {
        message_id: "hi-1".into(),
        account: 2,
        emoji: "👍".into(),
    };
    let why = "the room is archived".to_owned();
    assert_eq!(
        untaken(&chain),
        [(edited, why.clone()), (reacted.clone(), why)]
    );
    let [(_, crate::PeerDelivery::Refused(shown))] = &deliveries(&chain, &["hi-1"])[..] else {
        panic!("a message whose edit the peer refused says so");
    };
    assert!(shown.sentence.contains("an edit"), "{shown}");
    assert!(shown.sentence.contains("the room is archived"), "{shown}");

    write(&chain, ADA, &edit("hello again")).unwrap();
    let sent = answer_all(&chain, sent, &Ok(Vec::new()));
    assert_eq!(untaken(&chain).len(), 1);
    assert_eq!(untaken(&chain)[0].0, reacted);
    write(&chain, BO, &react(false)).unwrap();
    let sent = answer_all(&chain, sent, &Ok(Vec::new()));
    assert_eq!(untaken(&chain), []);
    assert_eq!(
        deliveries(&chain, &["hi-1"]),
        [("hi-1".to_owned(), crate::PeerDelivery::Delivered)]
    );

    write(&chain, ADA, &edit("one more")).unwrap();
    let gone = abi::Refusal::new(code::NOT_FOUND, "no message hi-1");
    let sent = answer_all(&chain, sent, &Err(gone));
    write(&chain, ADA, &deleting(&chain, "general", "hi-1")).unwrap();
    answer_all(&chain, sent, &Ok(Vec::new()));
    assert_eq!(untaken(&chain), []);
}

#[test]
fn a_room_whose_link_closed_is_written_in_as_any_and_each_write_says_it_was_not_sent() {
    let chain = chain();
    let dm = "dm-1-18@1";
    chain
        .submit(signed(ADA), crate::PROGRAM, &foreign_dm(CHIEF))
        .unwrap();
    write(&chain, ADA, &post(dm, "d1", "between us", None)).unwrap();
    write(&chain, ADA, &post("general", "g1", "hi", None)).unwrap();
    let sent = outbound(&chain).len();
    let close = role::Op::Close { link: LINK };
    let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain
        .submit(validators, crosspond::PROGRAM, &close)
        .unwrap();
    write(&chain, ADA, &deleting(&chain, dm, "d1")).unwrap();
    write(&chain, ADA, &post("general", "g2", "still here", None)).unwrap();
    write(&chain, BO, &reacting(&chain, "g1", true)).unwrap();
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    chain.submit(signed(BO), crate::PROGRAM, &join).unwrap();
    assert!(outbound(&chain).len() <= sent, "nothing is sent any more");
    let told = deliveries(&chain, &["g1", "g2"]);
    for ((_, delivery), why) in told.into_iter().zip(["closed before", "is closed"]) {
        let crate::PeerDelivery::Refused(refusal) = delivery else {
            panic!("a write over a closed link says it was not sent: {delivery:?}");
        };
        assert!(refusal.sentence.contains(why), "{refusal}");
    }
    let kept: Vec<SentWrite> = (untaken(&chain).into_iter())
        .map(|(write, _)| write)
        .collect();
    assert!(kept.contains(&SentWrite::Seat { account: 2 }), "{kept:?}");
}

#[test]
fn a_posts_link_is_the_one_its_result_names_whatever_the_room_is_linked_to_now() {
    let chain = chain();
    write(&chain, ADA, &post("general", "hi-1", "hi", None)).unwrap();
    let seq = outbound(&chain)[0].seq;
    let unlink = Op::Link {
        channel_id: "general".into(),
        peer: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &unlink).unwrap();
    let ack = told_back(&chain, seq, Ok(Vec::new()));
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain.submit(crosspond, crate::PROGRAM, &ack).unwrap();
    assert_eq!(
        delivered_over(&chain, &["hi-1"]),
        [("hi-1".to_owned(), LINK)]
    );
}

#[test]
fn crossponds_welcome_opens_the_links_pond_room_and_sends_its_greeting_to_the_peer() {
    let chain = chain();
    let pond = crate::pond_channel_id(LINK);
    let by_ada = chain.submit(signed(ADA), crate::PROGRAM, &welcome(LINK));
    assert_eq!(code_of(by_ada), code::UNAUTHORIZED);
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain
        .submit(crosspond, crate::PROGRAM, &welcome(LINK))
        .unwrap();
    let asked = Query::Channel {
        channel_id: pond.clone(),
    };
    let Reply::Channel(Some(opened)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("the pond room is open");
    };
    assert_eq!(opened.channel.name, "pond/there-22222222");
    assert_eq!(opened.channel.owner, Principal::Account(1));
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("the greeting sends one packet, not {}", packets.len());
    };
    assert_eq!(room_there(packet), crate::pond_channel_id(THERE_LINK));
    assert!(matches!(sent(packet), Wire::Post { .. }));
}

#[test]
fn the_first_write_from_a_link_opens_its_pond_room_here_and_no_other_link_writes_there() {
    let chain = chain();
    let pond = crate::pond_channel_id(LINK);
    afar(&chain, CHIEF, &pond_post("w1", "Hello from duckpond.")).unwrap();
    assert!(lands_in(&by_id(&chain, &copy_id(LINK, "w1")), &pond));
    let opened = pond_room(&chain);
    assert_eq!(
        (opened.name.as_str(), &opened.owner),
        ("pond/there-22222222", &Principal::Account(1))
    );
    write(&chain, ADA, &post(&pond, "a1", "thanks", None)).unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one reply sends one packet, not {}", packets.len());
    };
    assert_eq!(room_there(packet), crate::pond_channel_id(THERE_LINK));
    let elsewhere = afar(&chain, STRANGER, &pond_post("s1", "hi"));
    assert_eq!(code_of(elsewhere), code::UNAUTHORIZED);
    assert_eq!(crate::pond_link("pond@01"), None);
}

fn pond_room(chain: &MockChain) -> crate::ChannelRow {
    let asked = Query::Channel {
        channel_id: crate::pond_channel_id(LINK),
    };
    let Reply::Channel(Some(open)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("the pond room is open");
    };
    open.channel
}

fn pond_key() -> Vec<u8> {
    crate::state::CHANNELS.key(&crate::pond_channel_id(LINK))
}

fn record_of_the_pond_room(chain: &MockChain) -> ownership::Record {
    let asked = ownership::Query::Record {
        program: crate::PROGRAM.into(),
        key: pond_key(),
    };
    match chain.query(ownership::PROGRAM, &asked).unwrap() {
        ownership::Reply::Record(Some(record)) => record,
        other => panic!("ownership records the pond room: {other:?}"),
    }
}

fn only_me_of_the_holder(chain: &MockChain) -> Option<ownership::PolicyId> {
    let asked = ownership::Query::OnlyMe {
        owner: ownership::Party::Account(1),
    };
    match chain.query(ownership::PROGRAM, &asked).unwrap() {
        ownership::Reply::OnlyMe(policy) => policy,
        other => panic!("ownership answers the holder's Only me: {other:?}"),
    }
}

type Opening<'a> = &'a dyn Fn(&MockChain) -> Result<(), Error>;

#[test]
fn the_welcome_the_first_write_and_anyone_open_one_pond_room_the_holder_holds() {
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    let welcomed = |chain: &MockChain| {
        chain
            .submit(crosspond.clone(), crate::PROGRAM, &welcome(LINK))
            .map(|_| ())
    };
    let written = |chain: &MockChain| afar(chain, CHIEF, &pond_post("w1", "hi")).map(|_| ());
    let asked = |chain: &MockChain| {
        let open = Op::OpenPond { link: LINK };
        chain.submit(signed(BO), crate::PROGRAM, &open).map(|_| ())
    };
    let openings: [Opening; 3] = [&welcomed, &written, &asked];
    for opening in openings {
        let chain = chain();
        opening(&chain).unwrap();
        let opened = pond_room(&chain);
        assert_eq!(
            (opened.name.as_str(), &opened.owner, opened.archived),
            ("pond/there-22222222", &Principal::Account(1), false)
        );
        assert!(!opened.members_only());
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        let ada_seated = (opened.id.clone(), Principal::Account(1));
        assert!(crate::state::MEMBERS.has(&ctx, &ada_seated));
        let record = record_of_the_pond_room(&chain);
        assert_eq!(record.owner, ownership::Party::Account(1));
    }
}

#[test]
fn a_pond_room_is_heard_apart_by_the_agent_that_answers_guests_from_its_first_word() {
    const FRONT: AccountNumber = 5;
    let chain = chain();
    chain.profile(Profile {
        number: FRONT,
        name: "Front".into(),
        kind: Kind::Program {
            manager: 1,
            category: Category::Agent,
            script: None,
            standing: Standing::Active,
        },
    });
    chain.answer_guests_by(FRONT);
    afar(&chain, CHIEF, &pond_post("w1", "hi")).unwrap();
    let opened = pond_room(&chain);
    assert_eq!(opened.owner, Principal::Account(1));
    let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let is_seated = |account| {
        let seat = (opened.id.clone(), Principal::Account(account));
        crate::state::MEMBERS.has(&ctx, &seat)
    };
    assert_eq!((is_seated(FRONT), is_seated(1)), (true, false));
    let access = |id: &str| {
        let access = crate::discussed::access(&ctx, crate::discussed::ROOM, id);
        access.unwrap().expect("the room is open")
    };
    let there = access(&opened.id);
    assert!(there.apart);
    assert_eq!(there.hearing.unwrap().owner, Some(FRONT));
    let general = access("general");
    assert!(!general.apart && general.hearing.is_none());
}

#[test]
fn a_pond_room_whose_links_the_vote_holds_is_roots_and_its_record_the_votes() {
    let chain = chain();
    let held_by_the_vote = role::Op::Hold {
        holder: role::Holder::Vote,
    };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain
        .submit(vote, crosspond::PROGRAM, &held_by_the_vote)
        .unwrap();
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain
        .submit(crosspond, crate::PROGRAM, &welcome(LINK))
        .unwrap();
    assert_eq!(pond_room(&chain).owner, Principal::Root);
    let record = record_of_the_pond_room(&chain);
    assert_eq!(record.owner, ownership::Party::Vote);
}

#[test]
fn a_pond_room_open_already_is_kept_as_its_holder_has_it_whoever_opens_it_again() {
    let open = Op::OpenPond { link: LINK };
    let pond = crate::pond_channel_id(LINK);
    let chain = chain();
    chain.submit(signed(BO), crate::PROGRAM, &open).unwrap();
    let rename = Op::RenameChannel {
        channel_id: pond.clone(),
        name: "our friends".into(),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &rename).unwrap();
    let renamed = pond_room(&chain);
    for key in [BO, ADA] {
        chain.submit(signed(key), crate::PROGRAM, &open).unwrap();
        assert_eq!(pond_room(&chain), renamed);
    }

    let unlink = Op::Link {
        channel_id: pond,
        peer: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &unlink).unwrap();
    let refused = chain.submit(signed(BO), crate::PROGRAM, &open).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let next = "Ask Ada (account 1) to send a Link of pond@";
    assert!(refused.message.contains(next), "{refused}");
}

#[test]
fn a_pond_room_the_vote_holds_opens_again_for_anyone() {
    let chain = chain();
    let held_by_the_vote = role::Op::Hold {
        holder: role::Holder::Vote,
    };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain
        .submit(vote, crosspond::PROGRAM, &held_by_the_vote)
        .unwrap();
    let open = Op::OpenPond { link: LINK };
    chain.submit(signed(BO), crate::PROGRAM, &open).unwrap();
    let opened = pond_room(&chain);
    chain.submit(signed(BO), crate::PROGRAM, &open).unwrap();
    assert_eq!(pond_room(&chain), opened);
}

#[test]
fn the_welcome_greets_a_pond_room_someone_opened_first() {
    let chain = chain();
    let open = Op::OpenPond { link: LINK };
    chain.submit(signed(BO), crate::PROGRAM, &open).unwrap();
    assert!(outbound(&chain).is_empty());
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain
        .submit(crosspond, crate::PROGRAM, &welcome(LINK))
        .unwrap();
    assert_eq!(outbound(&chain).len(), 1);
}

#[test]
fn a_pond_rooms_id_opens_only_as_that_links_pond_room() {
    let chain = chain();
    let create = Op::CreateChannel {
        channel_id: crate::pond_channel_id(LINK),
        name: "pond".into(),
        post_policy: PostPolicy::Open,
    };
    let by_hand = chain.submit(signed(ADA), crate::PROGRAM, &create);
    assert_eq!(code_of(by_hand), code::UNAUTHORIZED);
    let unheld = Op::OpenPond { link: ELSEWHERE };
    let unheld = chain.submit(signed(ADA), crate::PROGRAM, &unheld);
    assert_eq!(code_of(unheld), code::NOT_FOUND);
}

#[test]
fn open_pond_moves_a_pond_room_another_account_opened_once_its_record_is_chats() {
    let chain = chain();
    let pond = crate::pond_channel_id(LINK);
    let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let opened_by_crosspond = crate::ChannelRow {
        id: pond.clone(),
        name: "pond/there".into(),
        created_at: 5,
        post_policy: PostPolicy::Open,
        owner: Principal::Account(900),
        archived: false,
    };
    crate::state::CHANNELS.put(&ctx, &pond, &opened_by_crosspond);
    let crossponds = ownership::Op::Adopt {
        items: vec![ownership::Adopted {
            key: pond_key(),
            owner: ownership::Party::Account(900),
            kind: Some("chat.channel".into()),
            rule: ownership::Rule::OwnerOnly,
        }],
    };
    let chat = Origin::Program(crate::PROGRAM.into());
    chain.submit(chat, ownership::PROGRAM, &crossponds).unwrap();
    let open = Op::OpenPond { link: LINK };
    let refused = chain.submit(signed(BO), crate::PROGRAM, &open);
    assert_eq!(code_of(refused), code::UNAUTHORIZED);
    let kept = pond_room(&chain);
    assert_eq!(
        (kept.name.as_str(), &kept.owner),
        ("pond/there", &Principal::Account(900))
    );
    let to_chat = ownership::Op::Transfer {
        program: crate::PROGRAM.into(),
        key: pond_key(),
        to: ownership::Party::Account(901),
    };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, ownership::PROGRAM, &to_chat).unwrap();
    chain.submit(signed(BO), crate::PROGRAM, &open).unwrap();
    let moved = pond_room(&chain);
    assert_eq!(
        (moved.name.as_str(), &moved.owner, moved.created_at),
        ("pond/there-22222222", &Principal::Account(1), 5)
    );
    let record = record_of_the_pond_room(&chain);
    assert_eq!(
        (record.owner, Some(record.policy)),
        (ownership::Party::Account(1), only_me_of_the_holder(&chain))
    );
}

#[test]
fn a_linked_rooms_seats_cross_in_pages_and_as_they_change_and_the_peer_seats_whom_it_issued() {
    let chain = chain();
    assert_eq!(seats_sent(&chain), [(1, seats(true, vec![1], Vec::new()))]);

    their_chat(&chain, &their_seats(false, vec![18, 77, 19], Vec::new())).unwrap();
    assert!(seated(&chain, "general", CHIEF));
    assert!(
        seated(&chain, "general", DEV),
        "an account the peer's identity didn't issue is passed over, not the end of the page"
    );

    their_chat(&chain, &their_seats(false, Vec::new(), vec![19])).unwrap();
    assert!(!seated(&chain, "general", DEV));
    assert_eq!(
        seats_sent(&chain).len(),
        1,
        "a seat from there is not sent back"
    );

    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    chain.submit(signed(BO), crate::PROGRAM, &join).unwrap();
    let leave = Op::Join {
        channel_id: "general".into(),
        joined: false,
    };
    chain.submit(signed(BO), crate::PROGRAM, &leave).unwrap();
    their_chat(&chain, &their_seats(true, Vec::new(), Vec::new())).unwrap();
    assert_eq!(
        seats_sent(&chain)[1..],
        [
            (2, seats(false, vec![2], Vec::new())),
            (2, seats(false, Vec::new(), vec![2])),
            (1, seats(false, vec![1], Vec::new())),
        ]
    );

    let delivered = |after: AccountNumber, result| Op::SeatsDelivered {
        channel_id: "general".into(),
        account: 1,
        after,
        delivery: role::Delivery {
            to: LINK,
            seq: 1,
            result,
        },
    };
    assert_eq!(
        code_of(chain.submit(signed(ADA), crate::PROGRAM, &delivered(1, Ok(Vec::new())))),
        code::UNAUTHORIZED
    );
    let crosspond = || Origin::Program(crosspond::PROGRAM.into());
    let refused = abi::Refusal::new(code::NOT_FOUND, "no such room");
    chain
        .submit(crosspond(), crate::PROGRAM, &delivered(1, Err(refused)))
        .unwrap();
    assert_eq!(
        seats_sent(&chain).len(),
        4,
        "a page the peer refused ends the run"
    );
    chain
        .submit(crosspond(), crate::PROGRAM, &delivered(0, Ok(Vec::new())))
        .unwrap();
    assert_eq!(
        seats_sent(&chain)[4..],
        [(1, seats(false, vec![1], Vec::new()))],
        "the next page starts after the page's last account, whatever the peer seated"
    );
    chain
        .submit(crosspond(), crate::PROGRAM, &delivered(1, Ok(Vec::new())))
        .unwrap();
    assert_eq!(
        seats_sent(&chain).len(),
        5,
        "no seat after the last page ends the run"
    );
}

fn their_seats(first: bool, seated: Vec<AccountNumber>, risen: Vec<AccountNumber>) -> Wire {
    Wire::Seats {
        room: "general".into(),
        first,
        seated,
        risen,
    }
}

#[test]
fn an_account_there_seats_nobody_and_a_members_only_room_seats_whom_its_owner_seats() {
    let chain = chain();
    their_chat(&chain, &their_seats(false, vec![19], Vec::new())).unwrap();
    assert!(seated(&chain, "general", DEV));

    let theirs = their_seats(false, vec![18], vec![19]);
    for claimed in [None, Some(Wire::ROLE)] {
        let by_itself = handed(claimed, &theirs);
        let refused = chain.submit_acting(crosspond::PROGRAM, CHIEF, crate::PROGRAM, &by_itself);
        assert_eq!(code_of(refused), code::UNAUTHORIZED, "{claimed:?}");
        assert!(!seated(&chain, "general", CHIEF));
        assert!(seated(&chain, "general", DEV));
    }

    let closed = Op::SetPostPolicy {
        channel_id: "general".into(),
        post_policy: crate::PostPolicy::MembersOnly,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &closed).unwrap();
    their_chat(&chain, &theirs).unwrap();
    assert!(!seated(&chain, "general", CHIEF));
    assert!(!seated(&chain, "general", DEV));
    for unseated in [from_afar("general", "m1", "hello"), notifying("general")] {
        let refused = afar(&chain, CHIEF, &unseated);
        assert_eq!(code_of(refused), code::UNAUTHORIZED, "{unseated:?}");
    }
    assert!(!held(&chain, &copy_id(LINK, "m1")));
    assert!(!held(&chain, &copy_id(LINK, "n1")));
    let owners = Op::SetMembership {
        channel_id: "general".into(),
        principal: Principal::Account(CHIEF),
        member: true,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &owners).unwrap();
    assert!(seated(&chain, "general", CHIEF));
    afar(&chain, CHIEF, &notifying("general")).unwrap();
    assert!(held(&chain, &copy_id(LINK, "n1")));
}

const LANDED_AT: [u8; 32] = [0x5a; 32];
const PICTURE: &[u8] = b"a picture of the pond";
const THEIR_PATH: &str = "/chat/lobby/p1/photo.png";

struct FilesHere;

impl ::program::Program for FilesHere {
    const NAME: &'static str = files::PROGRAM;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(FilesHere: files_trait));

    fn query(_: &::program::QueryCtx, _: ()) -> Result<(), Error> {
        Ok(())
    }
}

fn not_asked<T>() -> Result<T, Error> {
    Err(::program::invalid("the files stand-in was not asked this"))
}

impl files_trait::Files for FilesHere {
    fn commit(
        ctx: &::program::ExecCtx,
        commit: files_trait::Commit,
    ) -> Result<::program::BlobId, Error> {
        ctx.set(b"committed".to_vec(), abi::encode(&commit.changes));
        Ok(::program::BlobId::Sha256(LANDED_AT))
    }

    fn home(_: &::program::QueryCtx, _: files::AccountNumber) -> Result<Option<String>, Error> {
        not_asked()
    }

    fn stat(
        ctx: &::program::QueryCtx,
        path: &str,
        at: Option<files_trait::Snapshot>,
    ) -> Result<files_trait::Stood, Error> {
        let path = path.to_owned();
        let Some(object) = ctx.get(abi::encode(&path)) else {
            return Err(::program::not_found(format!("no {path} here")));
        };
        let node = files::Node::File {
            file: abi::decode(&object).unwrap(),
            size: PICTURE.len() as u64,
            exec: false,
        };
        let entry = files::EntryInfo {
            path,
            node,
            meta: BTreeMap::new(),
        };
        Ok(files_trait::Stood {
            snapshot: at,
            entry: Some(entry),
        })
    }

    fn list(
        _: &::program::QueryCtx,
        _: files_trait::Which,
        _: Option<files_trait::Snapshot>,
        _: files::PageRequest,
    ) -> Result<files::PageResponse<files::EntryInfo>, Error> {
        not_asked()
    }

    fn read(
        _: &::program::QueryCtx,
        _: &str,
        _: Option<files_trait::Snapshot>,
        _: u64,
    ) -> Result<files_trait::Contents, Error> {
        not_asked()
    }

    fn held(
        ctx: &::program::QueryCtx,
        file: ::program::BlobId,
    ) -> Result<Option<files_trait::Held>, Error> {
        let size = PICTURE.len() as u64;
        Ok(ctx.get(abi::encode(&file)).map(|chunk| files_trait::Held {
            size,
            meta: BTreeMap::new(),
            pieces: vec![files_trait::Piece {
                blob: abi::decode(&chunk).unwrap(),
                len: size,
            }],
            sealed: false,
        }))
    }

    fn changed(_: &::program::QueryCtx, _: &str) -> Result<Option<::program::BlobId>, Error> {
        not_asked()
    }

    fn leaves(_: &::program::QueryCtx, _: &[u8]) -> Result<Vec<files_trait::Left>, Error> {
        not_asked()
    }

    fn reads_contents(_: &::program::QueryCtx, _: &[u8]) -> Result<bool, Error> {
        not_asked()
    }
}

fn messaging_role() -> String {
    Wire::ROLE.to_owned()
}

fn chunk_of(bytes: &[u8]) -> Chunk {
    let named = MockChain::default().put_blob(files::CHUNK, bytes.to_vec());
    let ::program::BlobId::Sha256(sha256) = named.unwrap() else {
        panic!("a chunk is named by its sha256");
    };
    Chunk {
        sha256,
        len: bytes.len() as u64,
    }
}

fn file_at(path: &str, snapshot: [u8; 32], bytes: &[u8]) -> (Block, File) {
    let name = path.rsplit('/').next().unwrap_or_default();
    let block = Block::Attachment(Attachment {
        path: path.into(),
        snapshot,
        name: name.into(),
        size: bytes.len() as u64,
        content_type: "image/png".into(),
    });
    let file = File {
        path: path.into(),
        snapshot,
        size: bytes.len() as u64,
        chunks: vec![chunk_of(bytes)],
    };
    (block, file)
}

fn their_file() -> (Block, File) {
    file_at(THEIR_PATH, [0x33; 32], PICTURE)
}

fn copied_under(path: &str, room: &str, message: &str) -> bool {
    let folder = format!("/chat/{room}/{message}/");
    let Some(rest) = path.strip_prefix(&folder) else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    matches!(parts.as_slice(), [identity, "photo.png"] if identity.len() == 16)
}

fn posting(room: &str, id: &str, blocks: Vec<Block>, files: Vec<File>) -> Wire {
    Wire::Post {
        room: room.into(),
        message_id: id.into(),
        thread: None,
        blocks,
        files,
    }
}

fn spoken(chain: &MockChain, op: &Wire) -> Result<Vec<u8>, Error> {
    afar(chain, CHIEF, op)
}

fn fetched(chain: &MockChain, chunk: &Chunk, state: role::Carrying) -> Result<Vec<u8>, Error> {
    let fetched = Op::Fetched {
        link: LINK,
        request: 1,
        blob: ::program::BlobId::Sha256(chunk.sha256),
        state,
    };
    let by_crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain.submit(by_crosspond, crate::PROGRAM, &fetched)
}

fn attachments(row: &MsgRow) -> Vec<Attachment> {
    (row.blocks.iter())
        .filter_map(|block| match block {
            Block::Attachment(file) => Some(file.clone()),
            _ => None,
        })
        .collect()
}

fn committed(chain: &MockChain) -> Option<Vec<files_trait::Change>> {
    let host = chain.host(files::PROGRAM).borrow();
    let kept = host.state.get(b"committed".as_slice())?;
    Some(abi::decode(kept).unwrap())
}

#[test]
fn a_file_a_write_from_afar_attaches_is_fetched_put_in_files_here_and_named_by_the_write() {
    let chain = chain();
    let (block, file) = their_file();
    let chunk = file.chunks[0].clone();
    let blocks = vec![Block::paragraph("look"), block.clone()];
    spoken(
        &chain,
        &posting("general", "p1", blocks, vec![file.clone()]),
    )
    .unwrap();
    assert!(
        !held(&chain, &copy_id(LINK, "p1")),
        "the post waits for its file"
    );
    assert_eq!(committed(&chain), None);

    chain.put_blob(files::CHUNK, PICTURE.to_vec()).unwrap();
    fetched(&chain, &chunk, role::Carrying::Received).unwrap();
    let commits = committed(&chain);
    let Some(
        [
            files_trait::Change::Put {
                path, size, blobs, ..
            },
        ],
    ) = commits.as_deref()
    else {
        panic!("one commit puts the one file");
    };
    assert!(copied_under(path, "general", &copy_id(LINK, "p1")));
    let here = path.clone();
    let chunks = vec![::program::BlobId::Sha256(chunk.sha256)];
    assert_eq!((*size, blobs), (PICTURE.len() as u64, &chunks));
    let row = by_id(&chain, &copy_id(LINK, "p1"));
    let landed = attachments(&row);
    assert_eq!(landed.len(), 1);
    assert_eq!(
        (landed[0].path.as_str(), landed[0].snapshot),
        (here.as_str(), LANDED_AT)
    );
    assert_eq!(landed[0].name, "photo.png");

    let edit = Wire::Edit {
        room: "general".into(),
        message: Named::There("p1".into()),
        blocks: vec![Block::paragraph("look again"), block],
        base_rev: None,
        files: vec![file],
    };
    spoken(&chain, &edit).unwrap();
    let row = by_id(&chain, &copy_id(LINK, "p1"));
    assert_eq!(row.blocks[0], Block::paragraph("look again"));
    assert_eq!(
        attachments(&row)[0].path,
        here,
        "a file put here once is named again"
    );

    let dusk: &[u8] = b"the pond at dusk";
    let (renewed, version) = file_at(THEIR_PATH, [0x34; 32], dusk);
    let swap = Wire::Edit {
        room: "general".into(),
        message: Named::There("p1".into()),
        blocks: vec![renewed],
        base_rev: None,
        files: vec![version.clone()],
    };
    spoken(&chain, &swap).unwrap();
    chain.put_blob(files::CHUNK, dusk.to_vec()).unwrap();
    fetched(&chain, &version.chunks[0], role::Carrying::Received).unwrap();
    let row = by_id(&chain, &copy_id(LINK, "p1"));
    let swapped = attachments(&row)[0].path.clone();
    assert!(copied_under(&swapped, "general", &copy_id(LINK, "p1")));
    assert_ne!(
        swapped, here,
        "a new version of a file of one name gets a path of its own"
    );
}

#[test]
fn a_file_whose_fetch_failed_stays_named_as_its_sender_named_it() {
    let chain = chain();
    let (block, file) = their_file();
    let chunk = file.chunks[0].clone();
    spoken(&chain, &posting("general", "p1", vec![block], vec![file])).unwrap();
    let failed = role::Carrying::Failed {
        why: "the relay refused".into(),
    };
    fetched(&chain, &chunk, failed).unwrap();
    assert_eq!(committed(&chain), None);
    let row = by_id(&chain, &copy_id(LINK, "p1"));
    assert_eq!(attachments(&row)[0].path, THEIR_PATH);
}

#[test]
fn a_write_waits_only_for_its_own_files_and_for_a_message_it_names_that_still_waits() {
    let chain = chain();
    let (block, file) = their_file();
    let chunk = file.chunks[0].clone();
    spoken(&chain, &posting("general", "p1", vec![block], vec![file])).unwrap();
    let second = posting(
        "general",
        "p2",
        vec![Block::paragraph("second")],
        Vec::new(),
    );
    spoken(&chain, &second).unwrap();
    assert!(
        held(&chain, &copy_id(LINK, "p2")),
        "p2 names nothing still waiting"
    );
    let reply = Wire::Post {
        room: "general".into(),
        message_id: "r1".into(),
        thread: Some(Named::There("p1".into())),
        blocks: vec![Block::paragraph("nice")],
        files: Vec::new(),
    };
    spoken(&chain, &reply).unwrap();
    let edit = Wire::Edit {
        room: "general".into(),
        message: Named::There("p1".into()),
        blocks: vec![Block::paragraph("edited")],
        base_rev: None,
        files: Vec::new(),
    };
    spoken(&chain, &edit).unwrap();
    assert!(
        !held(&chain, &copy_id(LINK, "r1")),
        "a reply waits for its thread root"
    );
    let elsewhere = posting(
        "quiet",
        "q1",
        vec![Block::paragraph("elsewhere")],
        Vec::new(),
    );
    let quiet_is_unlinked = spoken(&chain, &elsewhere);
    assert_eq!(code_of(quiet_is_unlinked), code::UNAUTHORIZED);

    chain.put_blob(files::CHUNK, PICTURE.to_vec()).unwrap();
    fetched(&chain, &chunk, role::Carrying::Received).unwrap();
    let root = by_id(&chain, &copy_id(LINK, "p1"));
    assert_eq!(root.blocks, [Block::paragraph("edited")]);
    assert!(held(&chain, &copy_id(LINK, "r1")));
}

#[test]
fn two_files_of_one_name_in_one_write_each_land_at_a_path_of_their_own() {
    let chain = chain();
    let (first_block, first) = file_at(THEIR_PATH, [0x33; 32], PICTURE);
    let (second_block, second) = file_at("/chat/lobby/p1/2/photo.png", [0x35; 32], PICTURE);
    let blocks = vec![first_block, second_block];
    let files = vec![first.clone(), second];
    spoken(&chain, &posting("general", "p1", blocks, files)).unwrap();
    chain.put_blob(files::CHUNK, PICTURE.to_vec()).unwrap();
    fetched(&chain, &first.chunks[0], role::Carrying::Received).unwrap();
    let commits = committed(&chain);
    let Some(
        [
            files_trait::Change::Put { path: one, .. },
            files_trait::Change::Put { path: two, .. },
        ],
    ) = commits.as_deref()
    else {
        panic!("one commit puts both files");
    };
    assert_ne!(one, two);
    let row = by_id(&chain, &copy_id(LINK, "p1"));
    let landed: Vec<String> = (attachments(&row).into_iter())
        .map(|file| file.path)
        .collect();
    assert_eq!(landed, [one.clone(), two.clone()]);
}

#[test]
fn a_file_in_a_direct_room_with_a_user_there_lands_in_that_rooms_files() {
    let chain = chain();
    ported(&chain, vec![LINK]);
    let dm = crate::foreign_dm_channel_id(2, 18, LINK);
    let (block, file) = their_file();
    let chunk = file.chunks[0].clone();
    spoken(&chain, &posting(&dm, "d1", vec![block], vec![file])).unwrap();
    chain.put_blob(files::CHUNK, PICTURE.to_vec()).unwrap();
    fetched(&chain, &chunk, role::Carrying::Received).unwrap();
    let row = by_id(&chain, &copy_id(LINK, "d1"));
    assert!(lands_in(&row, &dm));
    let here = attachments(&row)[0].path.clone();
    assert!(copied_under(&here, &dm, &copy_id(LINK, "d1")));
}

fn attachable(chain: &MockChain) -> (Block, ::program::BlobId) {
    let chunk = chain.put_blob(files::CHUNK, PICTURE.to_vec()).unwrap();
    let object = chain.put_blob("file", abi::encode(&chunk)).unwrap();
    let path = "/chat/general/b1/photo.png";
    let files_rows = chain.host(files::PROGRAM);
    for (key, row) in [(abi::encode(&path), object), (abi::encode(&object), chunk)] {
        files_rows.borrow_mut().state.insert(key, abi::encode(&row));
    }
    let block = Block::Attachment(Attachment {
        path: path.into(),
        snapshot: [0x44; 32],
        name: "photo.png".into(),
        size: PICTURE.len() as u64,
        content_type: "image/png".into(),
    });
    (block, chunk)
}

fn offered(chain: &MockChain) -> Vec<::program::BlobId> {
    let asked = role::Query::Offers {
        link: LINK,
        port: messaging_role(),
        after: None,
        limit: None,
    };
    let role::Reply::Offers { offers, .. } = chain.query(crosspond::PROGRAM, &asked).unwrap()
    else {
        panic!("Offers answers offers");
    };
    offers.into_iter().map(|(blob, _)| blob).collect()
}

#[test]
fn a_file_is_offered_to_a_link_while_a_message_sent_there_attaches_it() {
    let chain = chain();
    let (block, chunk) = attachable(&chain);
    for id in ["b1", "b2", "b3"] {
        write(&chain, BO, &posted("general", id, vec![block.clone()])).unwrap();
        assert_eq!(offered(&chain), [chunk]);
    }
    let delete = conversations::Op::Delete {
        resource: room("general"),
        seq: by_id(&chain, "b1").seq,
    };
    write(&chain, BO, &delete).unwrap();
    assert_eq!(offered(&chain), [chunk], "two more messages attach it");
    let edit = conversations::Op::Edit {
        resource: room("general"),
        seq: by_id(&chain, "b2").seq,
        blocks: vec![Block::paragraph("no picture any more")],
        base_rev: None,
    };
    write(&chain, BO, &edit).unwrap();
    assert_eq!(offered(&chain), [chunk], "one more message attaches it");
    let unlink = Op::Link {
        channel_id: "general".into(),
        peer: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &unlink).unwrap();
    assert!(offered(&chain).is_empty());
    let kept = |table: &str| {
        let state = chain.host(crate::PROGRAM).borrow();
        let ours = |key: &&Vec<u8>| key.starts_with(table.as_bytes());
        state.state.keys().filter(ours).count()
    };
    assert_eq!(["offered/", "offering/"].map(kept), [0, 0]);
}

#[test]
fn a_post_with_a_file_names_the_files_chunks() {
    let chain = chain();
    let (block, chunk) = attachable(&chain);
    let path = "/chat/general/b1/photo.png";
    write(&chain, BO, &posted("general", "b1", vec![block])).unwrap();
    let posts: Vec<Wire> = outbound(&chain).iter().map(sent).collect();
    let [Wire::Post { room, files, .. }] = posts.as_slice() else {
        panic!("one post is one packet, not {posts:?}");
    };
    assert_eq!(room, "lobby");
    let ::program::BlobId::Sha256(sha256) = chunk else {
        panic!("a chunk is named by its sha256");
    };
    let len = PICTURE.len() as u64;
    assert_eq!(files[0].chunks, [Chunk { sha256, len }]);
    assert_eq!(files[0].path, path);
}

#[test]
fn a_linked_channel_names_only_the_users_of_the_network_it_is_linked_to() {
    let chain = chain();
    let nameable = |channel: &str| {
        let asked = Query::Nameable {
            kind: crate::discussed::ROOM.into(),
            id: channel.into(),
            accounts: vec![1, CHIEF, STRANGER],
        };
        match chain.query(crate::PROGRAM, &asked).unwrap() {
            Reply::Nameable(accounts) => accounts,
            other => panic!("Nameable answers accounts, not {other:?}"),
        }
    };
    assert_eq!(nameable("general"), vec![1, CHIEF]);
    assert_eq!(nameable("quiet"), vec![1]);
}
