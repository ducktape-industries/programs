use abi::version::Version;
use commonware_cryptography::Digestible as _;

use super::*;
use crate::connect::answers;

fn built_with(packets: Vec<Packet>, opened: Option<Opened>) -> Built {
    let epoch = Epoch {
        lows: vec![(THERE_LINK, 2)],
        opened,
        ..Epoch::seated(&[1, 2, 3], packets)
    };
    there(vec![epoch]).pop().expect("one epoch was built")
}

pub(super) fn built(packets: Vec<Packet>) -> Built {
    built_with(packets, None)
}

pub(super) fn door(chain: &MockChain, roles: Option<&[&str]>) {
    let door = roles.map(|roles| Door {
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        welcome: None,
    });
    vote(chain, &Op::Door { door }).unwrap();
}

fn welcoming(chain: &MockChain, op: Vec<u8>) {
    let door = Door {
        roles: vec![PORT.into()],
        welcome: Some(Welcome {
            role: PORT.into(),
            op,
        }),
    };
    vote(chain, &Op::Door { door: Some(door) }).unwrap();
}

fn join_op(built: &Built, network: NetworkId, opened: StateProof, halos: Vec<Relay>) -> Op {
    Op::JoinFounded {
        network,
        name: THERE_NAME.into(),
        genesis: GENESIS,
        beginning: rooted().beginning,
        links: Vec::new(),
        header: built.header.clone(),
        peer: THERE_LINK,
        opened,
        halos,
        halos_proof: built.relays.clone(),
    }
}

fn rooted() -> Began {
    began(Version::Rooted, &[1, 2, 3])
}

pub(super) fn joining() -> NetworkId {
    rooted().network
}

fn joined_as(
    chain: &MockChain,
    built: &Built,
    network: NetworkId,
    opened: StateProof,
    halos: Vec<Relay>,
) -> Result<Vec<u8>, Error> {
    submit(chain, STRANGER, &join_op(built, network, opened, halos))
}

fn join_with(
    chain: &MockChain,
    built: &Built,
    network: NetworkId,
    opened: StateProof,
) -> Result<Vec<u8>, Error> {
    joined_as(chain, built, network, opened, joining_relays())
}

pub(super) fn join(chain: &MockChain, built: &Built) -> Result<Vec<u8>, Error> {
    join_with(chain, built, joining(), built.opened.clone())
}

fn deliver_joined(chain: &MockChain, built: &Built) -> Result<Vec<u8>, Error> {
    let op = Op::DeliverProven {
        link: LINK,
        height: built.height,
        header: None,
        low: None,
        packets: built.proven.clone(),
    };
    submit(chain, STRANGER, &op)
}

fn texts(chain: &MockChain) -> Vec<String> {
    posts(chain).into_iter().map(|(_, text)| text).collect()
}

fn refused(answer: Result<Vec<u8>, Error>) -> String {
    answer.expect_err("the join was refused").message
}

fn sorted(seeds: &[u64]) -> Vec<Vec<u8>> {
    let mut keys = seat_keys(seeds);
    keys.sort();
    keys
}

#[test]
fn a_join_is_refused_while_the_door_is_shut() {
    let chain = chain();
    let built = built(Vec::new());
    assert_eq!(code_of(join(&chain, &built)), answers::SHUT);
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn a_network_proving_its_link_opened_here_joins_and_its_packets_run_on_the_doors_roles() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(vec![post(1)]);
    let joined: LinkId = abi::decode(&join(&chain, &built).unwrap()).unwrap();
    assert_eq!(joined, LINK);
    let link = link_of(&chain, LINK).expect("the join wrote a link");
    assert_eq!((link.network, link.peer), (joining(), Some(THERE_LINK)));
    assert_eq!(link.name, THERE_NAME);
    assert_eq!(link.trusted, 1);
    assert_eq!(link.header, Some(built.height));
    assert_eq!(link.validators, sorted(&[1, 2, 3]));
    assert!(!link.closed);
    let pinned = Opened {
        network: joining(),
        peer: Some(THERE_LINK),
        validators: sha256(&abi::encode(&sorted(&[1, 2, 3]))),
    };
    assert_eq!(raw(&chain, &opened_key(LINK)), Some(abi::encode(&pinned)));
    let named = raw(&chain, &relays_key(LINK));
    assert_eq!(named, Some(abi::encode(&joining_relays())));
    deliver_joined(&chain, &built).unwrap();
    assert_eq!(texts(&chain), ["post 1"]);
}

#[test]
fn a_join_naming_other_relays_than_its_network_holds_is_refused() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    let elsewhere = vec![Relay {
        key: vec![9; 32],
        at: "relay.squatter.example:9100".into(),
    }];
    let why = refused(joined_as(
        &chain,
        &built,
        joining(),
        built.opened.clone(),
        elsewhere,
    ));
    assert!(why.contains("Halos row"), "{why}");
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn a_join_naming_no_halos_is_refused() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    let why = refused(joined_as(
        &chain,
        &built,
        joining(),
        built.opened.clone(),
        Vec::new(),
    ));
    assert!(why.contains("halos that relay it"), "{why}");
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn an_admitted_join_sends_the_doors_welcome_with_the_new_links_handle() {
    let chain = chain();
    welcoming(&chain, vec![3]);
    join(&chain, &built(Vec::new())).unwrap();
    assert_eq!(texts(&chain), [format!("welcomed {LINK}")]);
}

fn greeting_with(op: Vec<u8>) -> Op {
    Op::OpenDoor {
        roles: vec![PORT.into()],
        greeting: Some(Greeting {
            role: PORT.into(),
            op,
        }),
    }
}

#[test]
fn a_door_opened_with_a_whole_op_greets_each_newcomer_with_its_own_link_in_it() {
    let chain = chain();
    let greets = greeting_with(abi::encode(&Note::Welcomed(0)));
    assert_eq!(code_of(submit(&chain, USER, &greets)), code::UNAUTHORIZED);
    vote(&chain, &greets).unwrap();
    join(&chain, &built(Vec::new())).unwrap();
    assert_eq!(texts(&chain), [format!("welcomed {LINK}")]);
}

#[test]
fn a_greeting_that_does_not_end_with_link_0_is_refused_and_leaves_the_door_as_it_was() {
    let chain = chain();
    for op in [abi::encode(&Note::Welcomed(7)), vec![3]] {
        assert_eq!(
            code_of(vote(&chain, &greeting_with(op))),
            code::INVALID_INPUT
        );
    }
    let shut = ask(&chain, &Query::Door, |reply| match reply {
        Reply::Door(door) => Some(door),
        _ => None,
    });
    assert_eq!(shut, None);
}

#[test]
fn a_welcome_its_program_refuses_leaves_the_join_standing() {
    let chain = chain();
    welcoming(&chain, vec![1]);
    join(&chain, &built(Vec::new())).unwrap();
    assert!(texts(&chain).is_empty());
    assert!(link_of(&chain, LINK).is_some());
}

#[test]
fn a_joined_network_keeps_the_roles_it_joined_with_after_the_door_shuts() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(vec![post(1)]);
    join(&chain, &built).unwrap();
    door(&chain, None);
    let shut = ask(&chain, &Query::Door, |reply| match reply {
        Reply::Door(door) => Some(door),
        _ => None,
    });
    assert_eq!(shut, None);
    deliver_joined(&chain, &built).unwrap();
    assert_eq!(texts(&chain), ["post 1"]);
}

#[test]
fn a_role_the_door_names_is_open_to_a_joined_link_as_to_a_ported_one() {
    const PROTOCOL: &str = "crosspond/board";
    let chain = chain();
    door(&chain, Some(&[PORT, PROTOCOL]));
    let built = built(Vec::new());
    join(&chain, &built).unwrap();
    let takes = |role: &str| {
        let asked = Query::Takes {
            role: role.into(),
            after: None,
            limit: None,
        };
        ask(&chain, &asked, |reply| match reply {
            Reply::Linked { links, next } => Some((links, next)),
            _ => None,
        })
    };
    let waits = || {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        crate::state::HEARING.has(&ctx, &(LINK, PROTOCOL.to_owned()))
    };
    assert_eq!(takes(PROTOCOL), (vec![LINK], None));
    assert_eq!(takes("crosspond/elsewhere"), (Vec::new(), None));
    assert!(waits());
    open_port(&chain, PROTOCOL, vec![LINK]);
    assert_eq!(takes(PROTOCOL), (vec![LINK], None));
    assert!(waits());
    open_port(&chain, PROTOCOL, Vec::new());
    assert_eq!(takes(PROTOCOL), (Vec::new(), None));
    assert!(!waits());
    open_port(&chain, PROTOCOL, vec![LINK]);
    assert_eq!(takes(PROTOCOL), (vec![LINK], None));
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert_eq!(takes(PROTOCOL), (Vec::new(), None));
}

#[test]
fn a_role_a_link_was_named_for_is_told_apart_from_one_the_door_gave_it() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    join(&chain, &built(Vec::new())).unwrap();
    let opened_by = |link: LinkId, role: &str| {
        let role = role.into();
        let asked = Query::OpenedBy { link, role };
        ask(&chain, &asked, |reply| match reply {
            Reply::OpenedBy(opened_by) => Some(opened_by),
            _ => None,
        })
    };
    assert_eq!(opened_by(LINK, PORT), Some(OpenedBy::Door));
    assert_eq!(opened_by(LINK, "crosspond/elsewhere"), None);
    assert_eq!(opened_by(LINK + 1, PORT), None);
    open_port(&chain, PORT, vec![LINK]);
    assert_eq!(opened_by(LINK, PORT), Some(OpenedBy::Name));
    open_port(&chain, PORT, Vec::new());
    assert_eq!(opened_by(LINK, PORT), None);
    open_port(&chain, PORT, vec![LINK]);
    assert_eq!(opened_by(LINK, PORT), Some(OpenedBy::Name));
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert_eq!(opened_by(LINK, PORT), None);
}

#[test]
fn a_page_of_the_links_a_role_takes_is_empty_only_at_the_end() {
    let chain = chain();
    let [closed, unported, ported] = [0x41, 0x42, 0x43].map(|network| -> LinkId {
        let opening = open_op(
            [network; 32],
            THERE_NAME,
            EPOCH_LENGTH,
            seat_keys(&[1]),
            None,
        );
        abi::decode(&vote(&chain, &opening).unwrap()).unwrap()
    });
    open_port(&chain, PORT, vec![ported]);
    vote(&chain, &Op::Close { link: closed }).unwrap();
    let takes = |after| {
        let asked = Query::Takes {
            role: PORT.into(),
            after,
            limit: Some(1),
        };
        ask(&chain, &asked, |reply| match reply {
            Reply::Linked { links, .. } => Some(links),
            _ => None,
        })
    };
    assert_eq!(takes(None), [ported]);
    assert_eq!(takes(Some(unported)), [ported]);
    assert!(takes(Some(ported)).is_empty());
}

#[test]
fn every_link_is_listed_with_the_roles_it_takes_by_a_port_or_by_the_door() {
    let chain = chain();
    door(&chain, Some(&[PORT, BOARD]));
    join(&chain, &built(Vec::new())).unwrap();
    let joined = LINK;
    let ported = open(&chain, &[1]);
    let closed: LinkId = abi::decode(&vote(&chain, &opening(&[1], None)).unwrap()).unwrap();
    open_port(&chain, PORT, vec![joined, ported]);
    vote(&chain, &Op::Close { link: closed }).unwrap();
    let page = |after: Option<LinkId>| {
        let asked = Query::Links {
            after,
            limit: Some(2),
        };
        ask(&chain, &asked, |reply| match reply {
            Reply::Links { links, next } => Some((links, next)),
            _ => None,
        })
    };
    let listed = |link: LinkId, roles: &[&str]| {
        let row = link_of(&chain, link).expect("the link has a row");
        Listed {
            link,
            network: row.network,
            name: row.name,
            closed: row.closed,
            refused: row.refused,
            roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        }
    };
    let first = vec![listed(joined, &[BOARD, PORT]), listed(ported, &[PORT])];
    assert!(first.iter().all(|link| link.refused.is_some()));
    assert_eq!(page(None), (first, Some(ported)));
    assert_eq!(page(Some(ported)), (vec![listed(closed, &[])], None));
    assert!(link_of(&chain, closed).is_some_and(|row| row.closed));
}

#[test]
fn a_joined_networks_packet_for_a_role_outside_the_door_is_refused_in_its_receipt() {
    let chain = chain();
    door(&chain, Some(&["forge"]));
    let built = built(vec![post(1)]);
    join(&chain, &built).unwrap();
    deliver_joined(&chain, &built).unwrap();
    assert!(texts(&chain).is_empty());
    let receipts = receipts(&chain, LINK, 0);
    assert!(matches!(receipts[0].result, Some(Err(_))), "{receipts:?}");
}

#[test]
fn a_peer_link_joins_once_and_never_again_after_its_link_here_closes() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    join(&chain, &built).unwrap();
    let again = refused(join(&chain, &built));
    assert!(again.contains("paired its link"), "{again}");
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert!(raw(&chain, &opened_key(LINK)).is_some());
    let closed = refused(join(&chain, &built));
    assert!(closed.contains("paired its link"), "{closed}");
    assert_eq!(link_of(&chain, LINK + 1), None);
}

#[test]
fn a_join_whose_id_is_not_its_names_genesis_is_refused() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    let why = refused(join_with(&chain, &built, THERE, built.opened.clone()));
    assert!(why.contains("is not the genesis"), "{why}");
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn a_join_proving_another_key_than_its_links_opened_row_is_refused() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    let other = built.lows[0].proof.clone();
    let why = refused(join_with(&chain, &built, joining(), other));
    assert!(why.contains("opened to this one"), "{why}");
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn a_join_whose_link_pins_other_validators_than_this_networks_is_refused() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let elsewhere = Opened {
        validators: [9; 32],
        ..opened_here(None)
    };
    let built = built_with(Vec::new(), Some(elsewhere));
    let why = refused(join(&chain, &built));
    assert!(
        why.contains("pinning this network's own validators"),
        "{why}"
    );
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn a_join_over_a_link_that_names_its_peer_already_is_refused() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built_with(Vec::new(), Some(opened_here(Some(LINK + 1))));
    let why = refused(join(&chain, &built));
    assert!(why.contains("opened to this one"), "{why}");
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn only_the_vote_or_the_holder_sets_the_door() {
    let chain = chain();
    let open = Op::Door {
        door: Some(Door {
            roles: vec![PORT.into()],
            welcome: None,
        }),
    };
    assert_eq!(code_of(submit(&chain, USER, &open)), code::UNAUTHORIZED);
    vote(&chain, &open).unwrap();
}

pub(super) fn confirming(chain: &MockChain, built: &Built) -> Result<Vec<u8>, Error> {
    let confirm = Op::Confirm {
        link: LINK,
        peer: THERE_LINK,
        header: built.header.clone(),
        opened: built.opened.clone(),
    };
    submit(chain, STRANGER, &confirm)
}

pub(super) fn confirmed(opened: Opened) -> Built {
    let epoch = Epoch {
        opened: Some(opened),
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    there(vec![epoch]).pop().expect("one epoch was built")
}

#[test]
fn a_link_opened_without_a_peer_is_confirmed_by_the_other_ends_proof_and_then_sends() {
    let chain = chain();
    vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    let built = confirmed(opened_here(Some(LINK)));
    confirming(&chain, &built).unwrap();
    let link = link_of(&chain, LINK).expect("the link stays");
    assert_eq!(
        (link.peer, link.header),
        (Some(THERE_LINK), Some(built.height))
    );
    let pinned: Opened = abi::decode(&raw(&chain, &opened_key(LINK)).unwrap()).unwrap();
    assert_eq!(pinned.peer, Some(THERE_LINK));
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: Vec::new(),
        deadline: None,
    };
    submit(&chain, USER, &send).unwrap();
    assert_eq!(code_of(confirming(&chain, &built)), code::ALREADY_EXISTS);
}

#[test]
fn a_confirm_whose_other_end_names_no_peer_or_another_is_refused() {
    let chain = chain();
    vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    for opened in [opened_here(None), opened_here(Some(LINK + 1))] {
        let built = confirmed(opened);
        assert_eq!(code_of(confirming(&chain, &built)), code::INVALID_INPUT);
    }
    assert_eq!(link_of(&chain, LINK).and_then(|link| link.peer), None);
}

#[test]
fn a_confirm_naming_a_peer_paired_here_before_is_refused() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let unpaired: LinkId =
        abi::decode(&vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap()).unwrap();
    let confirm = Op::Confirm {
        link: unpaired,
        peer: THERE_LINK,
        header: confirmed(opened_here(Some(unpaired))).header,
        opened: confirmed(opened_here(Some(unpaired))).opened,
    };
    assert_eq!(
        code_of(submit(&chain, STRANGER, &confirm)),
        code::ALREADY_EXISTS
    );
}

pub(super) fn relay(chain: &MockChain) -> MockHost {
    let relay = MockHost::default();
    let crosspond = chain.host(PROGRAM).clone();
    let scanned: ::program::Sibling = Box::new(move |_, request| {
        let scan: abi::Scan = abi::decode(request).expect("the relay asks a scan of rows");
        let rows = crosspond
            .borrow()
            .state
            .iter()
            .filter(|(key, _)| scan.admits(key))
            .map(|(key, value)| abi::role::halo::Row {
                key: key.clone(),
                value: value.clone(),
            })
            .collect();
        Ok(abi::encode(&abi::role::halo::Rows { rows, next: None }))
    });
    relay.borrow_mut().siblings.insert(PROGRAM.into(), scanned);
    relay.borrow_mut().verifier = Some(Box::new(verify));
    relay
}

pub(super) fn admits(
    chain: &MockChain,
    op: &Op,
    ours: &[[u8; 32]],
) -> Result<crate::placed::Taking, Error> {
    let relay = relay(chain);
    let ctx = relay.query(MockHost::env("relay"));
    let ours: Vec<Vec<u8>> = ours.iter().map(|key| key.to_vec()).collect();
    crate::placed::admits(&ctx, PROGRAM, op.clone(), &ours)
}

pub(super) fn refused_alike(chain: &MockChain, op: &Op) {
    let relayed = admits(chain, op, &[ADA, BO]).expect_err("the relay refuses it");
    let chained = submit(chain, STRANGER, op).expect_err("crosspond refuses it");
    assert_eq!(
        (relayed.code, relayed.message),
        (chained.code, chained.message)
    );
}

#[test]
fn the_relay_admits_the_join_crosspond_takes_and_not_its_pairing_again() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    let op = join_op(&built, joining(), built.opened.clone(), joining_relays());
    admits(&chain, &op, &[ADA, BO]).unwrap();
    submit(&chain, STRANGER, &op).unwrap();
    refused_alike(&chain, &op);
    assert_eq!(link_of(&chain, LINK + 1), None);
}

#[test]
fn the_relay_refuses_each_join_crosspond_refuses_and_for_the_same_reason() {
    let chain = chain();
    let built = built(Vec::new());
    refused_alike(
        &chain,
        &join_op(&built, joining(), built.opened.clone(), joining_relays()),
    );
    door(&chain, Some(&[PORT]));
    let squatted = vec![Relay {
        key: vec![9; 32],
        at: "relay.squatter.example:9100".into(),
    }];
    let refusals = [
        join_op(&built, ELSEWHERE, built.opened.clone(), joining_relays()),
        join_op(&built, joining(), built.relays.clone(), joining_relays()),
        join_op(&built, joining(), built.opened.clone(), Vec::new()),
        join_op(&built, joining(), built.opened.clone(), squatted),
    ];
    for op in &refusals {
        refused_alike(&chain, op);
    }
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn the_relay_refuses_a_join_pinning_other_validators_than_its_newest_close_names() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    let op = join_op(&built, joining(), built.opened.clone(), joining_relays());
    let why = admits(&chain, &op, &[ADA]).unwrap_err().message;
    assert!(
        why.contains("pinning this network's own validators"),
        "{why}"
    );
    submit(&chain, STRANGER, &op).unwrap();
}

#[test]
fn a_joined_link_trusts_from_the_block_its_join_header_was_signed_in() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    join(&chain, &built).unwrap();
    let trust = ask(&chain, &Query::Trust { link: LINK }, |reply| match reply {
        Reply::Trust(trust) => Some(trust),
        _ => None,
    });
    let since = trust.and_then(|trust| trust.since);
    assert_eq!(since, Some(1_000 + EPOCH_LENGTH));
}

pub(super) struct Began {
    pub(super) network: NetworkId,
    pub(super) beginning: Beginning,
}

pub(super) fn began(version: Version, seeds: &[u64]) -> Began {
    let beginning = Beginning {
        epoch_length: EPOCH_LENGTH,
        ..beginning(version, seeds)
    };
    let block = Block::founded(THERE_NAME.as_bytes(), GENESIS, &beginning);
    Began {
        network: block.digest().0,
        beginning,
    }
}

fn founded_op(began: &Began, links: Vec<Header>, built: &Built) -> Op {
    Op::JoinFounded {
        network: began.network,
        name: THERE_NAME.into(),
        genesis: GENESIS,
        beginning: began.beginning.clone(),
        links,
        header: built.header.clone(),
        peer: THERE_LINK,
        opened: built.opened.clone(),
        halos: joining_relays(),
        halos_proof: built.relays.clone(),
    }
}

fn join_founded(
    chain: &MockChain,
    began: &Began,
    links: Vec<Header>,
    built: &Built,
) -> Result<Vec<u8>, Error> {
    submit(chain, STRANGER, &founded_op(began, links, built))
}

fn standing(seeds: &[u64]) -> Epoch {
    Epoch {
        lows: vec![(THERE_LINK, 2)],
        ..Epoch::seated(seeds, Vec::new())
    }
}

fn founded_before_ids_named_anything() -> NetworkId {
    let parent = sha256(THERE_NAME.as_bytes());
    let block = [
        commonware_codec::varint::UInt(0u64).encode().as_ref(),
        parent.as_slice(),
        commonware_codec::varint::UInt(GENESIS).encode().as_ref(),
        commonware_codec::varint::UInt(0u32).encode().as_ref(),
    ]
    .concat();
    sha256(&block)
}

#[test]
fn a_network_whose_id_names_no_validators_is_linked_by_the_vote_alone() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let built = built(Vec::new());
    let mut unnamed = vec![Op::Join {
        network: founded_before_ids_named_anything(),
        name: THERE_NAME.into(),
        genesis: GENESIS,
        epoch_length: EPOCH_LENGTH,
        header: built.header.clone(),
        peer: THERE_LINK,
        opened: built.opened.clone(),
        halos: joining_relays(),
        halos_proof: built.relays.clone(),
    }];
    for version in [Version::First, Version::Stowed] {
        let Began { network, beginning } = began(version, &[1, 2, 3]);
        unnamed.push(Op::JoinFounded {
            network,
            name: THERE_NAME.into(),
            genesis: GENESIS,
            beginning,
            links: Vec::new(),
            header: built.header.clone(),
            peer: THERE_LINK,
            opened: built.opened.clone(),
            halos: joining_relays(),
            halos_proof: built.relays.clone(),
        });
    }
    for op in &unnamed {
        let refusal = submit(&chain, STRANGER, op).expect_err("the id proves no validators");
        assert_eq!(refusal.code, code::UNAUTHORIZED, "{}", refusal.message);
        refused_alike(&chain, op);
    }
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn no_other_validators_join_under_an_id_that_names_its_first_ones() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let real = began(Version::Rooted, &[1, 2, 3]);
    let theirs = began(Version::Rooted, &[7, 8, 9]);
    let impostor = there(vec![standing(&[7, 8, 9])]).pop().expect("one epoch");
    join_founded(&chain, &real, Vec::new(), &impostor).unwrap_err();
    let posing = Began {
        network: real.network,
        beginning: theirs.beginning,
    };
    let why = refused(join_founded(&chain, &posing, Vec::new(), &impostor));
    assert!(why.contains("is not the genesis"), "{why}");
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn a_network_whose_first_validators_left_joins_through_the_headers_that_followed_them() {
    let chain = chain();
    door(&chain, Some(&[PORT]));
    let began = began(Version::Rooted, &[1]);
    let built = there(vec![standing(&[1, 4, 5]), standing(&[4, 5, 6])]);
    let [between, newest] = &built[..] else {
        panic!("two epochs were built");
    };
    join_founded(&chain, &began, Vec::new(), newest).unwrap_err();
    assert_eq!(link_of(&chain, LINK), None);
    let links = vec![between.header.clone()];
    join_founded(&chain, &began, links, newest).unwrap();
    let link = link_of(&chain, LINK).expect("the join wrote a link");
    assert_eq!(link.trusted, 2);
    assert_eq!(link.validators, sorted(&[4, 5, 6]));
}

const OTHER_PEER: LinkId = THERE_LINK + 1;

fn squatters() -> Vec<Relay> {
    vec![Relay {
        key: vec![9; 32],
        at: "relay.squatter.example:9100".into(),
    }]
}

/// The network's epochs from the first after its founding by validator 1, who left with the second.
fn since_founding(seated: &[&[u64]]) -> Vec<Built> {
    there(seated.iter().map(|seeds| standing(seeds)).collect())
}

fn headers(built: &[Built]) -> Vec<Header> {
    built.iter().map(|built| built.header.clone()).collect()
}

/// This network linked with one whose first validator left, trusting those of its second epoch.
fn linked_with_newer(chain: &MockChain) -> Began {
    door(chain, Some(&[PORT]));
    let began = began(Version::Rooted, &[1]);
    let built = since_founding(&[&[1, 4, 5], &[4, 5, 6]]);
    let [between, newest] = &built[..] else {
        panic!("two epochs were built");
    };
    join_founded(chain, &began, vec![between.header.clone()], newest).unwrap();
    assert_eq!(trusts(chain), (2, sorted(&[4, 5, 6])));
    began
}

fn trusts(chain: &MockChain) -> (u64, Vec<Vec<u8>>) {
    let link = link_of(chain, LINK).expect("the link stands");
    (link.trusted, link.validators)
}

/// `op` as the network's `peer`, proven by `opened`, and relayed by `halos`.
fn over(op: Op, other: LinkId, proof: &StateProof, by: Vec<Relay>) -> Op {
    let Op::JoinFounded {
        network,
        name,
        genesis,
        beginning,
        links,
        header,
        halos_proof,
        ..
    } = op
    else {
        panic!("a join of a network that is known by its id");
    };
    Op::JoinFounded {
        network,
        name,
        genesis,
        beginning,
        links,
        header,
        peer: other,
        opened: proof.clone(),
        halos: by,
        halos_proof,
    }
}

#[test]
fn whoever_kept_the_founding_keys_neither_moves_a_link_that_stands_nor_opens_another() {
    let chain = chain();
    let began = linked_with_newer(&chain);
    let forged = |seeds: &[u64]| Epoch {
        rows: vec![
            (halos_key(), abi::encode(&squatters())),
            (opened_key(OTHER_PEER), abi::encode(&opened_here(None))),
        ],
        ..standing(seeds)
    };
    let forged = there(vec![forged(&[1]), forged(&[1]), forged(&[1])]);
    let [earlier @ .., last] = &forged[..] else {
        panic!("three epochs were built");
    };
    let relays = raw(&chain, &relays_key(LINK));
    for links in [Vec::new(), headers(earlier)] {
        let op = founded_op(&began, links, last);
        for (peer, proof) in [(THERE_LINK, &last.opened), (OTHER_PEER, &last.rows[1])] {
            refused_alike(&chain, &over(op.clone(), peer, proof, squatters()));
        }
    }
    assert_eq!(trusts(&chain), (2, sorted(&[4, 5, 6])));
    assert_eq!(raw(&chain, &relays_key(LINK)), relays);
    assert_eq!(link_of(&chain, LINK + 1), None);
}

#[test]
fn a_join_over_a_link_that_stands_follows_from_whom_it_trusts_past_the_headers_before() {
    let chain = chain();
    let began = linked_with_newer(&chain);
    let built = since_founding(&[&[1, 4, 5], &[4, 5, 6], &[5, 6, 7], &[6, 7, 8]]);
    let [earlier @ .., newest] = &built[..] else {
        panic!("four epochs were built");
    };
    let unled = join_founded(&chain, &began, Vec::new(), newest);
    assert_eq!(code_of(unled), code::NOT_YET);
    join_founded(&chain, &began, headers(earlier), newest).unwrap();
    assert_eq!(trusts(&chain), (4, sorted(&[6, 7, 8])));
    assert_eq!(link_of(&chain, LINK + 1), None);
}

#[test]
fn another_link_to_a_network_that_stands_here_trusts_whom_the_first_does() {
    let chain = chain();
    let began = linked_with_newer(&chain);
    let newest = Epoch {
        rows: vec![(opened_key(OTHER_PEER), abi::encode(&opened_here(None)))],
        ..standing(&[4, 5, 6])
    };
    let built = there(vec![standing(&[1, 4, 5]), newest]);
    let [between, newest] = &built[..] else {
        panic!("two epochs were built");
    };
    let op = founded_op(&began, vec![between.header.clone()], newest);
    let op = over(op, OTHER_PEER, &newest.rows[0], joining_relays());
    submit(&chain, STRANGER, &op).unwrap();
    let link = link_of(&chain, LINK + 1).expect("the join wrote a second link");
    assert_eq!((link.peer, link.trusted), (Some(OTHER_PEER), 2));
    assert_eq!(link.validators, sorted(&[4, 5, 6]));
}

#[test]
fn a_join_that_proves_no_later_block_than_its_link_holds_is_refused() {
    let chain = chain();
    let began = linked_with_newer(&chain);
    let built = since_founding(&[&[1, 4, 5], &[4, 5, 6], &[5, 6, 7], &[6, 7, 8]]);
    let [_, _, third, fourth] = &built[..] else {
        panic!("four epochs were built");
    };
    super::header(&chain, third).unwrap();
    let held = founded_op(&began, Vec::new(), third);
    refused_alike(&chain, &held);
    assert_eq!(code_of(submit(&chain, STRANGER, &held)), code::STALE);
    super::header(&chain, fourth).unwrap();
    refused_alike(&chain, &held);
    assert_eq!(trusts(&chain), (4, sorted(&[6, 7, 8])));
}

#[test]
fn a_link_past_its_trust_period_takes_no_join_until_it_is_repinned() {
    let chain = chain();
    let began = linked_with_newer(&chain);
    let period = Some(10_000);
    vote(&chain, &Op::Period { link: LINK, period }).unwrap();
    chain.at(9, 1_000 + 2 * EPOCH_LENGTH + 10_001);
    let built = since_founding(&[&[1, 4, 5], &[4, 5, 6], &[4, 5, 7]]);
    let [earlier @ .., newest] = &built[..] else {
        panic!("three epochs were built");
    };
    let why = refused(join_founded(&chain, &began, headers(earlier), newest));
    assert!(why.contains("repin that link first"), "{why}");
    let repin = Op::Repin {
        link: LINK,
        epoch: 2,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[4, 5, 6]),
    };
    vote(&chain, &repin).unwrap();
    join_founded(&chain, &began, headers(earlier), newest).unwrap();
    assert_eq!(trusts(&chain), (3, sorted(&[4, 5, 7])));
}
