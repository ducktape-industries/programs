//! The halo role for a native test of a program it places: a computer that lists itself and the account
//! that claims it, what the vote lets a program do on computers, and a slot its computer's owner makes.
use abi::AccountNumber;
use abi::carrier::{Act, Runs, halo};
use abi::open::{Later, Open};
use program::{MockChain, Origin};

use crate::{
    Callers, Capability, Given, Grants, Op, PROGRAM, PlacementId, Query, Reply, Terms, given,
};

/// Who sends an op of the validators' vote. Its account is the test's to register.
pub fn the_vote() -> Origin {
    Origin::Program("valset".into())
}

fn sent(chain: &MockChain, by: Origin, op: &Op) {
    let taken = chain.submit(by, PROGRAM, op);
    taken.unwrap_or_else(|refused| panic!("{op:?}: {refused}"));
}

pub fn by_the_vote(chain: &MockChain, op: &Op) {
    sent(chain, the_vote(), op);
}

/// `node` lists itself for `owner`, whose key claims it.
pub fn joins(chain: &MockChain, node: &[u8], owner: AccountNumber, key: &[u8]) {
    let itself = Origin::Signed(node.to_vec());
    sent(chain, itself, &Op::Register { owner });
    let claim = Op::Claim {
        node: node.to_vec(),
    };
    sent(chain, Origin::Signed(key.to_vec()), &claim);
}

/// `node` says that it opens to each program what its owner gave that one, as every core does that knows the
/// rows of it. Before it says so it is one from before them.
pub fn holds_each_to_its_own(chain: &MockChain, node: &[u8]) {
    let runs = Runs {
        commit: None,
        core: None,
        protocol: 1,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(false),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(true),
    };
    let act = Act::Halo(halo::Act::Runs(Open::of(&runs)));
    chain.carry(node, PROGRAM, act).unwrap();
}

/// The op a refusal writes out for the owner of `node`, a computer from before the rows of what each program was
/// given: `does`, with all else that opens there.
pub fn written_out(node: &[u8], program: &str, does: &[Capability], callers: &Callers) -> String {
    let gives = given::with_all_that_opens(given::powers(does));
    given::placing_within(&abi::hex(node), program, &gives, callers)
}

/// What `program` needs on each computer it is placed on.
pub fn needs(chain: &MockChain, program: &str, grants: &[Capability]) {
    let row = Grants {
        grants: grants.to_vec(),
        targets: Vec::new(),
    };
    by_the_vote(
        chain,
        &Op::Grants {
            program: program.into(),
            grants: Some(row),
        },
    );
}

/// What `program` may ask a computer's owner for beside that.
pub fn may_ask_for(chain: &MockChain, program: &str, grants: &[Capability]) {
    by_the_vote(
        chain,
        &Op::Optional {
            program: program.into(),
            grants: grants.to_vec(),
        },
    );
}

/// The computer's owner, by their key, places `program` there.
pub fn places(
    chain: &MockChain,
    key: &[u8],
    node: &[u8],
    program: &str,
    does: &[Capability],
    callers: Callers,
) {
    let place = Op::Place {
        node: node.to_vec(),
        program: program.into(),
        does: does.to_vec(),
        callers,
    };
    sent(chain, Origin::Signed(key.to_vec()), &place);
}

/// The computer's owner, by their key, gives `program` this there beside what it has, and lets nobody new in.
pub fn gives(chain: &MockChain, key: &[u8], node: &[u8], program: &str, gives: &Given) {
    let place = Op::PlaceWithin {
        node: node.to_vec(),
        program: program.into(),
        gives: Open::of(gives),
        callers: Callers::Named(Vec::new()),
    };
    sent(chain, Origin::Signed(key.to_vec()), &place);
}

/// Its owner places it for everyone, and the vote sends it the work that names no computer.
pub fn serves(chain: &MockChain, key: &[u8], node: &[u8], program: &str, does: &[Capability]) {
    places(chain, key, node, program, does, Callers::Everyone);
    let id = slot_on(chain, node, program).expect("it was placed there");
    by_the_vote(chain, &Op::Terms { id, terms: None });
}

pub fn slot_on(chain: &MockChain, node: &[u8], program: &str) -> Option<PlacementId> {
    let asked = Query::PlacedSlot {
        program: program.into(),
        node: node.to_vec(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::PlacedSlot(slot) => slot.map(|slot| slot.id),
        other => panic!("PlacedSlot answers a slot, not {other:?}"),
    }
}

/// The computer's owner lets in who `add` names and takes off who `remove` names.
pub fn changes_whom(
    chain: &MockChain,
    key: &[u8],
    id: PlacementId,
    add: &[AccountNumber],
    remove: &[AccountNumber],
) {
    let change = Op::ChangeTerms {
        id,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers: add.to_vec(),
        remove_callers: remove.to_vec(),
    };
    sent(chain, Origin::Signed(key.to_vec()), &change);
}

/// The slot is ruled so: the vote says which work it takes, its computer's owner whom it answers.
pub fn ruled(chain: &MockChain, key: &[u8], id: PlacementId, terms: Terms) {
    let before = match chain.query(PROGRAM, &Query::Terms { id }).unwrap() {
        Reply::Terms(before) => before.unwrap_or_default(),
        other => panic!("Terms answers a slot's terms, not {other:?}"),
    };
    let work = Terms {
        callers: before.callers,
        ..terms.clone()
    };
    let says = |terms| Op::Terms {
        id,
        terms: Some(terms),
    };
    by_the_vote(chain, &says(work));
    sent(chain, Origin::Signed(key.to_vec()), &says(terms));
}

/// The computer's owner takes `program` off it.
pub fn taken_off(chain: &MockChain, key: &[u8], node: &[u8], program: &str) {
    let id = slot_on(chain, node, program).expect("it stands there");
    sent(chain, Origin::Signed(key.to_vec()), &Op::Unplace { id });
}
