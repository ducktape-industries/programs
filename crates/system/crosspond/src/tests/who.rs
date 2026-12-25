use super::*;

fn votes() -> [Op; 6] {
    [
        opening(&[1, 2, 3, 4], Some(THERE_LINK)),
        Op::Repin {
            link: LINK,
            epoch: 0,
            kind: CertificateKind::Ed25519SimplexFinalize,
            validators: seat_keys(&[5, 6, 7, 8]),
        },
        Op::Port {
            role: PORT.into(),
            from: vec![LINK],
        },
        Op::Relays {
            link: LINK,
            relays: vec![Relay {
                key: vec![5; 32],
                at: "relay.there:9100".into(),
            }],
        },
        Op::Period {
            link: LINK,
            period: Some(1_000),
        },
        Op::Close { link: LINK },
    ]
}

fn send() -> Op {
    Op::Send {
        to: LINK,
        port: PORT.into(),
        op: abi::encode(&Note::Post("hi".into())),
        deadline: None,
    }
}

fn send_for(port: &str, account: AccountNumber) -> Op {
    Op::SendFor {
        to: LINK,
        port: port.into(),
        op: abi::encode(&Note::Post("hi".into())),
        deadline: None,
        account,
        told: None,
    }
}

#[test]
fn only_the_validators_vote_opens_repins_closes_and_sets_ports() {
    let chain = chain();
    for op in &votes() {
        assert_eq!(code_of(submit(&chain, USER, op)), code::UNAUTHORIZED);
        let by_board = chain.submit(Origin::Program(BOARD.into()), PROGRAM, op);
        assert_eq!(code_of(by_board), code::UNAUTHORIZED);
    }
    for op in &votes() {
        vote(&chain, op).unwrap();
    }
}

#[test]
fn a_refused_steward_op_names_whom_to_ask_and_how() {
    let chain = chain();
    let close = Op::Close { link: 1 };
    let of_the_vote = submit(&chain, USER, &close).unwrap_err().message;
    assert!(
        of_the_vote.contains("as a vote of the role crosspond"),
        "{of_the_vote}"
    );
    let to_alice = Op::Hold {
        holder: Holder::Account(ALICE),
    };
    vote(&chain, &to_alice).unwrap();
    let of_alice = submit(&chain, STRANGER, &close).unwrap_err().message;
    assert!(
        of_alice.contains(&format!("only account {ALICE}")),
        "{of_alice}"
    );
}

fn holder(chain: &MockChain) -> Holder {
    let Reply::Holder(holder) = chain.query(PROGRAM, &Query::Holder).unwrap() else {
        panic!("Holder answers the holder");
    };
    holder
}

#[test]
fn the_holder_the_vote_names_opens_repins_closes_and_sets_ports_until_the_vote_takes_it_back() {
    let chain = chain();
    assert_eq!(holder(&chain), Holder::Vote);
    let to_alice = Op::Hold {
        holder: Holder::Account(ALICE),
    };
    assert_eq!(code_of(submit(&chain, USER, &to_alice)), code::UNAUTHORIZED);
    let nobody = Op::Hold {
        holder: Holder::Accounts(Vec::new()),
    };
    assert_eq!(code_of(vote(&chain, &nobody)), code::INVALID_INPUT);
    vote(&chain, &to_alice).unwrap();
    assert_eq!(holder(&chain), Holder::Account(ALICE));
    for op in &votes() {
        assert_eq!(code_of(submit(&chain, STRANGER, op)), code::UNAUTHORIZED);
        submit(&chain, USER, op).unwrap();
    }
    let back = Op::Hold {
        holder: Holder::Vote,
    };
    assert_eq!(code_of(submit(&chain, USER, &back)), code::UNAUTHORIZED);
    vote(&chain, &back).unwrap();
    let [.., close] = votes();
    assert_eq!(code_of(submit(&chain, USER, &close)), code::UNAUTHORIZED);
    vote(&chain, &close).unwrap();
}

#[test]
fn send_takes_the_senders_account_and_refuses_a_keyless_sender() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    assert_eq!(
        code_of(submit(&chain, STRANGER, &send())),
        code::UNAUTHORIZED
    );
    submit(&chain, USER, &send()).unwrap();
    let [sent] = &outbound(&chain, LINK, 0)[..] else {
        panic!("one packet is owed");
    };
    assert_eq!((sent.from, sent.via.as_deref()), (ALICE, None));
}

#[test]
fn send_for_comes_only_from_the_program_bound_to_the_ports_role() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let board = Origin::Program(BOARD.into());
    let unbound = chain.submit(board.clone(), PROGRAM, &send_for("forge", ALICE));
    assert_eq!(code_of(unbound), code::UNAUTHORIZED);
    let other = chain.submit(
        Origin::Program(PARKER.into()),
        PROGRAM,
        &send_for(PORT, ALICE),
    );
    assert_eq!(code_of(other), code::UNAUTHORIZED);
    assert_eq!(
        code_of(submit(&chain, USER, &send_for(PORT, ALICE))),
        code::UNAUTHORIZED
    );
    chain
        .submit(board, PROGRAM, &send_for(PORT, ALICE))
        .unwrap();
    let [sent] = &outbound(&chain, LINK, 0)[..] else {
        panic!("one packet is owed");
    };
    let fields = (sent.from, sent.via.as_deref(), sent.name.as_str());
    assert_eq!(fields, (ALICE, Some(PORT), "alice"));
}

#[test]
fn an_account_another_network_issued_sends_over_no_link() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let board = Origin::Program(BOARD.into());
    let afar = identity_contract::FOREIGN | 1;
    let sent = chain.submit(board, PROGRAM, &send_for(PORT, afar));
    assert_eq!(code_of(sent), code::UNAUTHORIZED);
    assert!(outbound(&chain, LINK, 0).is_empty());
}

#[test]
fn anyone_submits_a_header_or_a_delivery_and_the_checks_decide() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    let built = there(vec![Epoch::seated(&[1, 2, 3, 4], vec![post(1)])]);
    header(&chain, &built[0]).unwrap();
    deliver(&chain, 1, built[0].proven.clone()).unwrap();
    assert_eq!(posts(&chain).len(), 1);
}

#[test]
fn only_the_validators_vote_or_the_holder_opens_an_offered_link() {
    let chain = chain();
    let link = Op::Link { network: THERE };
    assert_eq!(code_of(submit(&chain, USER, &link)), code::UNAUTHORIZED);
    assert_eq!(code_of(vote(&chain, &link)), code::NOT_FOUND);
}
