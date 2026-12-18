use abi::prove::Found;
use crosspond_contract::{
    CertificateKind, Header, Link, LinkId, Op, Packet, Proven, Relay, StateProof, max_packet,
};

use crate::relay::{carried, delivered, dialable, fitted, undialable};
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
        Told::Due(None),
        Told::Due(Some(Box::new(deliver(Vec::new())))),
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
fn a_relay_with_no_address_is_never_dialed_and_a_network_with_none_fetches() {
    let relays = [relay(1, ""), relay(2, "192.0.2.7:9126"), relay(3, "")];
    let dialed: Vec<&[u8]> = dialable(&relays)
        .into_iter()
        .map(|r| r.key.as_slice())
        .collect();
    assert_eq!(dialed, [[2u8; 32].as_slice()]);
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
