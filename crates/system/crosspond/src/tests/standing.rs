//! When this end's standing is news to the other end of a link: as it changes, and once more after an
//! epoch passed over a letter that told it and that the other end never spoke of.
use super::join::relay as relay_host;
use super::*;
use crate::placed::{unheard, written_this_epoch};
use crate::state::{OPENED, REPORTED, TAKEN, WRITTEN_AT};

const LETTER: [u8; 32] = [7; 32];
const HALO: u8 = 0x0f;

fn mine(chain: &MockChain) -> Taken {
    let row = raw(chain, &TAKEN.key(&LINK)).expect("an open link stands");
    abi::decode(&row).unwrap()
}

fn wrote(chain: &MockChain, key: u8, stood: Option<Stood>) -> Result<Vec<u8>, Error> {
    let op = Op::Wrote {
        link: LINK,
        letter: LETTER,
        stood,
    };
    submit(chain, &[key; 32], &op)
}

fn wrote_mine(chain: &MockChain) {
    let Taken { at, reported, .. } = mine(chain);
    wrote(chain, HALO, Some(Stood { at, reported })).unwrap();
}

fn hears(chain: &MockChain, height: u64, reported: Option<u64>) {
    let taken = Taken {
        reported,
        ..mine(chain)
    };
    let row = abi::encode(&(height, taken));
    let crosspond = chain.host(PROGRAM);
    let key = REPORTED.key(&LINK);
    crosspond.borrow_mut().state.insert(key, row);
}

fn stand(chain: &MockChain) -> u64 {
    submit(chain, STRANGER, &Op::Stand { link: LINK }).unwrap();
    mine(chain).at
}

fn linked() -> MockChain {
    let chain = chain();
    chain.at(EPOCH_LENGTH, 0);
    open(&chain, &[1, 2, 3, 4]);
    spoken_for(&chain);
    chain.at(2 * EPOCH_LENGTH, 0);
    stand(&chain);
    chain
}

fn reading<T>(chain: &MockChain, read: impl FnOnce(&QueryCtx) -> Result<T, Error>) -> T {
    let mut env = MockHost::env("relay");
    env.height = chain.env(PROGRAM).height;
    read(&relay_host(chain).query(env)).unwrap()
}

#[test]
fn a_standing_written_and_never_heard_is_said_anew_once_an_epoch_and_no_sooner() {
    let chain = linked();
    let first = mine(&chain).at;
    wrote_mine(&chain);
    chain.at(3 * EPOCH_LENGTH - 1, 0);
    assert_eq!(stand(&chain), first);
    let epoch = 3 * EPOCH_LENGTH;
    chain.at(epoch, 0);
    assert_eq!(stand(&chain), epoch);
    chain.at(epoch + 1, 0);
    assert_eq!(stand(&chain), epoch);
    wrote_mine(&chain);
    chain.at(4 * EPOCH_LENGTH, 0);
    assert_eq!(stand(&chain), 4 * EPOCH_LENGTH);
}

#[test]
fn a_standing_the_other_end_spoke_of_is_not_said_anew_though_its_answer_took_an_epoch() {
    let chain = linked();
    let first = mine(&chain).at;
    wrote_mine(&chain);
    let anew = 3 * EPOCH_LENGTH;
    chain.at(anew, 0);
    assert_eq!(stand(&chain), anew);
    wrote_mine(&chain);
    hears(&chain, 1, Some(first));
    chain.at(5 * EPOCH_LENGTH, 0);
    assert_eq!(stand(&chain), anew);
}

#[test]
fn a_format_this_end_reads_moves_each_standing_once() {
    let chain = linked();
    let told = |newest: u8| {
        let op = Op::Told {
            link: LINK,
            newest: [newest; 32],
        };
        submit(&chain, &[HALO; 32], &op).unwrap();
        mine(&chain).at
    };
    let height = 2 * EPOCH_LENGTH;
    chain.at(height + 1, 0);
    assert_eq!(told(1), height + 1);
    chain.at(height + 2, 0);
    assert_eq!(told(1), height + 1);
    assert_eq!(told(2), height + 2);
}

#[test]
fn a_letter_counts_as_written_until_the_next_epoch_or_another_letter() {
    let chain = linked();
    let written = |chain: &MockChain, letter: [u8; 32]| {
        reading(chain, |ctx| written_this_epoch(ctx, PROGRAM, LINK, &letter))
    };
    assert!(!written(&chain, LETTER));
    wrote_mine(&chain);
    assert!(written(&chain, LETTER));
    assert!(!written(&chain, [8; 32]));
    chain.at(3 * EPOCH_LENGTH, 0);
    assert!(!written(&chain, LETTER));
}

#[test]
fn a_letter_that_carried_no_standing_leaves_the_last_one_written_as_it_was() {
    let chain = linked();
    wrote_mine(&chain);
    wrote(&chain, HALO, None).unwrap();
    chain.at(3 * EPOCH_LENGTH, 0);
    let standing = mine(&chain);
    assert!(reading(&chain, |ctx| unheard(
        ctx, PROGRAM, LINK, &standing
    )));
}

#[test]
fn only_a_halo_that_speaks_for_this_network_says_what_it_wrote() {
    let chain = linked();
    assert_eq!(code_of(wrote(&chain, 0x0e, None)), code::UNAUTHORIZED);
}

#[test]
fn a_link_that_closes_keeps_nothing_of_the_letters_it_wrote() {
    let chain = linked();
    wrote_mine(&chain);
    chain.at(3 * EPOCH_LENGTH, 0);
    stand(&chain);
    hears(&chain, 1, None);
    let stuck = Op::Stuck {
        link: LINK,
        way: Way::Writing,
        why: Some("no relay was reached: gone".into()),
    };
    submit(&chain, &[HALO; 32], &stuck).unwrap();
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let crosspond = chain.host(PROGRAM);
    let crosspond = crosspond.borrow();
    let state = &crosspond.state;
    let rows = [
        "written/",
        "wrote/",
        "stood/",
        "repeated/",
        "unwritten/",
        "looked-again/",
    ];
    for row in rows {
        let kept = state.keys().find(|key| key.starts_with(row.as_bytes()));
        assert_eq!(kept, None, "{row}");
    }
    assert!(!state.contains_key(&WRITTEN_AT.key(&OPENED.key(&LINK))));
}
