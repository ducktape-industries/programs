//! What a computer's owner gave workspace there is as far as any agent reaches: its commands run kept to their
//! folder with no shell given, and an agent is opened a folder, or all of the computer, only once workspace was.
use ::program::{Error, MockChain, Origin, code};
use abi::carrier::{Act, halo as told};
use abi::role::halo::{Capability, Opened as Folder};
use halo_queue::given::{placing_within, powers, with};
use halo_queue::{Callers, Given};

use super::reach::account_of;
use super::route::{World, agent_of, pending, read, through_harness, to_node, world};
use super::{AccountNumber, Answers, HARNESS, OTHER_KEY, OWNER_KEY};
use crate::*;

const SHED: [u8; 32] = [11; 32];
const KEPT_TO_ITS_FOLDER: [Capability; 2] = [Capability::Workdir, Capability::Confined];

/// A computer that holds each program to what its owner gave that one, on a network whose workspace may run
/// commands either way and needs neither.
fn shed() -> (MockChain, AccountNumber) {
    let World { chain, .. } = world();
    halo::mock::needs(&chain, PROGRAM, &[]);
    let beside = [Capability::Workdir, Capability::Confined, Capability::Shell];
    halo::mock::may_ask_for(&chain, PROGRAM, &beside);
    let owner = account_of(&chain, OWNER_KEY);
    halo::mock::joins(&chain, &SHED, owner, OWNER_KEY);
    halo::mock::holds_each_to_its_own(&chain, &SHED);
    let accepts = Capability::ALL.to_vec();
    let describes = Act::Halo(told::Act::Describe { accepts });
    chain.carry(&SHED, halo::PROGRAM, describes).unwrap();
    let scout = agent_of(&chain, OWNER_KEY, "scout");
    (chain, scout)
}

fn folder(path: &str, writable: bool) -> Given {
    Given {
        folders: vec![Folder {
            path: path.into(),
            writable,
        }],
        ..Given::default()
    }
}

fn gives(chain: &MockChain, what: &Given) {
    halo::mock::gives(chain, OWNER_KEY, &SHED, PROGRAM, what);
}

fn asked_for(gives: &Given, callers: Vec<AccountNumber>) -> String {
    let all = with(Given::default(), gives);
    placing_within(&abi::hex(&SHED), PROGRAM, &all, &Callers::Named(callers))
}

fn opens(agent: AccountNumber, path: &str) -> Op {
    Op::ChangeReach {
        node: SHED.to_vec(),
        agent,
        open: vec![Opened {
            path: path.into(),
            writable: false,
        }],
        close: Vec::new(),
        connect: Vec::new(),
        disconnect: Vec::new(),
    }
}

fn sent(chain: &MockChain, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, op)
}

#[test]
fn an_owner_is_asked_for_commands_kept_to_a_folder_and_they_run_with_no_shell_given() {
    let (chain, scout) = shed();
    through_harness(&chain, scout, to_node(Some(SHED), read(), 1));
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    let refused = answers.last().unwrap().clone().unwrap_err();
    let op = asked_for(&powers(&KEPT_TO_ITS_FOLDER), vec![scout]);
    assert!(refused.message.contains(&op), "{refused}");

    let callers = halo::Callers::Named(vec![scout]);
    halo::mock::places(
        &chain,
        OWNER_KEY,
        &SHED,
        PROGRAM,
        &KEPT_TO_ITS_FOLDER,
        callers,
    );
    through_harness(&chain, scout, to_node(Some(SHED), read(), 2));
    assert_eq!(pending(&chain, &SHED).len(), 1);
}

#[test]
fn a_folder_opens_to_an_agent_once_workspace_was_given_it_and_both_are_asked_for_in_one_request() {
    let (chain, scout) = shed();
    let has = powers(&KEPT_TO_ITS_FOLDER);
    gives(&chain, &has);
    let invoices = opens(scout, "/home/ada/invoices/");
    let first = asked_for(
        &with(has.clone(), &folder("/home/ada/invoices", false)),
        Vec::new(),
    );

    let to_somebody_else = sent(&chain, OTHER_KEY, &invoices).unwrap_err();
    assert_eq!(to_somebody_else.code, code::UNAUTHORIZED);
    let both = format!("halo's op {first} and then this op, both in one request");
    assert!(
        to_somebody_else.message.contains(&both),
        "{to_somebody_else}"
    );

    let to_the_owner = sent(&chain, OWNER_KEY, &invoices).unwrap_err();
    assert_eq!(to_the_owner.code, code::WRONG_STATE);
    assert!(to_the_owner.message.contains(&first), "{to_the_owner}");

    gives(&chain, &folder("/home/ada", false));
    sent(&chain, OWNER_KEY, &invoices).unwrap();
}

#[test]
fn nothing_but_the_shell_given_to_workspace_makes_an_agent_reach_all_the_owner_does() {
    let (chain, scout) = shed();
    let has = with(powers(&KEPT_TO_ITS_FOLDER), &folder("/", true));
    gives(&chain, &has);
    let whole = Op::Reach {
        node: SHED.to_vec(),
        agent: scout,
        reach: Some(Reach::Unconfined),
    };
    let refused = sent(&chain, OWNER_KEY, &whole).unwrap_err();
    let shell = powers(&[Capability::Shell]);
    let first = asked_for(&with(has, &shell), Vec::new());
    assert!(refused.message.contains(&first), "{refused}");
    gives(&chain, &shell);
    sent(&chain, OWNER_KEY, &whole).unwrap();
}

#[test]
fn an_agent_is_closed_a_folder_that_was_taken_back_from_workspace_already() {
    let (chain, scout) = shed();
    let films = folder("/srv/films", false);
    gives(&chain, &with(powers(&KEPT_TO_ITS_FOLDER), &films));
    sent(&chain, OWNER_KEY, &opens(scout, "/srv/films")).unwrap();
    let takes_back = halo::Op::TakeBack {
        node: SHED.to_vec(),
        program: PROGRAM.into(),
        takes: halo::Open::of(&films),
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, halo::PROGRAM, &takes_back).unwrap();
    let closes = Op::ChangeReach {
        node: SHED.to_vec(),
        agent: scout,
        open: Vec::new(),
        close: vec!["/srv/films".into()],
        connect: Vec::new(),
        disconnect: Vec::new(),
    };
    sent(&chain, OWNER_KEY, &closes).unwrap();
}
