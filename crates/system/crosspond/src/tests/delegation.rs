use super::*;

fn delegation(seq: u64, port: &str, via: Option<&str>) -> Packet {
    Packet {
        port: port.into(),
        via: via.map(str::to_owned),
        ..packet(seq, &Note::Delegate)
    }
}

#[test]
fn a_receiving_program_can_require_the_proven_role_on_just_one_of_its_ports() {
    let roles = roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(PUSH.to_owned(), BOARD.to_owned())])
        .collect();
    let chain = chain_with(roles);
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    open_port(&chain, PUSH, vec![LINK]);
    let packets = vec![
        delegation(1, PUSH, None),
        delegation(2, PUSH, Some(PORT)),
        delegation(3, PORT, Some(PORT)),
        delegation(4, PORT, Some(PUSH)),
        delegation(5, PUSH, Some(PUSH)),
        post(6),
    ];
    let built = there(vec![Epoch::seated(&[1, 2, 3, 4], packets)])
        .pop()
        .unwrap();
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven).unwrap();
    let results = receipts(&chain, LINK, 0);
    for receipt in &results[..4] {
        let refusal = receipt.result.as_ref().unwrap().as_ref().unwrap_err();
        assert_eq!(refusal.reason, code::UNAUTHORIZED);
    }
    let output = results[4].result.as_ref().unwrap().as_ref().unwrap();
    let (link, message): (LinkId, u64) = abi::decode(output).unwrap();
    assert_eq!(link, LINK);
    let after = Query::Delegated {
        message,
        port: PUSH.into(),
    };
    let reply: Reply = chain.query(PROGRAM, &after).unwrap();
    assert_eq!(reply, Reply::Delegated(None));
    assert_eq!(results[5].result, Some(Ok(b"post 6".to_vec())));
}

#[test]
fn no_direct_op_is_a_delegation() {
    let chain = chain();
    for origin in [
        Origin::Signed(USER.to_vec()),
        Origin::Program(PROGRAM.into()),
    ] {
        let result = chain.submit(origin, BOARD, &Note::Delegate);
        assert_eq!(code_of(result), code::UNAUTHORIZED);
    }
}
