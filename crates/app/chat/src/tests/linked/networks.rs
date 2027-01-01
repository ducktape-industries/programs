//! What chat does as crosspond announces what this network lets another use, and who says whether that
//! network's people write to people here directly.
use ::program::{Blob, BlobId, interface_code};
use confirming_trait::{Confirming as _, Fact, Sending, in_language};
use crosspond_contract::lets::{LET_KIND, Let};
use crosspond_trait::OpenedBy;
use subscriber_trait::Announcement;

use super::*;

const SUBSCRIPTIONS: &str = subscriptions::PROGRAM;
/// The code a chain with no roster names for every program on it, so each program is shown under it the
/// one it asks.
const EVERYONES: BlobId = BlobId::Sha256([0; 32]);

/// The network of these tests beside the program that hands on what crosspond announces, and the one that
/// says where a room is found.
fn told_of_networks() -> MockChain {
    let named = roles();
    let named = named.iter();
    let hands_on = (
        subscriptions_trait::NAME.to_owned(),
        SUBSCRIPTIONS.to_owned(),
    );
    let named = named
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            hands_on,
            (
                hierarchy_trait::NAME.to_owned(),
                hierarchy::PROGRAM.to_owned(),
            ),
        ]);
    let mut chain = beside_programs(named.collect());
    chain.seat::<subscriptions::Subscriptions>(SUBSCRIPTIONS);
    chain.register(SUBSCRIPTIONS, 904);
    chain.seat::<hierarchy::Hierarchy>(hierarchy::PROGRAM);
    chain.register(hierarchy::PROGRAM, 905);
    let each_ones_other = [
        (crate::PROGRAM, interface_code::<hierarchy::Hierarchy>()),
        (hierarchy::PROGRAM, interface_code::<crate::Chat>()),
    ];
    for (program, body) in each_ones_other {
        let kind = "program".into();
        let host = chain.host(program);
        host.borrow_mut()
            .blobs
            .insert(EVERYONES, Blob { kind, body });
    }
    peopled(chain)
}

fn soon(chain: &MockChain) {
    let now = chain.env(crate::PROGRAM);
    chain.at(now.height + 4, now.time + 4);
}

fn by_the_vote(chain: &MockChain, program: &str, op: &impl borsh::BorshSerialize) {
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, program, op).unwrap();
}

fn shared_room(chain: &MockChain) -> bool {
    is_open(chain, &crate::pond_channel_id(LINK))
}

/// Whether the shared room stands at the top of the workspace.
fn is_at_the_top(chain: &MockChain) -> bool {
    let top = hierarchy::Query::Level {
        parent: hierarchy::Parent::Top,
        page: PageRequest::default(),
    };
    let level: hierarchy::Reply = chain.query(hierarchy::PROGRAM, &top).unwrap();
    let hierarchy::Reply::Level(level) = level else {
        panic!("{level:?}");
    };
    let room = ducklink::path(crate::PROGRAM, &[&crate::pond_channel_id(LINK)]).unwrap();
    level.items.into_iter().any(|placed| match placed {
        hierarchy::Placed::Entry(entry) => entry.address == room,
        hierarchy::Placed::Folder(_) => false,
    })
}

#[test]
fn the_shared_room_opens_by_itself_with_a_network_named_for_messages() {
    let chain = told_of_networks();
    soon(&chain);
    assert!(!shared_room(&chain));
    ported(&chain, vec![LINK]);
    soon(&chain);
    assert_eq!(pond_room(&chain).owner, Principal::Account(1));
    assert!(outbound(&chain).is_empty(), "it says nothing there");
    assert!(is_at_the_top(&chain));
}

#[test]
fn the_shared_room_is_archived_as_its_link_closes() {
    let chain = told_of_networks();
    ported(&chain, vec![LINK]);
    soon(&chain);
    let close = role::Op::Close { link: LINK };
    by_the_vote(&chain, crosspond::PROGRAM, &close);
    soon(&chain);
    let pond = pond_room(&chain);
    assert!(pond.archived, "nothing said there arrives any more");
    assert!(!is_at_the_top(&chain), "no list shows it");
    let reopen = Op::SetChannelArchived {
        channel_id: pond.id,
        archived: false,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &reopen).unwrap();
    assert!(!pond_room(&chain).archived, "its owner opens it again");
    assert!(is_at_the_top(&chain));
}

#[test]
fn the_shared_room_is_put_away_while_messages_are_off_and_opens_again_as_it_was() {
    let chain = told_of_networks();
    ported(&chain, vec![LINK]);
    soon(&chain);
    let pond = crate::pond_channel_id(LINK);
    write(&chain, ADA, &post(&pond, "w1", "anyone here?", None)).unwrap();
    let sent = outbound(&chain).len();
    ported(&chain, Vec::new());
    soon(&chain);
    assert!(pond_room(&chain).archived & !is_at_the_top(&chain));
    let while_off = write(&chain, ADA, &post(&pond, "w2", "and now?", None));
    assert!(while_off.is_err(), "nobody there could answer");
    assert!(outbound(&chain).len() <= sent, "nothing goes there");
    ported(&chain, vec![LINK]);
    soon(&chain);
    assert!(!pond_room(&chain).archived & is_at_the_top(&chain));
    write(&chain, ADA, &post(&pond, "w3", "back again", None)).unwrap();
}

#[test]
fn whoever_owns_a_room_put_away_still_says_what_it_is_called_and_whether_it_is_archived() {
    let chain = told_of_networks();
    let pond = crate::pond_channel_id(LINK);
    let while_messages_are_off = |op: Op| {
        ported(&chain, vec![LINK]);
        soon(&chain);
        ported(&chain, Vec::new());
        soon(&chain);
        chain.submit(signed(ADA), crate::PROGRAM, &op).unwrap();
        assert!(pond_room(&chain).archived & !is_at_the_top(&chain));
        ported(&chain, vec![LINK]);
        soon(&chain);
        pond_room(&chain)
    };
    let renamed = while_messages_are_off(Op::RenameChannel {
        channel_id: pond.clone(),
        name: "harbor".into(),
    });
    assert_eq!((renamed.name.as_str(), renamed.archived), ("harbor", false));
    let described = while_messages_are_off(Op::SetChannelMeta {
        channel_id: pond.clone(),
        key: "description".into(),
        value: "the people next door".into(),
    });
    assert!(!described.archived & is_at_the_top(&chain));
    let archived = while_messages_are_off(Op::SetChannelArchived {
        channel_id: pond,
        archived: true,
    });
    assert!(archived.archived & !is_at_the_top(&chain));
}

#[test]
fn nothing_goes_to_a_network_that_may_not_use_messages_here() {
    let chain = told_of_networks();
    ported(&chain, vec![LINK]);
    let open = foreign_dm(CHIEF);
    chain.submit(signed(ADA), crate::PROGRAM, &open).unwrap();
    let direct = crate::foreign_dm_channel_id(1, 18, LINK);
    write(&chain, ADA, &post(&direct, "d1", "between us", None)).unwrap();
    write(&chain, ADA, &post("general", "g1", "hi", None)).unwrap();
    ported(&chain, Vec::new());
    soon(&chain);
    let sent = packets_there(&chain).len();
    let edit = conversations::Op::Edit {
        resource: room("general"),
        seq: by_id(&chain, "g1").seq,
        blocks: vec![Block::paragraph("hello")],
        base_rev: None,
    };
    for written in [
        edit,
        reacting(&chain, "g1", true),
        deleting(&chain, &direct, "d1"),
        post(&direct, "d2", "still there?", None),
        post("general", "g2", "anyone?", None),
    ] {
        write(&chain, ADA, &written).unwrap();
    }
    assert_eq!(packets_there(&chain).len(), sent);
    for (channel, id) in [(direct.as_str(), "d2"), ("general", "g2")] {
        let told = deliveries_in(&chain, channel, &[id]);
        let [(_, crate::PeerDelivery::Refused(refusal))] = told.as_slice() else {
            panic!("{channel} says it was not sent: {told:?}");
        };
        assert!(refusal.sentence.contains("turned off here"), "{refusal}");
    }
    ported(&chain, vec![LINK]);
    write(&chain, ADA, &post("general", "g3", "back again", None)).unwrap();
    assert_eq!(packets_there(&chain).len(), sent + 1);
}

#[test]
fn a_network_the_door_let_in_gets_its_shared_room_with_its_first_message() {
    let chain = told_of_networks();
    let_in_by_the_door(&chain);
    for by in [OpenedBy::Door, OpenedBy::Name] {
        let change = Let {
            network: THERE,
            role: messaging_role(),
            by: Some(by),
        };
        let at = crosspond_contract::lets::network_at(&crosspond::PROGRAM.into(), &THERE);
        let announced = Announcement {
            n: 1,
            addresses: vec![at.unwrap()],
            kind: LET_KIND.into(),
            by: None,
            height: 1,
            text: String::new(),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: abi::encode(&change),
        };
        let hands_on = Origin::Program(SUBSCRIPTIONS.into());
        chain
            .submit(hands_on, crate::PROGRAM, &Op::Announced(announced))
            .unwrap();
        assert!(!shared_room(&chain), "what crosspond says now decides");
    }
    afar(&chain, CHIEF, &pond_post("w1", "anyone here?")).unwrap();
    assert!(shared_room(&chain));
}

#[test]
fn a_network_shut_out_of_messages_is_let_write_directly_no_more() {
    let chain = told_of_networks();
    ported(&chain, vec![LINK]);
    lets_direct(&chain, true);
    soon(&chain);
    assert!(writes_directly(&chain));
    ported(&chain, Vec::new());
    soon(&chain);
    assert!(!writes_directly(&chain));
    ported(&chain, vec![LINK]);
    soon(&chain);
    assert!(!writes_directly(&chain), "named again, it starts anew");
}

#[test]
fn a_shared_room_nobody_holds_the_links_of_is_the_networks_owners_to_find() {
    let chain = told_of_networks();
    let group = ownership::Op::CreateGroup {
        name: "owners".into(),
        manager: ownership::Party::Account(1),
        members: vec![2],
    };
    let made = chain.submit(signed(ADA), ownership::PROGRAM, &group);
    let group = abi::decode(&made.unwrap()).unwrap();
    let owners = ownership::Op::NameOwners { group };
    by_the_vote(&chain, ownership::PROGRAM, &owners);
    let holder = role::Holder::Vote;
    by_the_vote(&chain, crosspond::PROGRAM, &role::Op::Hold { holder });
    ported(&chain, vec![LINK]);
    soon(&chain);
    assert_eq!(pond_room(&chain).owner, Principal::Root);
    let pond = crate::pond_channel_id(LINK);
    assert!(seated(&chain, &pond, 2));
    assert!(!seated(&chain, &pond, 1), "no owner of the network");
    assert!(is_at_the_top(&chain));
}

#[test]
fn an_upgrade_lets_networks_named_for_messages_go_on_writing_directly_and_no_other() {
    let upgraded = |chain: &MockChain| {
        let older = ::program::BlobId::Sha256([1; 32]);
        chain.upgrade(crate::PROGRAM, older).unwrap();
        for _ in 0..40 {
            let run = chain.submit(signed(ADA), crate::PROGRAM, &Op::CarryOn);
            run.unwrap();
        }
    };
    let named = chain();
    ported(&named, vec![LINK]);
    assert!(!writes_directly(&named));
    upgraded(&named);
    assert!(writes_directly(&named));
    let by_the_door = chain();
    let_in_by_the_door(&by_the_door);
    upgraded(&by_the_door);
    assert!(!writes_directly(&by_the_door));
}

#[test]
fn whoever_lets_a_network_use_messages_reads_what_is_said_there_first() {
    let chain = told_of_networks();
    let greeting = "This channel is shared by pond and harbor.";
    let takes = crosspond::Op::Decide {
        network: THERE,
        decision: crosspond::Decision::Take {
            role: "crosspond/messaging".into(),
            welcome: Some(crate::pond_welcome(conversations_contract::parse_message(
                greeting,
            ))),
        },
    };
    let ctx = chain
        .host(crosspond::PROGRAM)
        .query(chain.env(crosspond::PROGRAM));
    let sending = Sending {
        op: abi::encode(&takes),
        by: Some(1),
        once_approved: false,
        block_time: None,
    };
    let said = crosspond::Crosspond::words(&ctx, sending).unwrap();
    let words = in_language(&said, "en").unwrap();
    assert_eq!(
        words.follows,
        ["Opens a channel that both workspaces share."]
    );
    let first = Fact::new("Its first message", greeting);
    assert!(words.is_whole & words.facts.contains(&first), "{words:?}");
}
