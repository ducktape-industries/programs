use super::*;

fn waiting() -> (MockChain, u64) {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PORT, vec![LINK]);
    let packets = vec![packet(1, &Note::Later("waits".into())), post(2)];
    let built = there(vec![Epoch::seated(&[1, 2, 3, 4], packets)])
        .pop()
        .expect("one epoch was built");
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven).unwrap();
    let (_, text) = posts(&chain).swap_remove(0);
    let message = text.trim_end_matches(" waits").parse().unwrap();
    (chain, message)
}

fn settles(
    chain: &MockChain,
    message: u64,
    result: Result<Vec<u8>, abi::Refusal>,
) -> Result<Vec<u8>, Error> {
    let note = Note::Settle(message, result);
    chain.submit(Origin::Signed(USER.to_vec()), BOARD, &note)
}

#[test]
fn a_packet_its_program_answers_later_is_settled_by_that_answer_and_holds_no_other() {
    let (chain, message) = waiting();
    assert_eq!(receipts(&chain, LINK, 0)[0].result, None);
    assert_eq!(settled_row(&chain, LINK, 1), None);
    assert!(settled_row(&chain, LINK, 2).is_some());
    let refused = abi::Refusal::new(code::UNAUTHORIZED, "the room is archived");
    settles(&chain, message, Err(refused.clone())).unwrap();
    assert_eq!(receipts(&chain, LINK, 0)[0].result, Some(Err(refused)));
    assert!(settled_row(&chain, LINK, 1).is_some());
    let again = settles(&chain, message, Ok(Vec::new()));
    assert_eq!(code_of(again), code::NOT_FOUND);
}

#[test]
fn only_the_program_the_packet_runs_in_settles_it() {
    let (chain, message) = waiting();
    let settle = Op::Settle {
        message,
        result: Ok(Vec::new()),
    };
    let by_a_key = submit(&chain, USER, &settle);
    assert_eq!(code_of(by_a_key), code::UNAUTHORIZED);
    let by_another = chain.submit(Origin::Program(PARKER.into()), PROGRAM, &settle);
    assert_eq!(code_of(by_another), code::UNAUTHORIZED);
    assert_eq!(receipts(&chain, LINK, 0)[0].result, None);
}

#[test]
fn an_answer_that_comes_after_the_link_closed_is_let_go() {
    let (chain, message) = waiting();
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    settles(&chain, message, Ok(Vec::new())).unwrap();
    assert_eq!(settled_row(&chain, LINK, 1), None);
}
