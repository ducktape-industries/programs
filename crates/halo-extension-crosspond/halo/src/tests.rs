use abi::prove::Found;
use crosspond_contract::{
    CertificateKind, Header, Link, LinkId, Op, Packet, Proven, Relay, StateProof, max_packet,
};

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use abi::prove::{Change, Changes};
use abi::role::halo::KeptPeer;
use program::Error;

use crate::relay::{
    Trusting, carried, carry, catch_up, delivered, fitted, kept, rotated, undialable,
};
use crate::served::landable;
use crate::wire::{Ask, Frames, Meta, Paired, Told, framed};

mod discovery;

const HOME: LinkId = 1;
const FAR: LinkId = 5;

fn packet(seq: u64, op: Vec<u8>) -> Packet {
    Packet {
        source: HOME,
        destination: FAR,
        seq,
        from: 21,
        name: "tech".to_owned(),
        via: None,
        port: "chat".to_owned(),
        op,
        sent: 1,
        deadline: None,
    }
}

fn proof(location: u64) -> StateProof {
    StateProof {
        location,
        proof: vec![7; 8],
    }
}

fn written(location: u64) -> Found {
    Found::Written {
        value: Vec::new(),
        proof: proof(location),
    }
}

fn header() -> Header {
    Header {
        kind: CertificateKind::Ed25519SimplexFinalize,
        block: vec![3; 4],
        certificate: Vec::new(),
        roots: Vec::new(),
        roots_proof: Vec::new(),
        validators: Vec::new(),
        validators_proof: proof(0),
    }
}

fn link(header: Option<u64>) -> Link {
    Link {
        network: [2; 32],
        peer: Some(HOME),
        name: "far".to_owned(),
        epoch_length: 100,
        trusted: 0,
        header,
        next_in: 0,
        next_out: 0,
        refused: None,
        closed: false,
        validators: Vec::new(),
    }
}

fn deliver(packets: Vec<Proven>) -> Op {
    Op::DeliverProven {
        link: FAR,
        height: 9,
        header: None,
        low: None,
        packets,
    }
}

#[test]
fn frames_read_back_whole_across_any_split_and_wait_for_the_rest() {
    let asks = [
        Ask::Link,
        Ask::Outbound,
        Ask::Land(Box::new(deliver(Vec::new()))),
        Ask::Opened { after: None },
        Ask::Deliveries {
            theirs: Box::new(link(Some(4))),
        },
        Ask::Acks {
            theirs: Box::new(link(None)),
            still: vec![2, 3],
        },
        Ask::Changes { after: Some(3) },
        Ask::Meeting { known: Some(2) },
    ];
    let bytes: Vec<u8> = asks.iter().flat_map(framed).collect();
    let mut frames = Frames::default();
    let mut read = Vec::new();
    for piece in bytes.chunks(3) {
        frames.push(piece);
        while let Some(ask) = frames.next::<Ask>().unwrap() {
            read.push(ask);
        }
    }
    assert_eq!(read, asks);
    frames.push(&framed(&Told::Outbound(vec![4]))[..5]);
    assert_eq!(frames.next::<Told>().unwrap(), None);
    let mut frames = Frames::default();
    for told in [
        Told::Meeting(None),
        Told::Due(None),
        Told::Due(Some(Box::new(deliver(Vec::new())))),
        Told::Changes(Changes {
            changes: vec![change(4, &[1, 2])],
            next: Some(4),
        }),
    ] {
        frames.push(&framed(&told));
        assert_eq!(frames.next::<Told>().unwrap(), Some(told));
    }
}

fn relay(key: u8, at: &str) -> Relay {
    Relay {
        key: vec![key; 32],
        at: at.to_owned(),
    }
}

#[test]
fn a_relay_is_kept_at_its_address_or_none_and_a_network_with_no_address_fetches() {
    let relays = [relay(1, ""), relay(2, "192.0.2.7:9126")];
    let peers: Vec<KeptPeer> = relays.iter().map(kept).collect();
    let addressed = KeptPeer {
        key: vec![2; 32],
        at: Some("192.0.2.7:9126".to_owned()),
    };
    let punched = KeptPeer {
        key: vec![1; 32],
        at: None,
    };
    assert_eq!(peers, [punched, addressed]);
    assert!(!undialable(&relays));
    assert!(undialable(&[relay(1, "")]));
    assert!(undialable(&[]));
}

#[test]
fn a_streams_meta_names_a_link_or_a_pairing_and_an_opened_row_reads_back() {
    for meta in [
        Meta::Link(FAR),
        Meta::Pairing {
            network: [2; 32],
            peer: HOME,
        },
    ] {
        assert_eq!(abi::decode::<Meta>(&abi::encode(&meta)).unwrap(), meta);
    }
    let paired = Told::Opened {
        paired: vec![Paired {
            link: FAR,
            header: header(),
            proof: proof(3),
        }],
        next: Some([9; 32]),
    };
    let mut frames = Frames::default();
    frames.push(&framed(&paired));
    assert_eq!(frames.next::<Told>().unwrap(), Some(paired));
}

#[test]
fn a_frame_longer_than_a_block_is_refused_before_its_body_arrives() {
    let mut frames = Frames::default();
    frames.push(&u32::MAX.to_be_bytes());
    assert!(frames.next::<Ask>().is_err());
}

#[test]
fn a_relay_lands_only_its_own_links_headers_deliveries_and_acks() {
    let delivered = deliver(Vec::new());
    assert!(landable(&delivered, FAR));
    assert!(!landable(&delivered, HOME));
    let headed = Op::Header {
        link: FAR,
        header: header(),
    };
    assert!(landable(&headed, FAR));
    let send = Op::Send {
        to: FAR,
        port: "chat".to_owned(),
        op: Vec::new(),
        deadline: None,
    };
    assert!(!landable(&send, FAR));
    let relays = Op::Relays {
        link: FAR,
        relays: Vec::new(),
    };
    assert!(!landable(&relays, FAR));
    let confirm = Op::Confirm {
        link: FAR,
        peer: HOME,
        header: header(),
        opened: proof(1),
    };
    assert!(!landable(&confirm, FAR));
    let heard = Op::Heard {
        link: FAR,
        role: "crosspond/release".to_owned(),
        versions: vec![[1; 32]],
        height: 9,
        header: None,
        proof: proof(1),
    };
    assert!(landable(&heard, FAR));
    assert!(!landable(&heard, HOME));
    let said = Op::Said {
        link: FAR,
        role: "crosspond/release".to_owned(),
        versions: vec![[1; 32]],
    };
    assert!(!landable(&said, FAR));
}

#[test]
fn a_link_is_told_a_role_once_its_chain_took_the_telling_or_refused_it_as_settled() {
    use crate::carried::told;
    assert!(told(program::code::WRONG_STATE));
    assert!(told(program::code::STALE));
    assert!(!told(program::code::INVALID_INPUT));
    assert!(!told(program::code::NOT_YET));
}

#[test]
fn only_the_packets_proven_in_order_are_carried() {
    let packets = (1..5).map(|seq| packet(seq, Vec::new())).collect();
    let found = vec![written(10), written(11), Found::Absent, written(13)];
    let proven = delivered(packets, found);
    let seqs: Vec<u64> = proven.iter().map(|proven| proven.packet.seq).collect();
    assert_eq!(seqs, [1, 2]);
    assert_eq!(proven[1].proof, proof(11));
}

#[test]
fn the_header_goes_along_only_when_the_far_end_holds_an_older_one() {
    assert!(carried(&link(None), 9, header()).is_some());
    assert!(carried(&link(Some(8)), 9, header()).is_some());
    assert!(carried(&link(Some(9)), 9, header()).is_none());
}

#[test]
fn a_delivery_is_cut_to_what_one_frame_to_the_far_network_carries() {
    let most = max_packet("far");
    let proven: Vec<Proven> = (1..6)
        .map(|seq| Proven {
            packet: packet(seq, vec![0; most / 3]),
            proof: proof(seq),
        })
        .collect();
    let Op::DeliverProven { packets, .. } = fitted("far", proven, deliver).unwrap() else {
        panic!("fitted built another op");
    };
    assert_eq!(packets.len(), 2);
    let whole = vec![Proven {
        packet: packet(1, vec![0; most]),
        proof: proof(1),
    }];
    assert!(fitted("far", whole, deliver).is_err());
}

fn seats(keys: &[u8]) -> Vec<Vec<u8>> {
    keys.iter().map(|key| vec![*key; 32]).collect()
}

fn change(epoch: u64, keys: &[u8]) -> Change {
    Change {
        epoch,
        header: Header {
            validators: seats(keys),
            ..header()
        },
    }
}

fn trusting(epoch: u64, keys: &[u8]) -> Trusting {
    Trusting {
        epoch,
        validators: seats(keys),
    }
}

fn under(keys: &[u8]) -> Op {
    Op::DeliverProven {
        link: FAR,
        height: 9,
        header: Some(change(0, keys).header),
        low: None,
        packets: Vec::new(),
    }
}

fn ready<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("a catch-up over answers already in hand waited"),
    }
}

#[test]
fn only_a_carried_header_of_another_set_than_the_trusted_one_needs_the_changes_between() {
    let trusted = trusting(3, &[1, 2]);
    assert!(!rotated(&deliver(Vec::new()), &trusted));
    assert!(!rotated(&under(&[2, 1]), &trusted));
    assert!(rotated(&under(&[1, 3]), &trusted));
}

#[test]
fn a_catch_up_lands_each_new_set_in_epoch_order_page_by_page() {
    let mut trusted = trusting(3, &[1, 2]);
    let mut asked = Vec::new();
    let mut landed = Vec::new();
    let page = async |_: &mut (), after: Option<u64>| {
        asked.push(after);
        let changes = match after {
            Some(3) => Changes {
                changes: vec![change(5, &[1, 3]), change(6, &[3, 1])],
                next: Some(6),
            },
            _ => Changes {
                changes: vec![change(9, &[3, 4])],
                next: None,
            },
        };
        Ok::<_, Error>(changes)
    };
    let land = async |_: &mut (), header: Header| {
        landed.push(header.validators);
        Ok::<_, Error>(())
    };
    ready(catch_up(&mut (), &mut trusted, page, land)).unwrap();
    assert_eq!(asked, vec![Some(3), Some(6)]);
    assert_eq!(landed, vec![seats(&[1, 3]), seats(&[3, 4])]);
    assert_eq!(trusted, trusting(9, &[3, 4]));
}

#[test]
fn a_refused_change_stops_the_catch_up_at_the_last_set_it_took() {
    let mut trusted = trusting(3, &[1, 2]);
    let page = async |_: &mut (), _: Option<u64>| {
        Ok::<_, Error>(Changes {
            changes: vec![change(5, &[1, 3]), change(7, &[5, 6])],
            next: None,
        })
    };
    let land = async |_: &mut (), header: Header| match header.validators == seats(&[5, 6]) {
        true => Err(program::wrong_state("no signer of the set before")),
        false => Ok(()),
    };
    assert!(ready(catch_up(&mut (), &mut trusted, page, land)).is_err());
    assert_eq!(trusted, trusting(5, &[1, 3]));
}

#[test]
fn the_changes_between_go_before_the_frames_and_only_for_a_frame_under_another_set() {
    let page = async |landed: &mut Vec<&str>, _: Option<u64>| {
        landed.push("changes");
        Ok::<_, Error>(Changes {
            changes: vec![change(5, &[1, 3])],
            next: None,
        })
    };
    let header = async |landed: &mut Vec<&str>, _: Header| {
        landed.push("header");
        Ok::<_, Error>(())
    };
    let land = async |landed: &mut Vec<&str>, _: Op| {
        landed.push("frame");
        Ok::<_, Error>(())
    };
    let mut trusted = trusting(3, &[1, 2]);
    let mut landed = Vec::new();
    let due = vec![deliver(Vec::new()), under(&[1, 3])];
    let caught = ready(carry(&mut landed, &mut trusted, due, page, header, land)).unwrap();
    assert!(caught.is_ok());
    assert_eq!(landed, ["changes", "header", "frame", "frame"]);
    assert_eq!(trusted, trusting(5, &[1, 3]));
}

#[test]
fn frames_under_a_trusted_set_ask_no_changes() {
    let page = async |landed: &mut Vec<&str>, _: Option<u64>| {
        landed.push("changes");
        Ok::<_, Error>(Changes {
            changes: Vec::new(),
            next: None,
        })
    };
    let header = async |_: &mut Vec<&str>, _: Header| Ok::<_, Error>(());
    let land = async |landed: &mut Vec<&str>, _: Op| {
        landed.push("frame");
        Ok::<_, Error>(())
    };
    let mut trusted = trusting(3, &[1, 2]);
    let mut landed = Vec::new();
    let due = vec![deliver(Vec::new()), under(&[2, 1])];
    let caught = ready(carry(&mut landed, &mut trusted, due, page, header, land)).unwrap();
    assert!(caught.is_ok());
    assert_eq!(landed, ["frame", "frame"]);
}

#[test]
fn frames_still_land_when_the_other_end_answers_no_changes() {
    let page = async |_: &mut Vec<&str>, _: Option<u64>| {
        Err::<Changes, _>(program::wrong_state("the other end answers no Changes"))
    };
    let header = async |landed: &mut Vec<&str>, _: Header| {
        landed.push("header");
        Ok::<_, Error>(())
    };
    let land = async |landed: &mut Vec<&str>, _: Op| {
        landed.push("frame");
        Ok::<_, Error>(())
    };
    let mut trusted = trusting(3, &[1, 2]);
    let mut landed = Vec::new();
    let due = vec![under(&[1, 3]), deliver(Vec::new())];
    let caught = ready(carry(&mut landed, &mut trusted, due, page, header, land)).unwrap();
    assert!(caught.is_err());
    assert_eq!(landed, ["frame", "frame"]);
    assert_eq!(trusted, trusting(3, &[1, 2]));
}

#[test]
fn a_protocol_role_is_respoken_when_its_program_speaks_otherwise() {
    use crate::carried::respoken;
    let one: &[crosspond_contract::Version] = &[[1; 32]];
    let two: &[crosspond_contract::Version] = &[[1; 32], [2; 32]];
    let none: &[crosspond_contract::Version] = &[];
    assert!(!respoken(None, None));
    assert!(respoken(None, Some(one)));
    assert!(!respoken(Some(one), Some(one)));
    assert!(respoken(Some(one), Some(two)));
    assert!(respoken(Some(one), None));
    assert!(!respoken(Some(none), None));
}

#[test]
fn a_blob_is_served_in_parts_each_a_frame_of_at_most_a_block() {
    use crate::carried::part_bytes;
    let part = Told::Part(vec![7; part_bytes()]);
    let whole = framed(&part);
    assert_eq!(whole.len(), 4 + abi::BLOCK_BYTES);
    let mut frames = Frames::default();
    frames.push(&whole);
    assert_eq!(frames.next::<Told>().unwrap(), Some(part));
    let mut past = Frames::default();
    past.push(&framed(&Told::Part(vec![7; part_bytes() + 1])));
    assert!(past.next::<Told>().is_err());
}

struct Speaks;

impl program::Program for Speaks {
    const NAME: &'static str = "speaks";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl program::Awaiting for Speaks {
    async fn execute(ctx: program::Ctx, (): ()) -> Result<(), Error> {
        crate::carried::speaking(&ctx, "crosspond", "crosspond/messaging")
            .await
            .map(drop)
    }
}

#[test]
fn a_placed_relay_asks_a_programs_answer_through_the_query_host_call_not_a_row_read() {
    let host = program::MockHost::default();
    let exec = host.exec(program::MockHost::env("speaks"));
    let step = program::awaiting::start::<Speaks>(exec, &[]);
    assert!(matches!(step, program::awaiting::Step::Parked(_)));
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::QUERY);
    let asked: abi::role::halo::QueryAsk = abi::decode(&calls[0].payload).unwrap();
    assert_eq!(asked.program, "crosspond");
    let speaking = crosspond_contract::Query::Speaking {
        role: "crosspond/messaging".into(),
    };
    assert_eq!(asked.query, abi::encode(&speaking));
}

struct Relays;

impl program::Program for Relays {
    const NAME: &'static str = "relays";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl program::Awaiting for Relays {
    async fn execute(ctx: program::Ctx, (): ()) -> Result<(), Error> {
        crate::relay::alone(&ctx, FAR, &[]).await
    }
}

#[test]
fn a_links_relay_opens_nothing_while_an_earlier_run_still_holds_its_lock() {
    let host = program::MockHost::default();
    let exec = host.exec(program::MockHost::env("relays"));
    let program::awaiting::Step::Parked(parked) = program::awaiting::start::<Relays>(exec, &[])
    else {
        panic!("a relay asks for its link's lock before anything else");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::LOCK);
    let asked: abi::role::halo::LockAsk = abi::decode(&calls[0].payload).unwrap();
    let abi::role::halo::LockAsk::Take { name } = asked else {
        panic!("a relay takes its link's lock");
    };
    assert_eq!(name, b"relay/5".to_vec());
    let busy = Ok(abi::encode(&abi::role::halo::Lock::Busy));
    let env = program::MockHost::env("relays");
    let step = program::awaiting::resume(parked, env, calls[0].ticket, busy);
    assert!(matches!(step, program::awaiting::Step::Done(Ok(()))));
    assert!(host.take_calls().is_empty());
}

struct Serves;

impl program::Program for Serves {
    const NAME: &'static str = "serves";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl program::Awaiting for Serves {
    async fn execute(ctx: program::Ctx, (): ()) -> Result<(), Error> {
        let stream = crate::wire::Stream::new(7);
        crate::served::conversation(&ctx, stream, FAR, &[], Ask::Link).await
    }
}

#[test]
fn a_links_served_conversation_ends_at_once_while_an_earlier_one_holds_its_lock() {
    let host = program::MockHost::default();
    let exec = host.exec(program::MockHost::env("serves"));
    let program::awaiting::Step::Parked(parked) = program::awaiting::start::<Serves>(exec, &[])
    else {
        panic!("a served conversation asks for its link's lock before answering");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::LOCK);
    let asked: abi::role::halo::LockAsk = abi::decode(&calls[0].payload).unwrap();
    let abi::role::halo::LockAsk::Take { name } = asked else {
        panic!("a served conversation takes its link's lock");
    };
    assert_eq!(name, b"served/5".to_vec());
    let busy = Ok(abi::encode(&abi::role::halo::Lock::Busy));
    let env = program::MockHost::env("serves");
    let step = program::awaiting::resume(parked, env, calls[0].ticket, busy);
    let program::awaiting::Step::Parked(parked) = step else {
        panic!("a busy conversation finishes its stream");
    };
    let calls = host.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, abi::role::halo::LANE);
    let asked: abi::role::halo::LaneAsk = abi::decode(&calls[0].payload).unwrap();
    assert!(matches!(
        asked,
        abi::role::halo::LaneAsk::Finish { stream: 7 }
    ));
    let env = program::MockHost::env("serves");
    let step = program::awaiting::resume(parked, env, calls[0].ticket, Ok(Vec::new()));
    assert!(matches!(step, program::awaiting::Step::Done(Ok(()))));
    assert!(host.take_calls().is_empty());
}
