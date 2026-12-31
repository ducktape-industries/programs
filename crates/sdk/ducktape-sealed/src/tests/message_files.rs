//! A file that goes with a message by commands alone, and what the network has of it.
use chat_sealed::Awaits;
use files_sealed::segments::SEGMENT;

use super::*;

const PLAN: &[u8] = b"Dig three steps from the well";

/// What the network holds of files, each a chunk of one.
pub(super) fn chunks(chain: &MockChain) -> Vec<(BlobId, Vec<u8>)> {
    let host = chain.host(conversations::PROGRAM).borrow();
    let chunks = host.blobs.iter();
    let chunks = chunks.filter(|(_, blob)| blob.kind == files_contract::CHUNK);
    chunks.map(|(id, blob)| (*id, blob.body.clone())).collect()
}

/// Whether `secret` stands anywhere in what the network has of conversations.
pub(super) fn shows(chain: &MockChain, secret: &[u8]) -> bool {
    let host = chain.host(conversations::PROGRAM).borrow();
    let blobs = host.blobs.values().map(|blob| &blob.body);
    let mut kept = host.state.values().chain(blobs);
    kept.any(|bytes| bytes.windows(secret.len()).any(|seen| seen == secret))
}

fn talking() -> (Rc<MockChain>, Computer, Computer) {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    let bo = Computer::new(&chain, DESK);
    let early = bo.read("1");
    assert!(matches!(early, Err(Stop::NoSuchConversation(_))));
    (chain, ada, bo)
}

#[test]
fn a_file_goes_with_a_message_and_leaves_the_network_with_it() {
    let (chain, ada, bo) = talking();
    let film = [PLAN, &vec![7; SEGMENT as usize]].concat();
    let files: [(&str, &[u8]); 3] = [("plan.md", PLAN), ("film.mov", &film), ("empty", b"")];
    ada.sends("2", "Look", &files).unwrap();

    let line = bo.lines("1").unwrap().pop().unwrap();
    assert_eq!(line.said, Said::Words("Look".into()));
    let brought: Vec<_> = line
        .files
        .iter()
        .map(|file| (&*file.name, file.size))
        .collect();
    let sent = files.map(|(name, bytes)| (name, bytes.len() as u64));
    assert_eq!(brought, sent);
    for (computer, with) in [(&bo, "1"), (&ada, "2")] {
        for (number, (name, bytes)) in (1..).zip(files) {
            let fetched = computer.fetch(with, line.seq, number).unwrap();
            assert!(fetched == bytes, "{name} is as it was sent");
        }
    }
    let another = bo.fetch("1", line.seq, 4);
    assert!(matches!(another, Err(Stop::NoFile { file: 4, .. })));

    let chunks = chunks(&chain);
    assert_eq!(chunks.len(), 3);
    assert!(chunks.iter().all(|(id, _)| chain.keeps_blob(id)));
    let delete = conversations::Op::Delete {
        resource: chat_contract::address_of_place("dm-1-2").resource,
        seq: line.seq,
    };
    (chain.submit(signed(LAPTOP), conversations::PROGRAM, &delete)).unwrap();
    assert!(!chunks.iter().any(|(id, _)| chain.keeps_blob(id)));
}

#[test]
fn the_network_reads_neither_a_file_nor_what_it_is_called() {
    let (chain, ada, bo) = talking();
    ada.sends("2", "", &[("the treasure.md", PLAN)]).unwrap();
    let line = bo.lines("1").unwrap().pop().unwrap();
    assert_eq!(line.said, Said::Words(String::new()));
    assert_eq!(line.files[0].name, "the treasure.md");

    let secrets: [&[u8]; 3] = [PLAN, b"the treasure", line.files[0].content_type.as_bytes()];
    for secret in secrets {
        assert!(!shows(&chain, secret), "{}", secret.escape_ascii());
    }
}

#[test]
fn a_file_of_a_message_that_cannot_go_is_not_put_on_the_network() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    let early = ada.sends("2", "Look", &[("plan.md", PLAN)]);
    assert!(matches!(early, Err(Stop::Waits(Awaits::TheirDevice))));
    assert!(chunks(&chain).is_empty());
}
