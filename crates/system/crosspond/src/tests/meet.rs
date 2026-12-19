use halo_contract as halo;

use super::*;

const NAMED: Item<Coordinators> = Item::new("named");

struct Halo;

impl Program for Halo {
    const NAME: &'static str = halo::PROGRAM;
    type Op = ();
    type Query = halo::Query;
    type Reply = halo::Reply;

    fn query(ctx: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        assert_eq!(query, halo::Query::Coordinators);
        let named = NAMED.get(ctx)?.unwrap_or_default();
        Ok(halo::Reply::Coordinators(named))
    }
}

fn naming(chain: &MockChain, coordinators: &Coordinators) {
    NAMED.put(
        &chain.host(halo::PROGRAM).exec(MockHost::env(halo::PROGRAM)),
        coordinators,
    );
}

fn coordinators(sequence: u64, at: &str) -> Coordinators {
    Coordinators {
        sequence,
        list: vec![Coordinator {
            key: vec![4; 32],
            at: at.into(),
        }],
    }
}

fn kept(chain: &MockChain) -> Option<Coordinators> {
    ask(chain, &Query::Meeting, |reply| match reply {
        Reply::Meeting(meeting) => Some(meeting),
        _ => None,
    })
}

fn met(chain: &MockChain) -> Option<Coordinators> {
    let asked = Query::Meets { link: LINK };
    ask(chain, &asked, |reply| match reply {
        Reply::Meeting(meeting) => Some(meeting),
        _ => None,
    })
}

fn proving(meetings: &[Coordinators]) -> Vec<Built> {
    let epochs = meetings
        .iter()
        .map(|meeting| Epoch {
            rows: vec![(meeting_key(), abi::encode(meeting))],
            ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
        })
        .collect();
    there(epochs)
}

fn meets(chain: &MockChain, built: &Built, meeting: Coordinators) -> Result<Vec<u8>, Error> {
    let op = Op::Meets {
        link: LINK,
        height: built.height,
        header: Some(built.header.clone()),
        meeting,
        proof: built.rows[0].clone(),
    };
    submit(chain, STRANGER, &op)
}

#[test]
fn meet_copies_the_coordinators_halo_names_and_writes_only_when_they_differ() {
    let mut chain = chain();
    chain.seat::<Halo>(halo::PROGRAM);
    submit(&chain, STRANGER, &Op::Meet).unwrap();
    assert_eq!(kept(&chain), None);
    let named = coordinators(1, "relay.here.example:9100");
    naming(&chain, &named);
    submit(&chain, STRANGER, &Op::Meet).unwrap();
    assert_eq!(kept(&chain), Some(named));
    let moved = coordinators(2, "relay2.here.example:9100");
    naming(&chain, &moved);
    submit(&chain, STRANGER, &Op::Meet).unwrap();
    assert_eq!(kept(&chain), Some(moved));
}

#[test]
fn only_a_proven_meeting_is_kept_and_only_a_newer_sequence_replaces_it() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let newer = coordinators(2, "relay.there.example:9100");
    let older = coordinators(1, "old.there.example:9100");
    let built = proving(&[newer.clone(), older.clone()]);
    let forged = coordinators(2, "elsewhere.example:9100");
    assert!(meets(&chain, &built[0], forged).is_err());
    assert_eq!(met(&chain), None);
    meets(&chain, &built[0], newer.clone()).unwrap();
    assert_eq!(met(&chain), Some(newer.clone()));
    meets(&chain, &built[1], older).unwrap();
    assert_eq!(met(&chain), Some(newer));
}

#[test]
fn a_header_proves_the_height_its_block_settles() {
    let built = proving(&[coordinators(1, "relay.there.example:9100")]);
    let height = crate::placed::proven_height(&built[0].header).unwrap();
    assert_eq!(height, built[0].height);
}
