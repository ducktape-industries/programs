use crate::state::LINKS;

use super::*;

fn trusting(trusted: &[u64]) -> MockChain {
    let chain = chain();
    open(&chain, trusted);
    chain
}

fn epoch_of(seated: &[u64]) -> Built {
    there(vec![Epoch::seated(seated, Vec::new())])
        .pop()
        .expect("one epoch was built")
}

fn trust(chain: &MockChain) -> Option<(u64, Option<u64>)> {
    link_of(chain, LINK).map(|link| {
        let epoch_of_block = |height: u64| (height + 1) / EPOCH_LENGTH;
        (link.trusted, link.header.map(epoch_of_block))
    })
}

fn next_in(chain: &MockChain) -> Option<u64> {
    link_of(chain, LINK).map(|link| link.next_in)
}

#[test]
fn a_real_header_is_taken_and_moves_the_trust_to_its_epoch() {
    let chain = trusting(&[1, 2, 3, 4]);
    let built = epoch_of(&[1, 2, 3, 4]);
    header(&chain, &built).unwrap();
    assert_eq!(trust(&chain), Some((1, Some(1))));
    header(&chain, &built).unwrap();
    assert_eq!(trust(&chain), Some((1, Some(1))));
}

#[test]
fn a_header_of_a_certificate_kind_this_network_does_not_name_is_refused_and_leaves_the_link() {
    let chain = trusting(&[1, 2, 3, 4]);
    let built = epoch_of(&[1, 2, 3, 4]);
    let link = LINKS.key(&LINK);
    let before = raw(&chain, &link);
    let op = Op::Header {
        link: LINK,
        header: built.header.clone(),
    };
    let mut bytes = abi::encode(&op);
    let kind = 1 + std::mem::size_of::<LinkId>();
    assert_eq!(bytes[kind], CertificateKind::Ed25519SimplexFinalize as u8);
    bytes[kind] = 1;
    let refused = chain.submit_raw(Origin::Signed(STRANGER.to_vec()), PROGRAM, &bytes);
    let refused = refused.expect_err("an unknown certificate kind is refused");
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(
        refused.message.contains("did not decode"),
        "{}",
        refused.message
    );
    assert_eq!(raw(&chain, &link), before);
    assert_eq!(trust(&chain), Some((0, None)));
    header(&chain, &built).unwrap();
    assert_eq!(trust(&chain), Some((1, Some(1))));
}

#[test]
fn a_header_for_no_link_is_not_found() {
    let chain = chain();
    let built = epoch_of(&[1, 2, 3, 4]);
    assert_eq!(code_of(header(&chain, &built)), code::NOT_FOUND);
}

#[test]
fn a_certificate_over_another_block_is_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    let mut built = epoch_of(&[1, 2, 3, 4]);
    built.header.block.push(0);
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
    assert_eq!(trust(&chain), Some((0, None)));
}

#[test]
fn a_block_without_its_settled_record_is_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    let unsettled = Epoch {
        settled: false,
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![unsettled]).pop().unwrap();
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
    assert_eq!(trust(&chain), Some((0, None)));
}

#[test]
fn roots_the_block_does_not_settle_are_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    let mut built = epoch_of(&[1, 2, 3, 4]);
    built.header.roots[1].1.root.0[0] ^= 1;
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
    assert_eq!(trust(&chain), Some((0, None)));
}

#[test]
fn validators_the_proof_does_not_hold_are_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    let mut built = epoch_of(&[1, 2, 3, 4]);
    built.header.validators = seat_keys(&[4, 3, 2, 1]);
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
    assert_eq!(trust(&chain), Some((0, None)));
}

#[test]
fn a_quorum_short_of_the_new_set_is_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    let short = Epoch {
        signers: vec![1, 2],
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![short]).pop().unwrap();
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
    assert_eq!(trust(&chain), Some((0, None)));
}

#[test]
fn a_forged_signature_is_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    let mut built = epoch_of(&[1, 2, 3, 4]);
    let last = built.header.certificate.len() - 1;
    built.header.certificate[last] ^= 1;
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
    assert_eq!(trust(&chain), Some((0, None)));
}

#[test]
fn signers_holding_a_third_or_less_of_the_trusted_set_wait_for_the_epochs_between() {
    let under = trusting(&[1, 2, 3, 4]);
    assert_eq!(
        code_of(header(&under, &epoch_of(&[1, 5, 6, 7]))),
        code::NOT_YET
    );
    assert_eq!(trust(&under), Some((0, None)));
    let at = trusting(&[1, 2, 3]);
    assert_eq!(code_of(header(&at, &epoch_of(&[1, 5, 6]))), code::NOT_YET);
    assert_eq!(trust(&at), Some((0, None)));
    let over = trusting(&[1, 2, 3, 4]);
    header(&over, &epoch_of(&[1, 2, 5, 6])).unwrap();
    assert_eq!(trust(&over), Some((1, Some(1))));
}

#[test]
fn the_relay_skips_epochs_the_overlap_carries() {
    let built = there(vec![
        Epoch::seated(&[1, 2, 3, 5], Vec::new()),
        Epoch::seated(&[1, 2, 3, 6], Vec::new()),
    ]);
    let chain = trusting(&[1, 2, 3, 4]);
    header(&chain, &built[1]).unwrap();
    assert_eq!(trust(&chain), Some((2, Some(2))));
    assert_eq!(code_of(header(&chain, &built[0])), code::STALE);
}

#[test]
fn a_header_past_the_overlap_is_taken_after_the_epochs_between() {
    let built = there(vec![
        Epoch::seated(&[1, 2, 5, 6], Vec::new()),
        Epoch::seated(&[5, 6, 7, 8], Vec::new()),
    ]);
    let chain = trusting(&[1, 2, 3, 4]);
    assert_eq!(code_of(header(&chain, &built[1])), code::NOT_YET);
    header(&chain, &built[0]).unwrap();
    header(&chain, &built[1]).unwrap();
    assert_eq!(trust(&chain), Some((2, Some(2))));
}

#[test]
fn a_stalled_link_moves_again_once_the_vote_repins_it() {
    let chain = trusting(&[1, 2, 3, 4]);
    let rotated = epoch_of(&[5, 6, 7, 8]);
    assert_eq!(code_of(header(&chain, &rotated)), code::NOT_YET);
    let repin = Op::Repin {
        link: LINK,
        epoch: 0,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[5, 6, 7, 8]),
    };
    vote(&chain, &repin).unwrap();
    header(&chain, &rotated).unwrap();
    assert_eq!(trust(&chain), Some((1, Some(1))));
}

#[test]
fn a_block_outside_its_certificates_epoch_is_refused() {
    let chain = chain();
    let keys = seat_keys(&[1, 2, 3, 4]);
    let open = open_op(THERE, THERE_NAME, EPOCH_LENGTH + 1, keys, Some(THERE_LINK));
    vote(&chain, &open).unwrap();
    let built = epoch_of(&[1, 2, 3, 4]);
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
    assert_eq!(trust(&chain), Some((0, None)));
}

#[test]
fn a_certificate_from_a_network_of_another_name_is_refused() {
    let chain = chain();
    let keys = seat_keys(&[1, 2, 3, 4]);
    let open = open_op(THERE, "elsewhere", EPOCH_LENGTH, keys, Some(THERE_LINK));
    vote(&chain, &open).unwrap();
    let built = epoch_of(&[1, 2, 3, 4]);
    assert_eq!(code_of(header(&chain, &built)), code::INVALID_INPUT);
}

fn inside(at: u64) -> Built {
    let epoch = Epoch {
        at,
        ..Epoch::seated(&[1, 2, 3, 4], vec![post(1)])
    };
    there(vec![epoch]).pop().expect("one block was built")
}

fn held(chain: &MockChain) -> Option<u64> {
    link_of(chain, LINK).and_then(|link| link.header)
}

#[test]
fn a_later_block_of_the_same_epoch_moves_the_header_and_an_earlier_one_is_stale() {
    let chain = trusting(&[1, 2, 3, 4]);
    let opening = inside(0);
    let later = inside(2);
    header(&chain, &opening).unwrap();
    assert_eq!(held(&chain), Some(opening.height));
    header(&chain, &later).unwrap();
    assert_eq!(held(&chain), Some(later.height));
    assert_eq!(trust(&chain), Some((1, Some(1))));
    assert_eq!(code_of(header(&chain, &opening)), code::STALE);
    assert_eq!(held(&chain), Some(later.height));
}

#[test]
fn packets_prove_at_a_block_inside_an_epoch() {
    let chain = trusting(&[1, 2, 3, 4]);
    let later = inside(2);
    header(&chain, &later).unwrap();
    let unlanded = deliver_at(&chain, opening_of(1), None, later.proven.clone());
    assert_eq!(code_of(unlanded), code::STALE);
    deliver_at(&chain, later.height, None, later.proven).unwrap();
    assert_eq!(next_in(&chain), Some(2));
}

#[test]
fn a_block_past_the_last_height_of_its_certificates_epoch_is_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    assert_eq!(
        code_of(header(&chain, &inside(EPOCH_LENGTH))),
        code::INVALID_INPUT
    );
    assert_eq!(held(&chain), None);
}

#[test]
fn a_delivery_carrying_its_header_proves_after_a_later_header_landed() {
    let chain = trusting(&[1, 2, 3, 4]);
    let relayed = inside(1);
    let raced = inside(2);
    header(&chain, &raced).unwrap();
    let bare = deliver_at(&chain, relayed.height, None, relayed.proven.clone());
    assert_eq!(code_of(bare), code::STALE);
    deliver_carrying(&chain, &relayed, None, relayed.proven.clone()).unwrap();
    assert_eq!(next_in(&chain), Some(2));
    assert_eq!(
        held(&chain),
        Some(raced.height),
        "an earlier header proves its frame without moving the link"
    );
}

#[test]
fn an_empty_delivery_at_a_later_header_leaves_an_earlier_carried_one_provable() {
    let chain = trusting(&[1, 2, 3, 4]);
    let relayed = inside(1);
    let raced = inside(2);
    header(&chain, &relayed).unwrap();
    header(&chain, &raced).unwrap();
    deliver_at(&chain, raced.height, None, Vec::new()).unwrap();
    deliver_carrying(&chain, &relayed, None, relayed.proven.clone()).unwrap();
    assert_eq!(next_in(&chain), Some(2));
}

#[test]
fn a_carried_header_proving_another_height_than_the_frame_is_refused() {
    let chain = trusting(&[1, 2, 3, 4]);
    let relayed = inside(1);
    let raced = inside(2);
    let carried = deliver_under(
        &chain,
        relayed.height,
        Some(&raced.header),
        None,
        relayed.proven.clone(),
    );
    assert_eq!(code_of(carried), code::INVALID_INPUT);
    assert_eq!(held(&chain), None);
}

#[test]
fn a_first_delivery_may_carry_the_links_first_header() {
    let chain = trusting(&[1, 2, 3, 4]);
    let relayed = inside(1);
    deliver_carrying(&chain, &relayed, None, relayed.proven.clone()).unwrap();
    assert_eq!(held(&chain), Some(relayed.height));
}

fn trust_period(chain: &MockChain) -> Option<TrustPeriod> {
    ask(chain, &Query::Trust { link: LINK }, |reply| match reply {
        Reply::Trust(trust) => Some(trust),
        _ => None,
    })
}

fn bound(chain: &MockChain, period: Option<u64>) {
    vote(chain, &Op::Period { link: LINK, period }).unwrap();
}

#[test]
fn a_links_trust_counts_from_its_open_then_from_each_header_blocks_own_time() {
    let chain = trusting(&[1, 2, 3, 4]);
    let opened = TrustPeriod {
        period: None,
        since: Some(0),
    };
    assert_eq!(trust_period(&chain), Some(opened));
    chain.at(2, 50_000);
    header(&chain, &epoch_of(&[1, 2, 3, 4])).unwrap();
    let signed = TrustPeriod {
        period: None,
        since: Some(1_000 + EPOCH_LENGTH),
    };
    assert_eq!(trust_period(&chain), Some(signed));
}

#[test]
fn a_link_with_no_period_takes_a_header_however_long_it_waited() {
    let chain = trusting(&[1, 2, 3, 4]);
    chain.at(2, u64::MAX / 2);
    header(&chain, &epoch_of(&[1, 2, 3, 4])).unwrap();
    assert_eq!(trust(&chain), Some((1, Some(1))));
}

#[test]
fn a_link_past_its_trust_period_takes_no_header_until_the_vote_repins_it() {
    let chain = trusting(&[1, 2, 3, 4]);
    bound(&chain, Some(10_000));
    let built = epoch_of(&[1, 2, 3, 4]);
    chain.at(3, 10_001);
    assert_eq!(code_of(header(&chain, &built)), code::WRONG_STATE);
    assert_eq!(trust(&chain), Some((0, None)));
    let repin = Op::Repin {
        link: LINK,
        epoch: 0,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[1, 2, 3, 4]),
    };
    vote(&chain, &repin).unwrap();
    header(&chain, &built).unwrap();
    assert_eq!(trust(&chain), Some((1, Some(1))));
}

#[test]
fn a_header_inside_the_period_is_taken_and_lifting_the_period_lets_a_lapsed_link_move() {
    let chain = trusting(&[1, 2, 3, 4]);
    bound(&chain, Some(10_000));
    chain.at(2, 10_000);
    let built = there(vec![
        Epoch::seated(&[1, 2, 3, 4], Vec::new()),
        Epoch::seated(&[1, 2, 3, 4], Vec::new()),
    ]);
    header(&chain, &built[0]).unwrap();
    chain.at(3, 1_000 + EPOCH_LENGTH + 10_001);
    assert_eq!(code_of(header(&chain, &built[1])), code::WRONG_STATE);
    bound(&chain, None);
    header(&chain, &built[1]).unwrap();
    assert_eq!(trust(&chain), Some((2, Some(2))));
}

#[test]
fn a_period_set_on_a_link_keeps_the_time_its_trust_already_counts_from() {
    let chain = trusting(&[1, 2, 3, 4]);
    chain.at(2, 5_000);
    bound(&chain, Some(10_000));
    let held = TrustPeriod {
        period: Some(10_000),
        since: Some(0),
    };
    assert_eq!(trust_period(&chain), Some(held));
}

fn standing(chain: &MockChain) -> crate::Taken {
    let row = raw(chain, &crate::state::TAKEN.key(&LINK)).expect("an open link stands");
    abi::decode(&row).expect("a taken row reads")
}

#[test]
fn a_later_header_of_the_trusted_epoch_moves_the_held_header_and_not_when_this_end_stood() {
    let chain = trusting(&[1, 2, 3, 4]);
    header(&chain, &epoch_of(&[1, 2, 3, 4])).unwrap();
    let first = standing(&chain);
    let height = chain.env(PROGRAM).height;
    chain.at(height + 1, 0);
    let later = Epoch {
        at: 1,
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let later = there(vec![later]).pop().expect("one epoch was built");
    header(&chain, &later).unwrap();
    let second = standing(&chain);
    assert_ne!(second.header, first.header);
    assert_eq!((second.at, second.epoch), (first.at, first.epoch));
}

#[test]
fn a_header_of_a_later_epoch_is_held_and_moves_when_this_end_stood_only_with_another_set() {
    let chain = trusting(&[1, 2, 3, 4]);
    let epochs = there(vec![
        Epoch::seated(&[1, 2, 3, 4], Vec::new()),
        Epoch::seated(&[1, 2, 3, 4], Vec::new()),
        Epoch::seated(&[1, 2, 3, 5], Vec::new()),
    ]);
    header(&chain, &epochs[0]).unwrap();
    let first = standing(&chain);
    let height = chain.env(PROGRAM).height + 1;
    chain.at(height, 0);
    header(&chain, &epochs[1]).unwrap();
    let second = standing(&chain);
    assert!(second.epoch > first.epoch);
    assert_eq!(second.validators, first.validators);
    assert_eq!(second.at, first.at);
    chain.at(height + 1, 0);
    header(&chain, &epochs[2]).unwrap();
    let third = standing(&chain);
    assert_ne!(third.validators, second.validators);
    assert_eq!(third.at, height + 1);
}
