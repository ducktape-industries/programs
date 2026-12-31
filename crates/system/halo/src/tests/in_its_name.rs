//! What a program does in its computer's name is part of what that computer's owner lets it do there: writing
//! to the network (`submit`), writing to other programs (`targets`) and taking other computers' connections
//! (`lane`). A new version that wants more of any of them waits for each owner's word, as it does for a power
//! over the computer.
use super::may::{owned, stated};
use super::slots::{OPERATOR, OPERATOR_KEY, nobody_new, placement, places};
use super::{enacted, key};
use crate::{Capability, Grants, Op, PROGRAM, Query, Reply};
use ::program::MockChain;
use ::program::requires::StatedHalo;
use hostile::{Of, road};

const NODE: u8 = 20;
const COMPUTE: &str = "compute";
const BUILDS: [Capability; 2] = [Capability::Process, Capability::Workdir];

fn stands(chain: &MockChain) -> Option<halo_role::Permitted> {
    let asked = Query::Permits {
        programs: vec![COMPUTE.to_owned()],
        node: Some(key(NODE)),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Permits(permits) => permits.into_iter().flatten().find_map(|row| row.read()),
        other => panic!("Permits answers what each may do, not {other:?}"),
    }
}

/// A version of the builder that asks for what the one before did and for this besides.
fn wants(grants: &[Capability], targets: &[&str]) -> StatedHalo {
    StatedHalo {
        targets: targets.iter().map(|target| (*target).to_owned()).collect(),
        ..stated(&[&BUILDS[..], grants].concat(), &[])
    }
}

#[test]
fn a_version_that_does_more_in_the_computers_name_waits_for_its_owner() {
    let every = [
        ("submit", wants(&[Capability::Submit], &[])),
        ("lane", wants(&[Capability::Lane], &[])),
        ("blobs", wants(&[], &["blobs"])),
        ("identity", wants(&[], &["identity"])),
    ];
    let mut unasked = Vec::new();
    for (more, version) in every {
        let chain = owned();
        places(&chain, OPERATOR_KEY, NODE, COMPUTE, &BUILDS, nobody_new()).unwrap();
        let before = stands(&chain);
        let asks = halo_role::lacking(COMPUTE, version, before.clone()).expect("it wants more");
        let comes_with_its_code = !halo_role::waits_for_owners(before.as_ref(), Some(&asks));
        let voted: Op = abi::decode(&abi::encode(&asks)).unwrap();
        let passed = match enacted(&chain, &voted) {
            Ok(()) => true,
            Err(refused) => {
                let names_the_owner = refused.message.contains(&format!("account {OPERATOR}"));
                assert!(names_the_owner, "{more}: {refused}");
                false
            }
        };
        if comes_with_its_code | passed {
            let now = stands(&chain).unwrap().grants;
            let runs = placement(&chain, 0).unwrap().grants;
            unasked.push((more, comes_with_its_code, now, runs));
        }
    }
    let nothing: Vec<(&str, bool, Grants, Vec<Capability>)> = Vec::new();
    assert_eq!(unasked, nothing, "its owner was told nothing of these");
    let roads = [
        road(Of::Computer, "submit"),
        road(Of::Computer, "lane"),
        road(Of::Around, "another program written to as the computer"),
    ];
    assert!(!roads.into_iter().any(|road| road.is_open()));
}
