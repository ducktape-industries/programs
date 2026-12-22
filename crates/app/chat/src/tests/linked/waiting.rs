//! A write that waits for its file, come as a packet its network's own log proves: the packet is
//! answered with what became of the write, once it lands or is refused.
use abi::prove::{Asked, Found, Prove};
use crosspond_contract::{Proven, commitment_key};
use crosspond_rig::{Clocked, Network, Runner as _, Writes};

use super::*;

pub(super) const SEATED: [u64; 4] = [21, 22, 23, 24];
const EPOCH_LENGTH: u64 = 4;

pub(super) fn verify(
    scheme: ::program::Scheme,
    key: &[u8],
    namespace: &[u8],
    message: &[u8],
    signature: &[u8],
) -> bool {
    scheme == ::program::Scheme::Ed25519
        && keyscheme::KeyScheme::Ed25519.verify(key, namespace, message, signature)
}

fn attaching(file: File, block: Block) -> Packet {
    let envelope = Envelope {
        version: *(Messaging::VERSIONS.last()).unwrap(),
        op: abi::encode(&posting("general", "p1", vec![block], vec![file])),
    };
    Packet {
        source: THERE_LINK,
        destination: LINK,
        seq: 1,
        from: 18,
        name: "chief".into(),
        port: messaging_role(),
        op: abi::encode(&envelope),
        sent: 0,
        deadline: None,
        via: Some(messaging_role()),
    }
}

fn beside_identity() -> MockChain {
    let mut chain = without_accounts();
    chain.seat::<::identity::Identity>(::identity::PROGRAM);
    for (key, name) in [(ADA, "Ada"), (BO, "Bo")] {
        let create = ::identity::Op::Create {
            name: name.into(),
            scheme: ::program::Scheme::Ed25519,
        };
        chain
            .submit(signed(key), ::identity::PROGRAM, &create)
            .unwrap();
    }
    for program in [
        crosspond::PROGRAM,
        crate::PROGRAM,
        attribution::PROGRAM,
        conversations::PROGRAM,
    ] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        chain
            .kernel(::identity::PROGRAM, abi::kernel::Ask::Identity(register))
            .unwrap();
    }
    opened(chain)
}

fn arrived(packet: Packet) -> MockChain {
    Clocked::default().start(|context| async move {
        let chain = beside_identity();
        let port = role::Op::Port {
            role: messaging_role(),
            from: vec![LINK],
        };
        let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        chain.submit(vote, crosspond::PROGRAM, &port).unwrap();
        let mut there = Network::founded(&context, "there", &SEATED, EPOCH_LENGTH).await;
        let key = commitment_key(packet.source, packet.seq);
        let row = abi::encode(&packet);
        let writes: Writes = [(key.clone(), Some(row.clone()))].into();
        there.close(EPOCH_LENGTH, &writes).await;
        let asked = Asked {
            key,
            value: Some(row),
            before: None,
        };
        let asked = Prove {
            program: crosspond::PROGRAM.into(),
            rows: vec![asked],
        };
        let (height, proved) = there.proved(asked).await.unwrap();
        let [row] = &proved.rows[..] else {
            panic!("one row was asked");
        };
        let Found::Written { proof, .. } = row.found.clone() else {
            panic!("the packet's row was written");
        };
        let deliver = role::Op::DeliverProven {
            link: LINK,
            height,
            header: Some(proved.header),
            low: None,
            packets: vec![Proven { packet, proof }],
        };
        chain
            .submit(signed(BO), crosspond::PROGRAM, &deliver)
            .unwrap();
        chain
    })
}

fn answered(chain: &MockChain) -> Option<Result<Vec<u8>, abi::Refusal>> {
    let asked = role::Query::Receipts {
        from: LINK,
        after: 0,
    };
    let role::Reply::Receipts(receipts) = chain.query(crosspond::PROGRAM, &asked).unwrap() else {
        panic!("Receipts answers receipts");
    };
    assert_eq!(receipts.len(), 1);
    receipts[0].result.clone()
}

#[test]
fn a_packet_whose_write_waits_for_its_file_is_answered_as_the_write_lands() {
    let (block, file) = their_file();
    let chunk = file.chunks[0].clone();
    let chain = arrived(attaching(file, block));
    assert!(!held(&chain, &copy_id(LINK, "p1")));
    assert_eq!(answered(&chain), None);
    chain.put_blob(files::CHUNK, PICTURE.to_vec()).unwrap();
    fetched(&chain, &chunk, role::Carrying::Received).unwrap();
    assert!(held(&chain, &copy_id(LINK, "p1")));
    let taken = abi::encode(&messaging_protocol::Answer::Taken);
    assert_eq!(answered(&chain), Some(Ok(taken)));
}

#[test]
fn a_packet_whose_waiting_write_is_refused_in_the_end_is_answered_with_that_refusal() {
    let (block, file) = their_file();
    let chunk = file.chunks[0].clone();
    let chain = arrived(attaching(file, block));
    let archive = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived: true,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &archive).unwrap();
    chain.put_blob(files::CHUNK, PICTURE.to_vec()).unwrap();
    fetched(&chain, &chunk, role::Carrying::Received).unwrap();
    assert!(!held(&chain, &copy_id(LINK, "p1")));
    let Some(Err(refusal)) = answered(&chain) else {
        panic!("a write into an archived room is refused");
    };
    assert!(refusal.sentence.contains("takes no posts"), "{refusal}");
}
