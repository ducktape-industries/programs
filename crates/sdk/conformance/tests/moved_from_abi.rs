use abi::*;
use borsh::{BorshDeserialize, BorshSerialize};
use egress_contract::{self as egress, Request};

fn framed(bytes: &[u8]) -> Vec<u8> {
    let len = u32::try_from(bytes.len()).unwrap();
    [len.to_le_bytes().as_slice(), bytes].concat()
}

fn tagged(tag: u8, fields: &[&[u8]]) -> Vec<u8> {
    [&[tag][..], &fields.concat()].concat()
}

#[test]
fn every_existing_egress_request_and_reserved_service_keeps_its_bytes() {
    let relay = Request::Relay { note: vec![7] };
    assert_eq!(abi::encode(&relay), tagged(0, &[&framed(&[7])]));
    let http = Request::Http {
        service: "s".into(),
        head: egress::http::Head {
            method: egress::http::Method::Get,
            target: "/".into(),
            headers: Vec::new(),
        },
        body: vec![BlobId::Sha256([9; 32])],
    };
    let head = [&[0u8][..], &framed(b"/"), &framed(&[])].concat();
    let body = [&1u32.to_le_bytes()[..], &[0], &[9; 32]].concat();
    assert_eq!(
        abi::encode(&http),
        tagged(1, &[&framed(b"s"), &head, &body])
    );
    assert_eq!((egress::HTTP, egress::RELAY), ("http", "relay"));
    assert_eq!(egress::RESERVED[..2], [egress::HTTP, egress::RELAY]);
}

#[test]
fn the_egress_role_asks_on_fixed_tags_a_program_extends_after() {
    use egress::{Query, Reply};
    let assigned = Query::Assigned {
        key: vec![7],
        page: egress::PageRequest {
            after: None,
            limit: None,
        },
    };
    assert_eq!(encode(&assigned)[0], 0);
    assert_eq!(encode(&Query::Node { key: vec![7] })[0], 1);
    let none = Reply::Assigned(egress::PageResponse {
        height: 0,
        items: Vec::new(),
        next: None,
    });
    assert_eq!(encode(&none)[0], 0);
    assert_eq!(encode(&Reply::Node(None)), [1, 0]);
    let paged = Query::ServingPage {
        service: "s".into(),
        page: egress::PageRequest {
            after: None,
            limit: None,
        },
    };
    assert_eq!(encode(&paged)[0], 9);
    let none = Reply::ServingPage(egress::PageResponse {
        height: 0,
        items: Vec::new(),
        next: None,
    });
    assert_eq!(encode(&none)[0], 9);
}

#[test]
fn stream_deliveries_keep_event_and_batch_callbacks_distinct() {
    use egress::Delivery;
    let modes = [
        Delivery::Whole,
        Delivery::Events { deliver: vec![7] },
        Delivery::Batches { deliver: vec![7] },
    ];
    for (tag, mode) in modes.into_iter().enumerate() {
        let bytes = encode(&mode);
        assert_eq!(bytes[0], tag as u8);
        assert_eq!(borsh::from_slice::<Delivery>(&bytes).unwrap(), mode);
    }
}

#[test]
fn a_streamed_event_reaches_its_requester_as_the_requesters_own_op() {
    use egress::Event;
    #[derive(Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
    enum Requester {
        Other,
        Streamed(Event),
    }
    let event = Event {
        id: 7,
        seq: 3,
        data: b"event: delta\ndata: {}\n".to_vec(),
    };
    let streamed_tag = encode(&Requester::Other)[0] + 1;
    let delivered = event.payload(&[streamed_tag]);
    assert_eq!(
        decode::<Requester>(&delivered).unwrap(),
        Requester::Streamed(event)
    );
}

#[test]
fn the_programs_role_keeps_at_on_tag_zero_and_asks_hooks_on_tag_five() {
    use programs_contract::{Query, Reply};
    let at = Query::At(7);
    let hooks = Query::Hooks(7);
    assert_eq!(encode(&at), [&[0u8][..], &7u64.to_le_bytes()].concat());
    assert_eq!(encode(&hooks), [&[5u8][..], &7u64.to_le_bytes()].concat());
    assert_eq!(decode::<Query>(&encode(&hooks)).unwrap(), hooks);
    let listed = Reply::Hooks(vec!["activity".into()]);
    assert_eq!(encode(&listed)[0], 5);
    assert_eq!(decode::<Reply>(&encode(&listed)).unwrap(), listed);
    assert_eq!(encode(&Reply::Programs(Vec::new())), [0u8, 0, 0, 0, 0]);
    assert_eq!(
        decode::<Query>(&[1, 0, 0, 0, 0, 0, 0, 0, 0])
            .unwrap_err()
            .reason,
        reason::PROTOCOL
    );
}

#[test]
fn a_key_answers_to_the_nearest_list_on_it_or_above_it() {
    use access_contract::{Ownership, Party, Resource, Writers, ancestors, writers};
    assert_eq!(
        ancestors("a/b/c").collect::<Vec<_>>(),
        ["a/b/c", "a/b", "a"]
    );
    assert_eq!(
        ancestors("/home/x").collect::<Vec<_>>(),
        ["/home/x", "/home"]
    );
    let owner = Party::Account(1);
    let resource = |at: &str| -> Result<Resource, ()> {
        Ok(match at {
            "a" => Resource::owned(owner.clone()),
            "a/b/c" => Resource {
                owner: Some(Party::Account(2)),
                default: Some(Ownership::Owner),
            },
            _ => Resource::default(),
        })
    };
    let set =
        |at: &str| -> Result<Option<Ownership>, ()> { Ok((at == "a").then_some(Ownership::Owner)) };
    let above = writers("a/b", set, resource).unwrap();
    assert_eq!(
        above,
        Writers::Listed {
            at: "a".into(),
            owner: Some(owner.clone()),
            list: Ownership::Owner
        }
    );
    assert!(above.allows(std::slice::from_ref(&owner)));
    assert!(!above.allows(&[Party::Program("x".into())]));
    let defaulted = writers("a/b/c", set, resource).unwrap();
    assert!(defaulted.allows(&[Party::Account(2)]));
    assert!(!defaulted.allows(std::slice::from_ref(&owner)));
    assert_eq!(
        writers("z", set, resource).unwrap(),
        Writers::Anyone,
        "no list anywhere is anyone"
    );
}
