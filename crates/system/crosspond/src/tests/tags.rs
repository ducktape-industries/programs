use borsh::schema::Definition;

use super::*;

const LIVE_OPS: &[(&str, i64)] = &[
    ("Open", 0),
    ("Repin", 1),
    ("Close", 2),
    ("Port", 3),
    ("Send", 4),
    ("SendFor", 5),
    ("Header", 7),
    ("DeliverProven", 9),
    ("Hold", 10),
    ("Acked", 11),
    ("Relays", 12),
    ("Join", 13),
    ("Door", 14),
    ("Confirm", 15),
    ("Halos", 16),
    ("Genesis", 17),
    ("Link", 18),
    ("Introduce", 19),
    ("Connect", 20),
    ("Discovered", 21),
    ("DiscoveryFailed", 22),
    ("SendAbout", 23),
    ("DeliverCarded", 24),
    ("PeerReads", 25),
    ("DeliverPictures", 26),
    ("Spoken", 27),
    ("Heard", 28),
    ("Offer", 29),
    ("Withdraw", 30),
    ("Request", 31),
    ("Claim", 32),
    ("Serve", 33),
    ("Received", 34),
    ("Failed", 35),
    ("Cancel", 36),
    ("Said", 37),
    ("Unspoken", 38),
    ("Period", 39),
    ("Meet", 40),
    ("Meets", 41),
    ("Reported", 42),
    ("Letters", 43),
    ("Written", 44),
    ("Learn", 45),
    ("Recorded", 46),
    ("Unrecorded", 47),
    ("Stands", 48),
    ("Stand", 49),
    ("Stuck", 50),
    ("Closed", 51),
    ("End", 52),
    ("Told", 53),
    ("Later", 54),
    ("Settle", 55),
    ("Watch", 56),
    ("Wrote", 57),
    ("Rows", 58),
    ("ServeRows", 59),
    ("BringCard", 60),
    ("BringCards", 61),
    ("CarryOn", 62),
    ("Run", 63),
    ("Ended", 64),
    ("JoinFounded", 65),
    ("Reach", 66),
    ("Seek", 67),
    ("CloseAll", 68),
    ("Decide", 69),
    ("OpenDoor", 70),
    ("OpenLike", 71),
    ("Unpaired", 128),
    ("SetDoor", 129),
    ("ConnectWith", 130),
    ("Accept", 131),
    ("Refuse", 132),
    ("AskToJoin", 133),
    ("Founded", 134),
    ("Declined", 135),
    ("Unreached", 136),
    ("Decline", 137),
    ("AskOwners", 138),
    ("Voted", 139),
    ("LookAgain", 140),
    ("ByTrait", 255),
];

const RETIRED_OPS: [i64; 2] = [6, 8];

const LIVE_QUERIES: &[(&str, i64)] = &[
    ("Link", 0),
    ("Receipts", 2),
    ("Status", 3),
    ("Ports", 4),
    ("Home", 7),
    ("Linked", 8),
    ("Holder", 9),
    ("Relays", 11),
    ("Low", 12),
    ("Door", 13),
    ("To", 14),
    ("Halos", 15),
    ("Offered", 16),
    ("Genesis", 17),
    ("Outbound", 18),
    ("Introduction", 19),
    ("PeerReads", 20),
    ("Cards", 21),
    ("Waiting", 22),
    ("Spoken", 23),
    ("Speaking", 24),
    ("Heard", 25),
    ("Offers", 26),
    ("Carriage", 27),
    ("Open", 28),
    ("Claimed", 29),
    ("Trust", 30),
    ("Delegated", 31),
    ("Meeting", 32),
    ("Meets", 33),
    ("Letters", 34),
    ("Hears", 35),
    ("Record", 36),
    ("Hosts", 37),
    ("Takes", 38),
    ("Receipted", 39),
    ("Ported", 40),
    ("Links", 41),
    ("EveryLink", 42),
    ("Reaching", 43),
    ("Untold", 44),
    ("Called", 45),
    ("LinkedAs", 46),
    ("OpenedBy", 47),
    ("RoleFrom", 48),
    ("LinkedWith", 49),
    ("Unlinked", 50),
    ("Position", 51),
    ("Connections", 52),
    ("Asking", 53),
    ("KeptOut", 54),
    ("Address", 55),
    ("Usable", 56),
    ("Connection", 57),
    ("LinkPreviews", 58),
    ("LinkActions", 59),
];

const RETIRED_QUERIES: [i64; 4] = [1, 5, 6, 10];

const LIVE_REPLIES: &[(&str, i64)] = &[
    ("Link", 0),
    ("Receipts", 2),
    ("Status", 3),
    ("Ports", 4),
    ("Home", 7),
    ("Linked", 8),
    ("Holder", 9),
    ("Relays", 11),
    ("Low", 12),
    ("Door", 13),
    ("Halos", 15),
    ("Offered", 16),
    ("Genesis", 17),
    ("Outbound", 18),
    ("Introduction", 19),
    ("PeerReads", 20),
    ("Cards", 21),
    ("Waiting", 22),
    ("Spoken", 23),
    ("Offers", 26),
    ("Carriage", 27),
    ("Carriages", 28),
    ("Trust", 30),
    ("Delegated", 31),
    ("Meeting", 32),
    ("Letters", 33),
    ("Hears", 34),
    ("Record", 35),
    ("Hosts", 36),
    ("Receipted", 37),
    ("Ported", 38),
    ("Links", 39),
    ("EveryLink", 40),
    ("Reaching", 41),
    ("Called", 42),
    ("OpenedBy", 43),
    ("RoleFrom", 44),
    ("LinkedWith", 45),
    ("Unlinked", 46),
    ("Position", 47),
    ("Connections", 48),
    ("KeptOut", 49),
    ("Address", 50),
    ("Usable", 51),
    ("Connection", 52),
    ("LinkPreviews", 53),
    ("LinkActions", 54),
];

fn tags_of(declaration: &str) -> Vec<(String, i64)> {
    let schema = ::program::schema::interface::<crate::Crosspond>();
    let Some(Definition::Enum { variants, .. }) = schema.get_definition(declaration) else {
        panic!("{declaration} is an enum in crosspond's schema");
    };
    variants
        .iter()
        .map(|(tag, name, _)| (name.clone(), *tag))
        .collect()
}

fn live(tags: &[(&str, i64)]) -> Vec<(String, i64)> {
    tags.iter()
        .map(|(name, tag)| ((*name).to_owned(), *tag))
        .collect()
}

#[test]
fn each_op_keeps_its_tag_and_tags_6_and_8_name_none() {
    let tags = tags_of("Op");
    assert_eq!(tags, live(LIVE_OPS));
    assert!(tags.iter().all(|(_, tag)| !RETIRED_OPS.contains(tag)));
}

#[test]
fn each_query_keeps_its_tag_and_the_retired_name_queries_name_none() {
    let tags = tags_of("Query");
    assert_eq!(tags, live(LIVE_QUERIES));
    assert!(tags.iter().all(|(_, tag)| !RETIRED_QUERIES.contains(tag)));
}

#[test]
fn each_reply_keeps_its_tag_and_a_new_one_lands_above_the_last() {
    assert_eq!(tags_of("Reply"), live(LIVE_REPLIES));
}

#[test]
fn bytes_at_tag_8_decode_as_no_op_and_tag_9_is_deliver_proven() {
    let retired = [
        [8u8].as_slice(),
        &LINK.to_le_bytes(),
        &1u64.to_le_bytes(),
        &1u64.to_le_bytes(),
        &0u32.to_le_bytes(),
    ]
    .concat();
    assert!(abi::decode::<Op>(&retired).is_err());
    let proven = Op::DeliverProven {
        link: LINK,
        height: 1,
        header: None,
        low: None,
        packets: Vec::new(),
    };
    let bytes = abi::encode(&proven);
    assert_eq!(bytes[0], 9);
    assert_eq!(abi::decode::<Op>(&bytes).unwrap(), proven);
}

#[test]
fn the_one_certificate_kind_is_tag_0_and_no_other_byte_decodes() {
    assert_eq!(
        tags_of("CertificateKind"),
        [("Ed25519SimplexFinalize".to_owned(), 0)]
    );
    assert_eq!(abi::encode(&CertificateKind::Ed25519SimplexFinalize), [0]);
    for byte in 1..=u8::MAX {
        assert!(abi::decode::<CertificateKind>(&[byte]).is_err());
    }
}
