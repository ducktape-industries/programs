//! forge-ci arriving on a network where forge ran checks itself: its `init` runs beside the forge
//! of before, whose code is replaced later in the same block, and what waited for a check of that
//! forge's is not left waiting.
use crate::common;
use common::*;
use program::{ExecCtx, Program, QueryCtx};

const CHECKS_OF_BEFORE: store::Set<(String, String, u64)> = store::Set::new("ci-by-commit/");

/// The forge of before: it knows no op that lets its checks go.
struct ForgeOfBefore;

impl Program for ForgeOfBefore {
    const NAME: &'static str = forge::PROGRAM;
    type Op = forge::Op;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, _: forge::Op) -> Result<(), Error> {
        Err(program::invalid("an op this code does not know"))
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn params() -> Params {
    Params {
        runner: Some(runner()),
    }
}

fn arrive_as_forge_is_replaced(world: &mut World) {
    let before = world.chain.host(forge::PROGRAM).clone();
    let old = world.chain.seat::<ForgeOfBefore>(forge::PROGRAM);
    old.borrow_mut().state = before.borrow().state.clone();

    world.ci_arrives(&params());

    let new = world.chain.seat_awaiting::<forge::Forge>(forge::PROGRAM);
    let mut new = new.borrow_mut();
    new.state = old.borrow().state.clone();
    new.blobs = before.borrow().blobs.clone();
    new.lines = before.borrow().lines.clone();
}

fn forge_checked(world: &World, commit: &str, state: CheckState) {
    let status = forge::Op::Status {
        repo: REPO.into(),
        commit: commit.into(),
        context: "ci.toml#build".into(),
        state,
        url: None,
    };
    let forge = Origin::Program(forge::PROGRAM.into());
    world.chain.submit(forge, forge::PROGRAM, &status).unwrap();
    let check = CHECKS_OF_BEFORE.key(&(REPO.to_owned(), commit.to_owned(), 1u64));
    let forge = world.chain.host(forge::PROGRAM);
    forge.borrow_mut().state.insert(check, Vec::new());
}

fn waiting_for_a_check_of_forges_own() -> (World, String) {
    let mut world = World::before_ci(&params());
    let topic = world.ready_to_merge(ON_MERGE_ONLY, &["ci.toml#build"], FORGE_ACCOUNT);
    world.ask_merge(topic);
    let staged = world.staged().expect("the change is staged");
    forge_checked(&world, &staged, CheckState::Pending);
    (world, staged)
}

#[test]
fn a_change_that_waited_for_a_check_of_forges_own_leaves_its_line_saying_what_to_do() {
    let (mut world, _) = waiting_for_a_check_of_forges_own();

    arrive_as_forge_is_replaced(&mut world);
    world.settle();

    assert_eq!(world.staged(), None);
    let why = world.why_it_left_its_line().expect("it left with a reason");
    assert!(why.contains("turns it on with Enroll"), "{why}");
}

#[test]
fn turned_on_in_the_block_it_arrives_ci_checks_the_squash_that_waited() {
    let (mut world, staged) = waiting_for_a_check_of_forges_own();

    arrive_as_forge_is_replaced(&mut world);
    world.enroll().unwrap();

    assert_eq!(world.staged().as_ref(), Some(&staged));
    assert_eq!(world.jobs(&staged), ["build"]);
    world.pass(world.check(&staged, "build").id);
    assert_eq!(world.head("main"), Some(staged));
}

#[test]
fn what_forge_kept_of_its_own_checks_goes_once_its_new_code_runs() {
    let (mut world, _) = waiting_for_a_check_of_forges_own();
    let row = [b"ci-runs/".as_slice(), &9u64.to_be_bytes()].concat();
    let forge = world.chain.host(forge::PROGRAM).clone();
    forge.borrow_mut().state.insert(row.clone(), vec![0]);

    arrive_as_forge_is_replaced(&mut world);
    world.settle();

    let forge = world.chain.host(forge::PROGRAM).borrow();
    assert!(!forge.state.contains_key(&row));
}

fn a_change_forge_checked(state: CheckState) -> (World, String) {
    let mut world = World::before_ci(&params());
    let head = world.ready_to_merge(ON_CHANGE, &[], FORGE_ACCOUNT).to_hex();
    forge_checked(&world, &head, state);
    arrive_as_forge_is_replaced(&mut world);
    world.enroll().unwrap();
    (world, head)
}

#[test]
fn a_change_forge_checked_before_is_not_one_whose_checks_did_not_run() {
    for ended in [CheckState::Passed, CheckState::Failed] {
        let (world, _) = a_change_forge_checked(ended);
        assert_eq!(world.unstarted(), None);
    }
}

#[test]
fn a_change_whose_checks_ended_as_forge_let_them_go_starts_them_with_a_press() {
    let (world, head) = a_change_forge_checked(CheckState::Pending);
    assert_eq!(world.unstarted(), Some(Unstarted::Missed));

    assert_eq!(world.start_the_change(WRITER.0), Ok(1));

    assert_eq!(world.jobs(&head), ["build"]);
    assert_eq!(world.unstarted(), None);
}
