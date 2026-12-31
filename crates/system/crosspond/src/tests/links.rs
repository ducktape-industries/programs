use super::*;

fn chain() -> MockChain {
    let chain = super::chain();
    spoken_for(&chain);
    chain
}

fn trusted_link(validators: &[u64], trusted: u64, next: (u64, u64), closed: bool) -> Link {
    Link {
        network: THERE,
        peer: Some(THERE_LINK),
        name: THERE_NAME.into(),
        epoch_length: EPOCH_LENGTH,
        trusted,
        header: None,
        next_in: next.0,
        next_out: next.1,
        refused: None,
        closed,
        validators: {
            let mut keys = seat_keys(validators);
            keys.sort();
            keys
        },
    }
}

#[test]
fn open_pins_the_trusted_set_and_answers_a_new_handle_each_time() {
    let chain = chain();
    assert_eq!(open(&chain, &[1, 2, 3, 4]), LINK);
    let expected = trusted_link(&[1, 2, 3, 4], 0, (1, 1), false);
    assert_eq!(link_of(&chain, LINK), Some(expected.clone()));
    let unpaired = vote(&chain, &opening(&[9], None)).unwrap();
    let second: LinkId = abi::decode(&unpaired).unwrap();
    assert_eq!(second, LINK + 1);
    assert_eq!(link_of(&chain, second).and_then(|link| link.peer), None);
    assert_eq!(link_of(&chain, LINK), Some(expected));
}

#[test]
fn open_pins_its_opened_row_for_the_other_end_to_prove() {
    let chain = chain();
    let link = open(&chain, &[1, 2, 3, 4]);
    let row = raw(&chain, &opened_key(link)).expect("the link pins its opened row");
    let opened: Opened = abi::decode(&row).unwrap();
    let mut keys = seat_keys(&[1, 2, 3, 4]);
    keys.sort();
    let pinned = Opened {
        network: THERE,
        peer: Some(THERE_LINK),
        validators: sha256(&abi::encode(&keys)),
    };
    assert_eq!(opened, pinned);
    vote(&chain, &Op::Close { link }).unwrap();
    assert_eq!(raw(&chain, &opened_key(link)), Some(row));
}

#[test]
fn a_peer_link_pairs_once_under_the_keys_it_pins() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let again = opening(&[1, 2, 3, 4], Some(THERE_LINK));
    assert_eq!(code_of(vote(&chain, &again)), code::ALREADY_EXISTS);
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert_eq!(code_of(vote(&chain, &again)), code::ALREADY_EXISTS);
    vote(&chain, &opening(&[9], Some(THERE_LINK))).unwrap();
    let elsewhere = open_op(
        ELSEWHERE,
        THERE_NAME,
        EPOCH_LENGTH,
        seat_keys(&[9]),
        Some(THERE_LINK),
    );
    vote(&chain, &elsewhere).unwrap();
}

#[test]
fn open_refuses_a_set_that_cannot_be_followed() {
    let chain = chain();
    let open = |epoch_length: u64, validators: Vec<Vec<u8>>| {
        open_op(THERE, THERE_NAME, epoch_length, validators, None)
    };
    let doubled = [seat_keys(&[1]), seat_keys(&[1])].concat();
    for refused in [
        open(EPOCH_LENGTH, Vec::new()),
        open(EPOCH_LENGTH, doubled),
        open(0, seat_keys(&[1])),
    ] {
        assert_eq!(code_of(vote(&chain, &refused)), code::INVALID_INPUT);
    }
    assert_eq!(link_of(&chain, LINK), None);
}

#[test]
fn repin_and_close_name_a_link() {
    let chain = chain();
    let repin = Op::Repin {
        link: LINK,
        epoch: 2,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[5]),
    };
    assert_eq!(code_of(vote(&chain, &repin)), code::NOT_FOUND);
    let close = Op::Close { link: LINK };
    assert_eq!(code_of(vote(&chain, &close)), code::NOT_FOUND);
    open(&chain, &[1, 2, 3, 4]);
    vote(&chain, &repin).unwrap();
    assert_eq!(link_of(&chain, LINK).map(|link| link.trusted), Some(2));
}

#[test]
fn a_closed_link_takes_no_send_or_delivery_and_a_header_only_until_its_other_end_closed_too() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    let closes = Epoch {
        rows: vec![(crate::closed_key(THERE_LINK), Vec::new())],
        ..Epoch::seated(&[1, 2, 3, 4], vec![post(1)])
    };
    let later = Epoch::seated(&[1, 2, 3, 4], Vec::new());
    let built = there(vec![closes, later]);
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let closed = trusted_link(&[1, 2, 3, 4], 0, (1, 1), true);
    assert_eq!(link_of(&chain, LINK), Some(closed));
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: Vec::new(),
        deadline: None,
    };
    assert_eq!(code_of(submit(&chain, USER, &send)), code::WRONG_STATE);
    header(&chain, &built[0]).unwrap();
    let delivered = deliver(&chain, 1, built[0].proven.clone());
    assert_eq!(code_of(delivered), code::WRONG_STATE);
    assert!(posts(&chain).is_empty());
    let there_too = Op::Closed {
        link: LINK,
        height: built[0].height,
        header: None,
        proof: built[0].rows[0].clone(),
    };
    submit(&chain, STRANGER, &there_too).unwrap();
    assert_eq!(code_of(header(&chain, &built[1])), code::WRONG_STATE);
    let again = submit(&chain, STRANGER, &there_too);
    assert_eq!(code_of(again), code::WRONG_STATE);
    assert!(link_of(&chain, LINK).is_some_and(|link| link.closed));
}

#[test]
fn a_packet_taken_before_a_close_runs_on_no_later_link() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    let built = there(vec![Epoch::seated(&[1, 2, 3, 4], vec![post(1)])]);
    header(&chain, &built[0]).unwrap();
    deliver(&chain, 1, built[0].proven.clone()).unwrap();
    assert_eq!(posts(&chain).len(), 1);
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let replayed = vote(&chain, &opening(&[1, 2, 3, 4], Some(THERE_LINK)));
    assert_eq!(code_of(replayed), code::ALREADY_EXISTS);
    assert_eq!(posts(&chain).len(), 1);
}

#[test]
fn a_port_lists_the_links_it_takes_and_an_empty_list_closes_it() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let elsewhere = open_op(ELSEWHERE, "elsewhere", EPOCH_LENGTH, seat_keys(&[2]), None);
    vote(&chain, &elsewhere).unwrap();
    open_port(&chain, PORT, vec![LINK, LINK + 1, LINK]);
    let ports = |chain: &MockChain| {
        ask(chain, &Query::Ports, |reply| match reply {
            Reply::Ports(ports) => Some(ports),
            _ => None,
        })
    };
    let listed = BTreeMap::from([(PORT.to_owned(), vec![LINK, LINK + 1])]);
    assert_eq!(ports(&chain), listed);
    open_port(&chain, PORT, Vec::new());
    assert!(ports(&chain).is_empty());
}

fn relays_page(
    chain: &MockChain,
    after: Option<LinkId>,
    limit: u32,
) -> (Vec<(LinkId, Vec<Relay>)>, Option<LinkId>) {
    let asked = Query::Relays {
        after,
        limit: Some(limit),
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Relays { relays, next } => Some((relays, next)),
        _ => None,
    })
}

#[test]
fn a_links_relays_are_kept_sorted_once_each_paged_by_link_and_an_empty_list_removes_them() {
    let chain = chain();
    let first = open(&chain, &[1]);
    let second: LinkId = abi::decode(&vote(&chain, &opening(&[2], None)).unwrap()).unwrap();
    let named = Op::Relays {
        link: first,
        relays: vec![relay(9, "b:1"), relay(2, "a:1"), relay(9, "c:1")],
    };
    vote(&chain, &named).unwrap();
    let other = Op::Relays {
        link: second,
        relays: vec![relay(4, "d:1")],
    };
    vote(&chain, &other).unwrap();
    let (page, next) = relays_page(&chain, None, 1);
    assert_eq!(page, vec![(first, vec![relay(2, "a:1"), relay(9, "b:1")])]);
    assert_eq!(next, Some(first));
    let (rest, _) = relays_page(&chain, next, 1);
    assert_eq!(rest, vec![(second, vec![relay(4, "d:1")])]);
    let cleared = Op::Relays {
        link: first,
        relays: Vec::new(),
    };
    vote(&chain, &cleared).unwrap();
    let (left, _) = relays_page(&chain, None, 8);
    assert_eq!(
        left.iter().map(|(link, _)| *link).collect::<Vec<_>>(),
        vec![second]
    );
}

#[test]
fn a_relay_without_a_node_key_is_refused_and_one_without_an_address_is_kept() {
    let chain = chain();
    open(&chain, &[1]);
    let unkeyed = vec![Relay {
        key: vec![1; 31],
        at: "a:1".into(),
    }];
    let named = Op::Relays {
        link: LINK,
        relays: unkeyed,
    };
    assert_eq!(code_of(vote(&chain, &named)), code::INVALID_INPUT);
    let dialing_out = Op::Relays {
        link: LINK,
        relays: vec![relay(1, "")],
    };
    vote(&chain, &dialing_out).unwrap();
    assert_eq!(
        relays_page(&chain, None, 8).0,
        vec![(LINK, vec![relay(1, "")])]
    );
}

fn halos_of(chain: &MockChain) -> Vec<Relay> {
    ask(chain, &Query::Halos, |reply| match reply {
        Reply::Halos(halos) => Some(halos),
        _ => None,
    })
}

#[test]
fn this_networks_halos_are_one_row_kept_sorted_once_each_by_the_steward_alone() {
    let chain = super::chain();
    for node in [2, 9] {
        rig::place(&chain, &[node; 32]);
    }
    assert_eq!(halos_of(&chain), Vec::new());
    let named = Op::Halos {
        halos: vec![relay(9, "b:1"), relay(2, ""), relay(9, "c:1")],
    };
    assert_eq!(
        code_of(submit(&chain, STRANGER, &named)),
        code::UNAUTHORIZED
    );
    vote(&chain, &named).unwrap();
    let kept = vec![relay(2, ""), relay(9, "b:1")];
    assert_eq!(halos_of(&chain), kept);
    assert_eq!(raw(&chain, &halos_key()), Some(abi::encode(&kept)));
}

fn linked(chain: &MockChain, name: &str) -> Vec<LinkId> {
    let asked = Query::Linked {
        name: name.into(),
        after: None,
        limit: None,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Linked { links, .. } => Some(links),
        _ => None,
    })
}

fn to(
    chain: &MockChain,
    network: NetworkId,
    after: Option<LinkId>,
) -> (Vec<LinkId>, Option<LinkId>) {
    let asked = Query::To {
        network,
        after,
        limit: Some(1),
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Linked { links, next } => Some((links, next)),
        _ => None,
    })
}

#[test]
fn home_is_this_networks_id_and_linked_names_every_link_opened_under_a_name() {
    let chain = chain();
    let home = ask(&chain, &Query::Home, |reply| match reply {
        Reply::Home(home) => Some(home),
        _ => None,
    });
    assert_eq!(home, HERE);
    assert!(linked(&chain, THERE_NAME).is_empty());
    open(&chain, &[1]);
    let namesake = open_op(ELSEWHERE, THERE_NAME, EPOCH_LENGTH, seat_keys(&[2]), None);
    vote(&chain, &namesake).unwrap();
    assert_eq!(linked(&chain, THERE_NAME), [LINK, LINK + 1]);
    assert!(linked(&chain, "ther").is_empty());
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert_eq!(linked(&chain, THERE_NAME), [LINK, LINK + 1]);
}

#[test]
fn to_pages_the_links_to_one_network() {
    let chain = chain();
    open(&chain, &[1]);
    let elsewhere = open_op(ELSEWHERE, THERE_NAME, EPOCH_LENGTH, seat_keys(&[2]), None);
    vote(&chain, &elsewhere).unwrap();
    vote(&chain, &opening(&[3], None)).unwrap();
    let (first, next) = to(&chain, THERE, None);
    assert_eq!((first, next), (vec![LINK], Some(LINK)));
    let (rest, _) = to(&chain, THERE, next);
    assert_eq!(rest, vec![LINK + 2]);
    assert_eq!(to(&chain, ELSEWHERE, None).0, vec![LINK + 1]);
}

#[test]
fn a_node_reads_a_link_and_the_links_to_a_network_as_carrier_reads() {
    use abi::carrier::{self, crosspond};
    let chain = chain();
    open(&chain, &[1]);
    let read = |read| {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        Crosspond::read(&ctx, carrier::Read::Crosspond(read)).unwrap()
    };
    let answer = carrier::Answer::Crosspond;
    assert_eq!(
        read(crosspond::Read::Link { link: LINK }),
        answer(crosspond::Answer::Link(link_of(&chain, LINK)))
    );
    assert!(link_of(&chain, LINK).is_some());
    assert_eq!(
        read(crosspond::Read::Link { link: LINK + 1 }),
        answer(crosspond::Answer::Link(None))
    );
    let to = crosspond::Read::To {
        network: THERE,
        after: None,
        limit: None,
    };
    assert_eq!(
        read(to),
        answer(crosspond::Answer::Linked {
            links: vec![LINK],
            next: None
        })
    );
}

#[test]
fn the_open_ports_are_answered_a_page_at_a_time() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    for role in ["board", "chat", "pages"] {
        open_port(&chain, role, vec![LINK]);
    }
    let page = |after: Option<&str>| {
        let after = after.map(str::to_owned);
        let limit = Some(2);
        ask(
            &chain,
            &Query::Ported { after, limit },
            |reply| match reply {
                Reply::Ported { ports, next } => Some((ports, next)),
                _ => None,
            },
        )
    };
    let (first, next) = page(None);
    let named: Vec<&str> = first.iter().map(|(role, _)| role.as_str()).collect();
    assert_eq!(named, ["board", "chat"]);
    assert_eq!(next.as_deref(), Some("chat"));
    let (last, next) = page(Some("chat"));
    assert_eq!(last, [("pages".to_owned(), vec![LINK])]);
    assert_eq!(next, None);
}

fn open_rows(chain: &MockChain) -> Vec<Vec<u8>> {
    let host = chain.host(PROGRAM);
    let rows = host.query(chain.env(PROGRAM));
    let rows = rows.scan(::program::Range::prefix("open-to/"));
    rows.into_iter().map(|row| row.key).collect()
}

#[test]
fn a_network_has_a_row_for_each_open_link_to_it_and_older_links_get_theirs_by_the_walk() {
    use crate::state::OPEN_TO;
    let chain = chain();
    let first = open(&chain, &[1]);
    let row = OPEN_TO.key(&(THERE, first));
    assert_eq!(open_rows(&chain), std::slice::from_ref(&row));
    let host = chain.host(PROGRAM);
    host.attempt(|| {
        let ctx = host.exec(chain.env(PROGRAM));
        ctx.delete(row.clone());
        ctx.delete(b"open-to-noted".to_vec());
        Ok::<(), Error>(())
    })
    .unwrap();
    moves::walked(|| host.exec(chain.env(PROGRAM)), crate::upgrade::MOVES);
    assert_eq!(open_rows(&chain), [row]);
    vote(&chain, &Op::Close { link: first }).unwrap();
    assert!(open_rows(&chain).is_empty());
}
