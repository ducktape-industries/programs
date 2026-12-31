//! An offer names folders of its computer to every run, so it names only what the computer's owner gave compute.
use ::program::{MockChain, Origin, code};
use abi::role::halo::Opened;
use halo_queue::given::{placing_within, with};
use halo_queue::{Callers, Given};

use super::{NODE, OTHER_KEY, OWNER_KEY, World, world};
use crate::*;

fn folders(paths: &[&str]) -> Given {
    let folder = |path: &&str| Opened {
        path: (*path).into(),
        writable: false,
    };
    Given {
        folders: paths.iter().map(folder).collect(),
        ..Given::default()
    }
}

#[test]
fn a_toolchain_is_offered_once_its_folder_was_given_and_both_are_asked_for_in_one_request() {
    let World { chain, .. } = world();
    halo::mock::holds_each_to_its_own(&chain, &NODE);
    let whole = folders(&["/"]);
    let takes_back = halo::Op::TakeBack {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        takes: halo::Open::of(&whole),
    };
    let signed = |key: &[u8]| Origin::Signed(key.to_vec());
    chain
        .submit(signed(OWNER_KEY), halo::PROGRAM, &takes_back)
        .unwrap();

    let offer = Op::Offer {
        node: NODE.to_vec(),
        offer: Some(Offer {
            toolchains: vec![("node-26".into(), "/opt/node-26/".into())],
            ..Offer::plain()
        }),
    };
    let refused = |key: &[u8]| chain.submit(signed(key), PROGRAM, &offer).unwrap_err();
    let lacks = folders(&["/opt/node-26"]);
    let there = given_to_compute(&chain);
    assert_eq!(there.folders, []);
    let node = abi::hex(&NODE);
    let first = placing_within(
        &node,
        PROGRAM,
        &with(there, &lacks),
        &Callers::Named(Vec::new()),
    );
    let both = format!("halo's op {first} and then this op, both in one request");
    let to_somebody_else = refused(OTHER_KEY);
    assert_eq!(to_somebody_else.code, code::UNAUTHORIZED);
    assert!(
        to_somebody_else.message.contains(&both),
        "{to_somebody_else}"
    );
    let to_the_owner = refused(OWNER_KEY);
    assert_eq!(to_the_owner.code, code::WRONG_STATE);
    assert!(to_the_owner.message.contains(&first), "{to_the_owner}");

    halo::mock::gives(&chain, OWNER_KEY, &NODE, PROGRAM, &lacks);
    chain.submit(signed(OWNER_KEY), PROGRAM, &offer).unwrap();
}

fn given_to_compute(chain: &MockChain) -> Given {
    let asked = halo::Query::Permits {
        programs: vec![PROGRAM.into()],
        node: Some(NODE.to_vec()),
    };
    let halo::Reply::Permits(told) = chain.query(halo::PROGRAM, &asked).unwrap() else {
        panic!("Permits answers what each may do")
    };
    let there = told.into_iter().flatten().next().unwrap();
    there.read().unwrap().gives().unwrap()
}
