//! A channel linked to its peer on another network, on a `MockChain` beside crosspond, access
//! and attribution: what an account here writes there is one packet, what arrives from the peer
//! is sent nowhere, and the peer's post reaches whoever listens here.
use ::program::{AccountNumber, Error, MockChain, MockHost, NetworkId, Origin, Roles, code};
use attribution::{Actor, Attribution, PageRequest as Paged, Reason};
use crosspond_contract::{self as role, LinkId, Packet};
use identity_contract::mock::Profiles as _;
use identity_contract::{FOREIGN, Kind, Profile};

use crate::{
    Block, Mark, MsgRow, Op, Peer, PeerMessage, PeerWrite, PostPolicy, Principal, Query, Reply,
    copy_id,
};

pub(super) const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
const HERE: NetworkId = [0x11; 32];
const THERE: NetworkId = [0x22; 32];
pub(super) const LINK: LinkId = 1;
const THERE_LINK: LinkId = 7;
const ELSEWHERE: LinkId = 2;
pub(super) const CHIEF: AccountNumber = FOREIGN | 1;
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
        ])
        .collect()
}

pub(super) fn chain() -> MockChain {
    let mut chain = MockChain::founded(roles());
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<crosspond::Crosspond>(crosspond::PROGRAM);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<Attribution>(attribution::PROGRAM);
    chain.register(crosspond::PROGRAM, 900);
    chain.register(crate::PROGRAM, 901);
    chain.register(attribution::PROGRAM, 902);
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
    chain.init(crosspond::PROGRAM, &HERE).unwrap();
    let open = role::Op::Open {
        network: THERE,
        name: "there".into(),
        epoch_length: 4,
        epoch: 0,
        kind: role::CertificateKind::Ed25519SimplexFinalize,
        validators: vec![vec![1; 32]],
        peer: Some(THERE_LINK),
    };
    let validators = MockHost::role(abi::role::VALIDATORS);
    let opened = chain
        .submit(Origin::Program(validators), crosspond::PROGRAM, &open)
        .unwrap();
    assert_eq!(abi::decode::<LinkId>(&opened).unwrap(), LINK);
    for id in ["general", "quiet"] {
        let create = Op::CreateChannel {
            channel_id: id.into(),
            name: id.into(),
            post_policy: PostPolicy::Open,
        };
        chain.submit(signed(ADA), crate::PROGRAM, &create).unwrap();
    }
    chain
        .submit(signed(ADA), crate::PROGRAM, &link("general", LINK))
        .unwrap();
    chain
}

pub(super) fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

pub(super) fn afar(chain: &MockChain, account: AccountNumber, op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit_acting(crosspond::PROGRAM, account, crate::PROGRAM, op)
}

pub(super) fn code_of(result: Result<Vec<u8>, Error>) -> String {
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

pub(super) fn post(channel: &str, id: &str, text: &str, thread: Option<u64>) -> Op {
    Op::PostMessage {
        channel_id: channel.into(),
        message_id: id.into(),
        blocks: crate::parse_message(text),
        thread,
    }
}

fn from_peer(write: PeerWrite) -> Op {
    Op::FromPeer {
        channel_id: "general".into(),
        write,
    }
}

pub(super) fn peer_post(id: &str, text: &str, thread: Option<PeerMessage>) -> Op {
    from_peer(PeerWrite::Post {
        message_id: id.into(),
        blocks: crate::parse_message(text),
        thread,
    })
}

fn outbound(chain: &MockChain) -> Vec<Packet> {
    let asked = role::Query::Outbound { to: LINK, after: 0 };
    let role::Reply::Outbound(packets) = chain.query(crosspond::PROGRAM, &asked).unwrap() else {
        panic!("Outbound answers packets");
    };
    packets
}

fn sent(packet: &Packet) -> (String, PeerWrite) {
    assert_eq!(
        (packet.via.as_deref(), packet.port.as_str()),
        (Some(crate::ROLE), crate::ROLE)
    );
    let Op::FromPeer { channel_id, write } = abi::decode(&packet.op).unwrap() else {
        panic!("a linked channel sends FromPeer");
    };
    (channel_id, write)
}

pub(super) fn by_id(chain: &MockChain, id: &str) -> MsgRow {
    let asked = Query::MessageById {
        message_id: id.into(),
    };
    let Reply::Message(Some(row)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("chat holds no message {id}");
    };
    row
}

fn react(seq: u64) -> Op {
    Op::AddReaction {
        channel_id: "general".into(),
        seq,
        emoji: "👍".into(),
    }
}

#[test]
fn a_local_post_in_a_linked_channel_sends_one_packet_and_a_foreign_post_sends_none() {
    let chain = chain();
    let hi = post("general", "a1", "hi @bo and @18@there", None);
    chain.submit(signed(ADA), crate::PROGRAM, &hi).unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one post sends one packet, not {}", packets.len());
    };
    assert_eq!((packet.from, packet.name.as_str()), (1, "Ada"));
    let (channel, write) = sent(packet);
    assert_eq!(channel, "lobby");
    let PeerWrite::Post {
        message_id,
        blocks,
        thread: None,
    } = write
    else {
        panic!("a root post is sent as a post");
    };
    assert_eq!(message_id, "a1");
    let [Block::Paragraph(spans)] = blocks.as_slice() else {
        panic!("one paragraph");
    };
    let mentioned: Vec<(String, Vec<Mark>)> = (spans.iter())
        .filter(|span| !span.marks.is_empty())
        .map(|span| (span.text.clone(), span.marks.clone()))
        .collect();
    let bo_there = Principal::Account(FOREIGN | 2);
    assert_eq!(
        mentioned,
        [
            ("@2@net".to_owned(), vec![Mark::Mention(bo_there)]),
            (
                "<@18>".to_owned(),
                vec![Mark::Mention(Principal::Account(18))]
            ),
        ]
    );

    afar(&chain, CHIEF, &peer_post("b1", "from the lobby", None)).unwrap();
    let liked = from_peer(PeerWrite::React {
        message: PeerMessage::Here("a1".into()),
        emoji: "👍".into(),
        on: true,
    });
    afar(&chain, CHIEF, &liked).unwrap();
    assert_eq!(
        outbound(&chain).len(),
        1,
        "what came from there is not sent on"
    );

    let elsewhere = post("quiet", "q1", "an unlinked room", None);
    chain
        .submit(signed(BO), crate::PROGRAM, &elsewhere)
        .unwrap();
    assert_eq!(outbound(&chain).len(), 1);
}

#[test]
fn a_mention_of_an_account_there_arrives_as_the_account_issued_it_here_or_as_text() {
    let chain = chain();
    let named = |number: u64, text: &str| crate::Span {
        text: text.into(),
        marks: vec![Mark::Mention(Principal::Account(number))],
    };
    let write = PeerWrite::Post {
        message_id: "b1".into(),
        blocks: vec![Block::Paragraph(vec![
            named(FOREIGN | 19, "@19@there"),
            named(FOREIGN | 404, "@404@there"),
            named(2, "<@2>"),
        ])],
        thread: None,
    };
    afar(&chain, CHIEF, &from_peer(write)).unwrap();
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
    chain
        .submit(
            signed(ADA),
            crate::PROGRAM,
            &post("general", "a1", "mine", None),
        )
        .unwrap();
    afar(&chain, CHIEF, &peer_post("b1", "theirs", None)).unwrap();
    let theirs = by_id(&chain, &copy_id(LINK, "b1")).seq;
    let edit = Op::EditMessage {
        channel_id: "general".into(),
        seq: 1,
        blocks: crate::parse_message("mine, edited"),
        base_rev: Some(0),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &edit).unwrap();
    chain
        .submit(signed(BO), crate::PROGRAM, &react(theirs))
        .unwrap();
    let reply = post("general", "a2", "a reply", Some(theirs));
    chain.submit(signed(BO), crate::PROGRAM, &reply).unwrap();
    let delete = Op::DeleteMessage {
        channel_id: "general".into(),
        seq: 1,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &delete).unwrap();
    let writes: Vec<PeerWrite> = (outbound(&chain).iter())
        .map(|packet| sent(packet).1)
        .collect();
    let there = |id: &str| PeerMessage::There(id.into());
    let here = |id: &str| PeerMessage::Here(id.into());
    assert_eq!(
        writes,
        [
            PeerWrite::Post {
                message_id: "a1".into(),
                blocks: crate::parse_message("mine"),
                thread: None,
            },
            PeerWrite::Edit {
                message: there("a1"),
                blocks: crate::parse_message("mine, edited"),
                base_rev: Some(0),
            },
            PeerWrite::React {
                message: here("b1"),
                emoji: "👍".into(),
                on: true,
            },
            PeerWrite::Post {
                message_id: "a2".into(),
                blocks: crate::parse_message("a reply"),
                thread: Some(here("b1")),
            },
            PeerWrite::Delete {
                message: there("a1")
            },
        ]
    );
}

#[test]
fn a_write_from_the_peer_runs_as_its_author_on_the_message_it_names() {
    let chain = chain();
    chain
        .submit(
            signed(ADA),
            crate::PROGRAM,
            &post("general", "a1", "here first", None),
        )
        .unwrap();
    afar(&chain, CHIEF, &peer_post("b1", "there first", None)).unwrap();
    let copy = by_id(&chain, &copy_id(LINK, "b1"));
    assert_eq!(copy.author, Principal::Account(CHIEF));
    let reply = peer_post("b2", "a reply there", Some(PeerMessage::There("b1".into())));
    afar(&chain, DEV, &reply).unwrap();
    assert_eq!(by_id(&chain, &copy_id(LINK, "b2")).thread, Some(copy.seq));
    let on_ours = from_peer(PeerWrite::React {
        message: PeerMessage::Here("a1".into()),
        emoji: "🎉".into(),
        on: true,
    });
    afar(&chain, DEV, &on_ours).unwrap();
    assert_eq!(by_id(&chain, "a1").reactions[0].emoji, "🎉");
    let edit = |text: &str| {
        from_peer(PeerWrite::Edit {
            message: PeerMessage::There("b1".into()),
            blocks: crate::parse_message(text),
            base_rev: None,
        })
    };
    let not_theirs = afar(&chain, DEV, &edit("taken"));
    assert_eq!(code_of(not_theirs), code::UNAUTHORIZED);
    afar(&chain, CHIEF, &edit("there first, edited")).unwrap();
    assert_eq!(by_id(&chain, &copy.message_id).text, "there first, edited");
    let missing = peer_post("b3", "under nothing", Some(PeerMessage::There("b9".into())));
    let missing = afar(&chain, CHIEF, &missing);
    assert_eq!(code_of(missing), code::NOT_FOUND);
    let local = chain.submit(signed(BO), crate::PROGRAM, &peer_post("b4", "forged", None));
    assert_eq!(code_of(local), code::UNAUTHORIZED);
    let named_by_hand = post("general", &copy_id(LINK, "b5"), "squatting", None);
    let named_by_hand = chain.submit(signed(BO), crate::PROGRAM, &named_by_hand);
    assert_eq!(code_of(named_by_hand), code::UNAUTHORIZED);
    let by_another_program = chain.submit_acting(
        attribution::PROGRAM,
        CHIEF,
        crate::PROGRAM,
        &peer_post("b6", "not crosspond", None),
    );
    assert_eq!(code_of(by_another_program), code::UNAUTHORIZED);
    let delete = from_peer(PeerWrite::Delete {
        message: PeerMessage::There("b1".into()),
    });
    afar(&chain, CHIEF, &delete).unwrap();
    assert!(by_id(&chain, &copy.message_id).deleted);
}

#[test]
fn a_post_from_the_peer_reaches_whoever_listens_to_the_channel_here() {
    let chain = chain();
    let listen = Op::Listen {
        channel_id: "general".into(),
        listening: true,
    };
    chain.submit(signed(BO), crate::PROGRAM, &listen).unwrap();
    afar(&chain, CHIEF, &peer_post("b1", "anyone here?", None)).unwrap();
    let asked = attribution::Query::ChangesTo {
        recipient: 2,
        page: Paged::default(),
    };
    let attribution::Reply::Changes(page) = chain.query(attribution::PROGRAM, &asked).unwrap()
    else {
        panic!("ChangesTo answers changes");
    };
    let heard: Vec<(String, Reason, Actor)> = (page.items.into_iter())
        .map(|change| (change.source.object.id, change.reason, change.actor))
        .collect();
    assert_eq!(
        heard,
        [(
            copy_id(LINK, "b1"),
            Reason::Defined(crate::attributed::LISTEN.into()),
            Actor::Account(CHIEF),
        )]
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
    let refused = chain.submit(
        signed(ADA),
        crate::PROGRAM,
        &post("general", "a1", "hi", None),
    );
    assert_eq!(code_of(refused), code::WRONG_STATE);
    let unlink = Op::Link {
        channel_id: "general".into(),
        peer: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &unlink).unwrap();
    assert_eq!(peer("general"), None);
    chain
        .submit(
            signed(ADA),
            crate::PROGRAM,
            &post("general", "a1", "hi", None),
        )
        .unwrap();
}

#[test]
fn a_write_from_another_network_lands_only_in_a_channel_linked_to_that_network() {
    let chain = chain();
    let into = |channel: &str, write: PeerWrite| Op::FromPeer {
        channel_id: channel.into(),
        write,
    };
    let post = |id: &str| PeerWrite::Post {
        message_id: id.into(),
        blocks: crate::parse_message("hello from there"),
        thread: None,
    };
    let notify = PeerWrite::Notify {
        message_id: "n1".into(),
        thread: None,
        notice: crate::Notice {
            kind: "pod".into(),
            group: "builds-1".into(),
            subject: "pod builds-1".into(),
            link: None,
            status: crate::message::Status::Failed,
            detail: "exit code 1".into(),
            concerns: Vec::new(),
        },
    };
    let unlinked = afar(&chain, CHIEF, &into("quiet", post("q1")));
    assert_eq!(code_of(unlinked), code::UNAUTHORIZED);
    let notice = afar(&chain, CHIEF, &into("quiet", notify.clone()));
    assert_eq!(code_of(notice), code::UNAUTHORIZED);
    let other = afar(&chain, STRANGER, &into("general", post("g1")));
    assert_eq!(code_of(other), code::UNAUTHORIZED);
    let asked = |id: String| Query::MessageById { message_id: id };
    for id in [
        copy_id(LINK, "q1"),
        copy_id(LINK, "n1"),
        copy_id(ELSEWHERE, "g1"),
    ] {
        let held: Reply = chain.query(crate::PROGRAM, &asked(id.clone())).unwrap();
        assert_eq!(held, Reply::Message(None), "{id} was stored");
    }
    afar(&chain, CHIEF, &into("general", post("g2"))).unwrap();
    let unlink = Op::Link {
        channel_id: "general".into(),
        peer: None,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &unlink).unwrap();
    let after = afar(&chain, CHIEF, &into("general", post("g3")));
    assert_eq!(code_of(after), code::UNAUTHORIZED);
    let edit = PeerWrite::Edit {
        message: PeerMessage::There("g2".into()),
        blocks: crate::parse_message("changed after the unlink"),
        base_rev: None,
    };
    let edited = afar(&chain, CHIEF, &into("general", edit));
    assert_eq!(code_of(edited), code::UNAUTHORIZED);
    assert_eq!(by_id(&chain, &copy_id(LINK, "g2")).text, "hello from there");
}

fn foreign_dm(counterpart: AccountNumber) -> Op {
    Op::CreateForeignDm {
        counterpart,
        name: "chief".into(),
    }
}

fn from_afar(room: &str, id: &str, text: &str) -> Op {
    Op::FromPeer {
        channel_id: room.into(),
        write: PeerWrite::Post {
            message_id: id.into(),
            blocks: crate::parse_message(text),
            thread: None,
        },
    }
}

#[test]
fn a_direct_room_with_a_user_of_another_network_carries_each_side_to_the_other() {
    let chain = chain();
    chain
        .submit(signed(ADA), crate::PROGRAM, &foreign_dm(CHIEF))
        .unwrap();
    let room = crate::foreign_dm_channel_id(1, 18, LINK);
    assert_eq!(crate::foreign_dm_peers(&room), Some((1, LINK, 18)));
    assert_eq!(crate::dm_peers(&room), None);
    assert!(crate::is_direct(&room));
    let local = chain.submit(signed(ADA), crate::PROGRAM, &foreign_dm(2));
    assert_eq!(code_of(local), code::INVALID_INPUT);
    chain
        .submit(
            signed(ADA),
            crate::PROGRAM,
            &post(&room, "d1", "hello there", None),
        )
        .unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one post sends one packet, not {}", packets.len());
    };
    let (channel, write) = sent(packet);
    assert_eq!(channel, crate::foreign_dm_channel_id(18, 1, THERE_LINK));
    assert!(matches!(write, PeerWrite::Post { thread: None, .. }));

    let by_bo = chain.submit(
        signed(BO),
        crate::PROGRAM,
        &post(&room, "b1", "me too", None),
    );
    assert_eq!(code_of(by_bo), code::UNAUTHORIZED);
    let linked = chain.submit(signed(ADA), crate::PROGRAM, &link(&room, LINK));
    assert_eq!(code_of(linked), code::UNAUTHORIZED);
    let from_dev = afar(&chain, DEV, &from_afar(&room, "c0", "hi"));
    assert_eq!(code_of(from_dev), code::UNAUTHORIZED);

    let back = from_afar(&room, "c1", "hi Ada");
    afar(&chain, CHIEF, &back).unwrap();
    assert_eq!(by_id(&chain, &copy_id(LINK, "c1")).channel_id, room);
    assert_eq!(
        outbound(&chain).len(),
        1,
        "what came from there is not sent on"
    );
}

#[test]
fn the_first_write_from_another_network_opens_the_direct_room_here() {
    let chain = chain();
    let room = crate::foreign_dm_channel_id(2, 18, LINK);
    let first = from_afar(&room, "c1", "hi Bo");
    afar(&chain, CHIEF, &first).unwrap();
    let row = by_id(&chain, &copy_id(LINK, "c1"));
    assert_eq!(
        (row.channel_id.as_str(), &row.author),
        (room.as_str(), &Principal::Account(CHIEF))
    );
    let asked = Query::Channel {
        channel_id: room.clone(),
    };
    let Reply::Channel(Some(opened)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("the direct room is open");
    };
    assert_eq!(opened.channel.name, "chief@there");
    chain
        .submit(
            signed(BO),
            crate::PROGRAM,
            &post(&room, "b1", "hi chief", None),
        )
        .unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one post sends one packet, not {}", packets.len());
    };
    let (channel, _) = sent(packet);
    assert_eq!(channel, crate::foreign_dm_channel_id(18, 2, THERE_LINK));
    let by_ada = chain.submit(signed(ADA), crate::PROGRAM, &post(&room, "a1", "hi", None));
    assert_eq!(code_of(by_ada), code::UNAUTHORIZED);

    let padded = format!("dm-02-18@{LINK}");
    assert_eq!(crate::foreign_dm_peers(&padded), None);
    let second = afar(&chain, CHIEF, &from_afar(&padded, "c3", "hi"));
    assert_eq!(code_of(second), code::UNAUTHORIZED);

    let nobody = crate::foreign_dm_channel_id(404, 18, LINK);
    let refused = afar(&chain, CHIEF, &from_afar(&nobody, "c2", "hi"));
    assert_eq!(code_of(refused), code::INVALID_INPUT);
}

fn deliveries(chain: &MockChain, ids: &[&str]) -> Vec<(String, crate::PeerDelivery)> {
    let asked = Query::Deliveries {
        channel_id: "general".into(),
        message_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::Deliveries(told) => told,
        other => panic!("Deliveries answered {other:?}"),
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

#[test]
fn a_post_sent_to_the_peer_is_owed_until_crosspond_tells_of_its_ack() {
    let chain = chain();
    chain
        .submit(
            signed(ADA),
            crate::PROGRAM,
            &post("general", "hi-1", "hi", None),
        )
        .unwrap();
    chain
        .submit(
            signed(ADA),
            crate::PROGRAM,
            &post("general", "hi-2", "again", None),
        )
        .unwrap();
    assert_eq!(outbound(&chain).len(), 2);
    assert_eq!(
        deliveries(&chain, &["hi-1", "hi-2", "never"]),
        [
            ("hi-1".to_owned(), crate::PeerDelivery::Owed),
            ("hi-2".to_owned(), crate::PeerDelivery::Owed),
        ]
    );
    let delivered = told_back(&chain, 1, Ok(Vec::new()));
    assert_eq!(
        code_of(chain.submit(signed(ADA), crate::PROGRAM, &delivered)),
        code::UNAUTHORIZED
    );
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain
        .submit(crosspond.clone(), crate::PROGRAM, &delivered)
        .unwrap();
    let refusal = abi::Refusal::new(code::UNAUTHORIZED, "no port");
    let refused = told_back(&chain, 2, Err(refusal.clone()));
    chain.submit(crosspond, crate::PROGRAM, &refused).unwrap();
    assert_eq!(
        deliveries(&chain, &["hi-1", "hi-2"]),
        [
            ("hi-1".to_owned(), crate::PeerDelivery::Delivered),
            ("hi-2".to_owned(), crate::PeerDelivery::Refused(refusal)),
        ]
    );
}

fn welcome(link: LinkId) -> Op {
    let greeting = crate::parse_message("Hello from duckpond.");
    abi::decode(&[crate::pond_welcome(greeting), abi::encode(&link)].concat()).unwrap()
}

fn pond_post(id: &str, text: &str) -> Op {
    Op::FromPeer {
        channel_id: crate::pond_channel_id(LINK),
        write: PeerWrite::Post {
            message_id: id.into(),
            blocks: crate::parse_message(text),
            thread: None,
        },
    }
}

#[test]
fn crossponds_welcome_opens_the_links_pond_room_once_and_sends_its_greeting_to_the_peer() {
    let chain = chain();
    let pond = crate::pond_channel_id(LINK);
    let by_ada = chain.submit(signed(ADA), crate::PROGRAM, &welcome(LINK));
    assert_eq!(code_of(by_ada), code::UNAUTHORIZED);
    let crosspond = Origin::Program(crosspond::PROGRAM.into());
    chain
        .submit(crosspond.clone(), crate::PROGRAM, &welcome(LINK))
        .unwrap();
    let asked = Query::Channel {
        channel_id: pond.clone(),
    };
    let Reply::Channel(Some(opened)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("the pond room is open");
    };
    assert_eq!(opened.channel.name, "pond/there");
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("the greeting sends one packet, not {}", packets.len());
    };
    let (channel, write) = sent(packet);
    assert_eq!(channel, crate::pond_channel_id(THERE_LINK));
    assert!(matches!(write, PeerWrite::Post { .. }), "{write:?}");
    chain
        .submit(crosspond, crate::PROGRAM, &welcome(LINK))
        .unwrap();
    assert_eq!(outbound(&chain).len(), 1);
}

#[test]
fn the_first_write_from_a_link_opens_its_pond_room_here_and_no_other_link_writes_there() {
    let chain = chain();
    let pond = crate::pond_channel_id(LINK);
    afar(&chain, CHIEF, &pond_post("w1", "Hello from duckpond.")).unwrap();
    let row = by_id(&chain, &copy_id(LINK, "w1"));
    assert_eq!(row.channel_id, pond);
    chain
        .submit(
            signed(ADA),
            crate::PROGRAM,
            &post(&pond, "a1", "thanks", None),
        )
        .unwrap();
    let packets = outbound(&chain);
    let [packet] = packets.as_slice() else {
        panic!("one reply sends one packet, not {}", packets.len());
    };
    assert_eq!(sent(packet).0, crate::pond_channel_id(THERE_LINK));
    let elsewhere = afar(&chain, STRANGER, &pond_post("s1", "hi"));
    assert_eq!(code_of(elsewhere), code::UNAUTHORIZED);
    assert_eq!(crate::pond_link("pond@01"), None);
}
