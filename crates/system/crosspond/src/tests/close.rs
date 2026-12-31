use super::join::{confirmed, confirming, relay};
use super::*;
use crate::state::WRITTEN_AT;

fn sent(chain: &MockChain, text: &str) -> u64 {
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post(text.into())),
        deadline: None,
    };
    abi::decode(&submit(chain, USER, &send).unwrap()).unwrap()
}

fn sent_for(chain: &MockChain, text: &str) -> u64 {
    let send = Op::SendFor {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post(text.into())),
        deadline: None,
        account: ALICE,
        told: Some(vec![2]),
    };
    let sent = chain
        .submit(Origin::Program(BOARD.into()), PROGRAM, &send)
        .unwrap();
    abi::decode(&sent).unwrap()
}

fn close(chain: &MockChain) {
    vote(chain, &Op::Close { link: LINK }).unwrap();
}

fn owed(chain: &MockChain) -> Vec<u64> {
    outbound(chain, LINK, 0)
        .iter()
        .map(|packet| packet.seq)
        .collect()
}

fn told(chain: &MockChain) -> Vec<String> {
    posts(chain).into_iter().map(|(_, text)| text).collect()
}

#[test]
fn closing_a_link_ends_every_packet_it_owes_and_tells_each_sender_once() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let seqs: Vec<u64> = ["one", "two", "three"]
        .iter()
        .map(|text| sent_for(&chain, text))
        .collect();
    close(&chain);
    assert!(owed(&chain).is_empty());
    for seq in &seqs {
        assert_eq!(status_of(&chain, LINK, *seq), Some(Status::Closed));
    }
    let each_once = [
        "delivered 1 false",
        "delivered 2 false",
        "delivered 3 false",
    ];
    assert_eq!(told(&chain), each_once);
    assert!(link_of(&chain, LINK).is_some_and(|link| link.closed));
    close(&chain);
    assert_eq!(told(&chain), each_once);
}

#[test]
fn a_close_ends_a_page_of_packets_a_block_until_none_is_owed() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let page = u64::from(MAX_PAGE);
    let page_len = usize::try_from(MAX_PAGE).unwrap();
    for n in 0..page + 2 {
        sent_for(&chain, &format!("note {n}"));
    }
    close(&chain);
    assert_eq!(owed(&chain), [page + 1, page + 2]);
    assert_eq!(status_of(&chain, LINK, page + 1), Some(Status::Pending));
    assert_eq!(told(&chain).len(), page_len);
    let height = chain.env(PROGRAM).height;
    chain.at(height + 2, 0);
    assert!(owed(&chain).is_empty());
    assert_eq!(status_of(&chain, LINK, page + 2), Some(Status::Closed));
    let kept = {
        let state = chain.host(PROGRAM).borrow();
        let statuses = |key: &&Vec<u8>| key.starts_with(b"statuses/");
        state.state.keys().filter(statuses).count()
    };
    assert_eq!(
        kept, page_len,
        "an account keeps its last page of ended packets"
    );
    assert_eq!(told(&chain).len(), page_len + 2);
}

#[test]
fn a_closed_link_leaves_every_port_and_no_port_takes_it_again() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    close(&chain);
    let ports = ask(&chain, &Query::Ports, |reply| match reply {
        Reply::Ports(ports) => Some(ports),
        _ => None,
    });
    assert!(ports.is_empty(), "{ports:?}");
    let again = Op::Port {
        role: PORT.into(),
        from: vec![LINK],
    };
    assert_eq!(code_of(vote(&chain, &again)), code::WRONG_STATE);
}

#[test]
fn a_closed_link_takes_no_send_and_a_packet_sent_without_told_tells_no_one() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let seq = sent(&chain, "one");
    close(&chain);
    assert_eq!(status_of(&chain, LINK, seq), Some(Status::Closed));
    assert!(told(&chain).is_empty());
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post("two".into())),
        deadline: None,
    };
    assert_eq!(code_of(submit(&chain, USER, &send)), code::WRONG_STATE);
    assert!(owed(&chain).is_empty());
}

#[test]
fn outbound_answers_a_page_at_a_time_and_the_relay_reads_the_same_pages() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    for text in ["one", "two", "three", "four", "five"] {
        sent(&chain, text);
    }
    let relay = relay(&chain);
    let ctx = relay.query(MockHost::env("relay"));
    let pages = [
        (0, Some(2), vec![1, 2], Some(2)),
        (2, Some(2), vec![3, 4], Some(4)),
        (4, Some(2), vec![5], None),
        (0, None, vec![1, 2, 3, 4, 5], None),
        (0, Some(0), vec![1], Some(1)),
    ];
    for (after, limit, seqs, next) in pages {
        let (asked, asked_next) = outbound_page(&chain, LINK, after, limit);
        let asked: Vec<u64> = asked.iter().map(|packet| packet.seq).collect();
        assert_eq!(
            (asked, asked_next),
            (seqs.clone(), next),
            "{after} {limit:?}"
        );
        let (read, read_next) = crate::placed::outbound(&ctx, PROGRAM, LINK, after, limit).unwrap();
        let read: Vec<u64> = read.iter().map(|packet| packet.seq).collect();
        assert_eq!((read, read_next), (seqs, next), "placed {after} {limit:?}");
    }
}

#[test]
fn a_program_that_watched_a_link_is_told_once_when_it_closes_with_its_newest_op() {
    const PROTOCOL: &str = "crosspond/board";
    let roles: Roles = (roles().iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(PROTOCOL.to_owned(), BOARD.to_owned())])
        .collect();
    let chain = chain_with(roles);
    open(&chain, &[1, 2, 3, 4]);
    let watch = |by: Origin, port: &str, text: &str| {
        let op = Op::Watch {
            link: LINK,
            port: port.into(),
            told: abi::encode(&Note::Post(text.into())),
        };
        chain.submit(by, PROGRAM, &op)
    };
    let board = || Origin::Program(BOARD.into());
    let stranger = watch(Origin::Program(PARKER.into()), PROTOCOL, "not mine");
    assert_eq!(code_of(stranger), code::UNAUTHORIZED);
    watch(board(), PROTOCOL, "an older watch").unwrap();
    watch(board(), PROTOCOL, "the link closed").unwrap();
    close(&chain);
    assert_eq!(told(&chain), ["the link closed"]);
    submit(&chain, STRANGER, &Op::End { link: LINK }).unwrap();
    assert_eq!(told(&chain), ["the link closed"]);
    let late = watch(board(), PROTOCOL, "too late");
    assert_eq!(code_of(late), code::WRONG_STATE);
}

fn elsewhere(chain: &MockChain, peer: Option<LinkId>) -> LinkId {
    let open = open_op(ELSEWHERE, "elsewhere", EPOCH_LENGTH, seat_keys(&[2]), peer);
    abi::decode(&vote(chain, &open).unwrap()).unwrap()
}

fn closed_of<const N: usize>(chain: &MockChain, links: [LinkId; N]) -> [bool; N] {
    links.map(|link| link_of(chain, link).is_some_and(|link| link.closed))
}

fn untold(
    chain: &MockChain,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> (Vec<LinkId>, Option<LinkId>) {
    ask(
        chain,
        &Query::Untold { after, limit },
        |reply| match reply {
            Reply::Linked { links, next } => Some((links, next)),
            _ => None,
        },
    )
}

fn the_door(chain: &MockChain) -> Option<Door> {
    ask(chain, &Query::Door, |reply| match reply {
        Reply::Door(door) => Some(door),
        _ => None,
    })
}

#[test]
fn one_op_shuts_the_door_and_closes_every_link_one_a_block() {
    let chain = chain();
    let links = [
        open(&chain, &[1, 2, 3, 4]),
        elsewhere(&chain, Some(9)),
        elsewhere(&chain, None),
    ];
    let door = Door {
        roles: vec![PORT.into()],
        welcome: None,
    };
    vote(&chain, &Op::Door { door: Some(door) }).unwrap();
    let stranger = submit(&chain, STRANGER, &Op::CloseAll);
    assert_eq!(code_of(stranger), code::UNAUTHORIZED);
    assert!(the_door(&chain).is_some());
    vote(&chain, &Op::CloseAll).unwrap();
    assert_eq!(the_door(&chain), None);
    assert_eq!(closed_of(&chain, links), [true, false, false]);
    let height = chain.env(PROGRAM).height;
    chain.at(height + 2, 0);
    assert_eq!(closed_of(&chain, links), [true, true, false]);
    chain.at(height + 3, 0);
    assert_eq!(closed_of(&chain, links), [true; 3]);
    vote(&chain, &Op::CloseAll).unwrap();
    let later = elsewhere(&chain, None);
    let height = chain.env(PROGRAM).height;
    chain.at(height + 2, 0);
    assert_eq!(
        closed_of(&chain, [later]),
        [false],
        "nothing is booked once none is open"
    );
}

#[test]
fn a_link_closed_here_is_untold_until_its_other_end_proves_it_closed() {
    let chain = chain();
    let first = open(&chain, &[1, 2, 3, 4]);
    let second = elsewhere(&chain, Some(9));
    elsewhere(&chain, None);
    assert_eq!(untold(&chain, None, None), (Vec::new(), None));
    vote(&chain, &Op::CloseAll).unwrap();
    let height = chain.env(PROGRAM).height;
    chain.at(height + 3, 0);
    let paired = vec![first, second];
    let can_be_confirmed = |link| {
        let row = opened_key(link);
        [WRITTEN_AT.key(&row), row].map(|kept| raw(&chain, &kept).is_some())
    };
    assert_eq!(can_be_confirmed(first), [true, true]);
    assert_eq!(untold(&chain, None, None), (paired, None));
    assert_eq!(untold(&chain, None, Some(1)), (vec![first], Some(first)));
    assert_eq!(untold(&chain, Some(first), Some(1)), (vec![second], None));
    let closes = Epoch {
        rows: vec![(crate::closed_key(THERE_LINK), Vec::new())],
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![closes]).remove(0);
    let there_too = Op::Closed {
        link: first,
        height: built.height,
        header: Some(built.header),
        proof: built.rows[0].clone(),
    };
    submit(&chain, STRANGER, &there_too).unwrap();
    assert_eq!(untold(&chain, None, None), (vec![second], None));
    assert_eq!(can_be_confirmed(first), [false, false]);
    spoken_for(&chain);
    let unreached = Op::Stuck {
        link: second,
        way: Way::Writing,
        why: Some("no relay was reached".into()),
    };
    submit(&chain, &[0x0f; 32], &unreached).unwrap();
    assert!(link_of(&chain, second).unwrap().refused.is_some());
    let nobody_left = Op::Relays {
        link: second,
        relays: Vec::new(),
    };
    vote(&chain, &nobody_left).unwrap();
    assert_eq!(untold(&chain, None, None), (Vec::new(), None));
    assert_eq!(link_of(&chain, second).unwrap().refused, None);
}

fn closed_before_its_other_end_was_known(chain: &MockChain) {
    vote(chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    let relays = Op::Relays {
        link: LINK,
        relays: joining_relays(),
    };
    vote(chain, &relays).unwrap();
    close(chain);
}

#[test]
fn a_link_closed_before_its_other_end_was_known_is_proven_closed_once_that_end_is() {
    let chain = chain();
    closed_before_its_other_end_was_known(&chain);
    assert_eq!(untold(&chain, None, None), (vec![LINK], None));
    assert_eq!(raw(&chain, &opened_key(LINK)), None, "nobody joins by it");
    assert_eq!(raw(&chain, &crate::closed_key(LINK)), None);
    confirming(&chain, &confirmed(opened_here(Some(LINK)))).unwrap();
    let link = link_of(&chain, LINK).unwrap();
    assert_eq!((link.closed, link.peer), (true, Some(THERE_LINK)));
    assert!(raw(&chain, &crate::closed_key(LINK)).is_some());
    assert_eq!(untold(&chain, None, None), (vec![LINK], None));
}

#[test]
fn a_closed_link_no_other_is_paired_with_is_told_to_nobody_until_somebody_writes_over_it() {
    let chain = chain();
    spoken_for(&chain);
    closed_before_its_other_end_was_known(&chain);
    let unpaired = Op::Unpaired { link: LINK };
    let end = Op::End { link: LINK };
    let stranger = submit(&chain, STRANGER, &unpaired);
    assert_eq!(code_of(stranger), code::UNAUTHORIZED);
    submit(&chain, &[0x0f; 32], &unpaired).unwrap();
    assert_eq!(untold(&chain, None, None), (Vec::new(), None));
    submit(&chain, STRANGER, &end).unwrap();
    assert_eq!(untold(&chain, None, None), (vec![LINK], None));
    let nobody_to_ask = Op::Relays {
        link: LINK,
        relays: Vec::new(),
    };
    vote(&chain, &nobody_to_ask).unwrap();
    submit(&chain, STRANGER, &end).unwrap();
    assert_eq!(untold(&chain, None, None), (Vec::new(), None));
}

#[test]
fn only_a_closed_link_whose_other_end_is_unknown_is_said_to_be_paired_with_none() {
    let chain = chain();
    spoken_for(&chain);
    open(&chain, &[1, 2, 3, 4]);
    let unpaired = || submit(&chain, &[0x0f; 32], &Op::Unpaired { link: LINK });
    assert_eq!(code_of(unpaired()), code::WRONG_STATE);
    close(&chain);
    assert_eq!(code_of(unpaired()), code::WRONG_STATE);
    assert_eq!(untold(&chain, None, None), (vec![LINK], None));
}

#[test]
fn a_link_an_earlier_build_closed_with_no_row_that_says_so_is_ended_by_the_walk() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    close(&chain);
    let said = [crate::closed_key(LINK), crate::state::UNTOLD.key(&LINK)];
    let host = chain.host(PROGRAM);
    host.attempt(|| {
        let ctx = host.exec(chain.env(PROGRAM));
        said.iter().for_each(|row| ctx.delete(row.clone()));
        Ok::<(), Error>(())
    })
    .unwrap();
    moves::walked(|| host.exec(chain.env(PROGRAM)), crate::upgrade::MOVES);
    assert!(said.iter().all(|row| raw(&chain, row).is_some()));
    assert_eq!(untold(&chain, None, None), (vec![LINK], None));
}
