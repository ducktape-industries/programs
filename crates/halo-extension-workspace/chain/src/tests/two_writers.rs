//! Two changes to how far one agent reaches on one node, each opened from what its sender saw: both
//! stand, a second press writes nothing, and no call within what is left ends.
use ::program::{Error, MockChain, Origin, code};

use super::route::{NODE_A, world};
use super::{AccountNumber, OTHER_KEY, OWNER_KEY};
use crate::*;

const AGENT: AccountNumber = 66;

#[derive(Default)]
struct Change<'a> {
    open: &'a [(&'a str, bool)],
    close: &'a [&'a str],
    connect: &'a [u16],
    disconnect: &'a [u16],
}

fn changed(chain: &MockChain, key: &[u8], change: Change) -> Result<Vec<u8>, Error> {
    let op = Op::ChangeReach {
        node: NODE_A.to_vec(),
        agent: AGENT,
        open: opened(change.open),
        close: change.close.iter().map(|path| (*path).into()).collect(),
        connect: change.connect.to_vec(),
        disconnect: change.disconnect.to_vec(),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn opened(paths: &[(&str, bool)]) -> Vec<Opened> {
    let opened = |(path, writable): &(&str, bool)| Opened {
        path: (*path).into(),
        writable: *writable,
    };
    paths.iter().map(opened).collect()
}

fn reach_of(chain: &MockChain) -> Reach {
    let asked = Query::Reach {
        node: NODE_A.to_vec(),
        agent: AGENT,
    };
    let Reply::Reach(reach) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Reach answers a reach")
    };
    reach
}

fn set(chain: &MockChain, reach: Reach) {
    let op = Op::Reach {
        node: NODE_A.to_vec(),
        agent: AGENT,
        reach: Some(reach),
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, PROGRAM, &op).unwrap();
}

#[test]
fn two_folders_opened_from_the_same_view_are_both_open_and_one_closed_stays_closed() {
    let world = world();
    let chain = &world.chain;
    let open = |path| Change {
        open: path,
        ..Change::default()
    };
    changed(chain, OWNER_KEY, open(&[("/data/reports", false)])).unwrap();
    changed(chain, OWNER_KEY, open(&[("/data/drafts", true)])).unwrap();
    changed(chain, OWNER_KEY, open(&[("/data/reports", false)])).unwrap();
    let both = Reach::Confined {
        opened: opened(&[("/data/reports", false), ("/data/drafts", true)]),
    };
    assert_eq!(reach_of(chain), both);

    let close = || Change {
        close: &["/data/reports"],
        ..Change::default()
    };
    changed(chain, OWNER_KEY, close()).unwrap();
    changed(chain, OWNER_KEY, close()).unwrap();
    changed(chain, OWNER_KEY, open(&[("/data/drafts", false)])).unwrap();
    let left = Reach::Confined {
        opened: opened(&[("/data/drafts", false)]),
    };
    assert_eq!(reach_of(chain), left);

    let refused = changed(chain, OTHER_KEY, close()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
}

#[test]
fn a_path_is_never_told_closed_while_an_open_one_reaches_it() {
    let world = world();
    let chain = &world.chain;
    let data = [("/data", true)];
    set(
        chain,
        Reach::Confined {
            opened: opened(&data),
        },
    );
    let close = |path| Change {
        close: path,
        ..Change::default()
    };
    let refused = changed(chain, OWNER_KEY, close(&["/data/private"])).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(
        refused
            .message
            .contains("reaches /data/private there, through /data:"),
        "{}",
        refused.message
    );
    changed(chain, OWNER_KEY, close(&["/database"])).unwrap();
    let as_set = Reach::Confined {
        opened: opened(&data),
    };
    assert_eq!(reach_of(chain), as_set);

    changed(chain, OWNER_KEY, close(&["/data/"])).unwrap();
    assert_eq!(reach_of(chain), Reach::Confined { opened: Vec::new() });
}

#[test]
fn a_port_and_a_path_changed_at_once_keep_each_other() {
    let world = world();
    let chain = &world.chain;
    set(
        chain,
        Reach::Full {
            opened: Vec::new(),
            connect: vec![443],
        },
    );
    let port = Change {
        connect: &[5432, 443],
        disconnect: &[80],
        ..Change::default()
    };
    changed(chain, OWNER_KEY, port).unwrap();
    let path = Change {
        open: &[("/data", false)],
        ..Change::default()
    };
    changed(chain, OWNER_KEY, path).unwrap();
    let both = Reach::Full {
        opened: opened(&[("/data", false)]),
        connect: vec![443, 5432],
    };
    assert_eq!(reach_of(chain), both);
}

#[test]
fn a_change_late_for_an_agent_unconfined_meanwhile_never_narrows_it() {
    let world = world();
    let chain = &world.chain;
    set(chain, Reach::Unconfined);
    let open = Change {
        open: &[("/data", false)],
        connect: &[443],
        ..Change::default()
    };
    changed(chain, OWNER_KEY, open).unwrap();
    assert_eq!(reach_of(chain), Reach::Unconfined, "it covers both already");
    let close = Change {
        close: &["/data"],
        ..Change::default()
    };
    let refused = changed(chain, OWNER_KEY, close).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(
        refused.message.contains("account 66"),
        "{}",
        refused.message
    );
    assert_eq!(reach_of(chain), Reach::Unconfined);
}
