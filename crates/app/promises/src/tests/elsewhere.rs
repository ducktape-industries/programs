//! Work kept by whichever program a network gave the `tasks` role: one that shares nothing with task
//! but the trait keeps it as well, what was opened stays where it is as the role goes to another, and
//! a network with none breaks its promises all the same.
use store::Item;
use tasks_trait::{Over, Stands as TaskStands, Tasks as KeepsWork, Work};

use super::*;

pub(super) const ERRANDS: &str = "acme/errands";

const RUN: Item<Vec<Errand>> = Item::new("run");

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
pub(super) struct Errand {
    work: Work,
    kept_open_until: Vec<String>,
    done: bool,
}

/// Another program that keeps a network's work: a list of errands, each numbered by its place in it,
/// and somebody says by its one op that they ran one.
pub(super) struct Errands;

fn run(ctx: &QueryCtx) -> Result<Vec<Errand>, Error> {
    Ok(RUN.get(ctx)?.unwrap_or_default())
}

fn at(task: TaskId) -> usize {
    task as usize - 1
}

fn change(ctx: &ExecCtx, task: TaskId, how: impl FnOnce(&mut Errand)) -> Result<(), Error> {
    let mut errands = run(ctx)?;
    how(&mut errands[at(task)]);
    RUN.put(ctx, &errands);
    Ok(())
}

impl Program for Errands {
    const NAME: &'static str = ERRANDS;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Errands: tasks_trait));
    type Op = TaskId;
    type Query = ();
    type Reply = Vec<Errand>;

    fn execute(ctx: &ExecCtx, task: TaskId) -> Result<(), Error> {
        <Errands as KeepsWork>::finish(ctx, task)
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Errand>, Error> {
        run(ctx)
    }
}

impl KeepsWork for Errands {
    fn open(ctx: &ExecCtx, work: Work) -> Result<TaskId, Error> {
        let mut errands = run(ctx)?;
        errands.push(Errand {
            work,
            kept_open_until: Vec::new(),
            done: false,
        });
        RUN.put(ctx, &errands);
        Ok(errands.len() as TaskId)
    }

    fn link(ctx: &ExecCtx, task: TaskId, link: String, until_over: bool) -> Result<(), Error> {
        change(ctx, task, |errand| match until_over {
            true => errand.kept_open_until.push(link),
            false => errand.work.links.push(link),
        })
    }

    fn assign(ctx: &ExecCtx, task: TaskId, owner: Option<AccountNumber>) -> Result<(), Error> {
        change(ctx, task, |errand| errand.work.owner = owner)
    }

    fn finish(ctx: &ExecCtx, task: TaskId) -> Result<(), Error> {
        change(ctx, task, |errand| errand.done = true)?;
        let address = ducklink::path(ERRANDS, &[&task.to_string()]);
        let announced = Announced {
            text: "It was run".into(),
            addresses: address.into_iter().collect(),
            kind: "ended".into(),
            by: None,
            settles: true,
            asks: true,
            closed: false,
            related: Vec::new(),
            event: Vec::new(),
        };
        subscriptions_trait::announce(ctx, announced, None);
        Ok(())
    }

    fn stands(ctx: &QueryCtx, task: TaskId) -> Result<Option<TaskStands>, Error> {
        let errands = run(ctx)?;
        Ok(errands.get(at(task)).map(|errand| TaskStands {
            owner: errand.work.owner,
            over: errand.done.then_some(Over::Done),
        }))
    }
}

fn errands(world: &World) -> Vec<Errand> {
    world.chain.query(ERRANDS, &()).unwrap()
}

fn tasks_at(world: &World, promise: PromiseId, breaks: u64) -> Vec<String> {
    let breaks: Vec<BreakOf> = (1..=breaks).map(|n| BreakOf { promise, n }).collect();
    let page = PageRequest::first(10);
    let asked = Query::Tasks { breaks, page };
    let Ok(Reply::Tasks(tasks)) = world.chain.query(PROGRAM, &asked) else {
        panic!("Tasks answers where they are");
    };
    let read = tasks.items.iter().map(|task| task.read().unwrap());
    read.map(|task| task.address).collect()
}

fn suspends_ada(world: &World) {
    world.identity(MAKER, &identity::Op::Suspend { account: world.ada });
}

#[test]
fn a_program_that_shares_only_the_trait_keeps_the_work_until_it_is_run() {
    let world = founded(Some(ERRANDS));
    let promise = world.agreed(sent_within(20));
    world.orders(1..3, false);
    let task = world.promise(promise).task.expect("an errand it opened");
    let [errand] = &errands(&world)[..] else {
        panic!("one break, one errand");
    };
    assert_eq!(errand.work.title, "A paid order is sent within 20 minutes");
    assert_eq!(errand.work.owner, Some(world.ada));
    let [until] = &errand.kept_open_until[..] else {
        panic!("one break keeps it open: {:?}", errand.kept_open_until);
    };
    assert!(until.ends_with("/1/break/1"), "{until}");
    suspends_ada(&world);
    assert_eq!(errands(&world)[0].work.owner, Some(world.bo));
    world.orders(3..5, true);
    assert_eq!(world.stands(promise), Stands::Kept);
    assert_eq!(world.promise(promise).task, Some(task));
    world.chain.submit(signed(MAKER), ERRANDS, &task).unwrap();
    world.passes(0);
    assert_eq!(world.promise(promise).task, None);
}

#[test]
fn work_stays_where_it_was_opened_once_another_program_has_the_role() {
    let mut world = world();
    let promise = world.agreed(sent_within(20));
    world.orders(1..3, false);
    let task = world.works(promise).id;
    world.chain.give_role(tasks_trait::NAME, ERRANDS);
    suspends_ada(&world);
    assert_eq!(world.task(task).owner, Some(world.bo));
    let within_ten = world.terms(sent_within(10));
    let after = world.proposes(within_ten, Some(promise));
    world.orders(3..5, false);
    world.agrees(after);
    assert_eq!(world.works(after).id, task, "it goes on under the next");
    world.the_network_suspends(world.bo);
    assert_eq!(world.task(task).owner, Some(world.cy));
    assert!(errands(&world).is_empty(), "nothing was opened there");
    world.orders(5..7, true);
    world.finishes(task, Status::Done).unwrap();
    assert_eq!(world.promise(after).task, None);
    world.orders(7..9, false);
    assert_eq!(errands(&world).len(), 1, "the next break is opened there");
    let at_tasks = format!("@{}/{task}", task_contract::PROGRAM);
    assert_eq!(
        tasks_at(&world, promise, 1),
        std::slice::from_ref(&at_tasks)
    );
    let there = format!("@{ERRANDS}/1");
    assert_eq!(tasks_at(&world, after, 2), [at_tasks, there]);
}

#[test]
fn a_task_opened_before_it_was_written_down_where_was_opened_at_tasks() {
    let mut world = world();
    let promise = world.agreed(sent_within(20));
    world.orders(1..3, false);
    let task = world.works(promise).id;
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    crate::state::TASK_AT.remove(&ctx, &(promise, 1));
    drop(ctx);
    world.chain.give_role(tasks_trait::NAME, ERRANDS);
    let at_tasks = format!("@{}/{task}", task_contract::PROGRAM);
    assert_eq!(
        tasks_at(&world, promise, 2),
        std::slice::from_ref(&at_tasks)
    );
    world.orders(3..5, true);
    world.finishes(task, Status::Done).unwrap();
    world.orders(5..7, false);
    let first_errand = world.promise(promise).task.unwrap();
    assert_eq!(first_errand, task);
    world.orders(7..9, true);
    world
        .chain
        .submit(signed(MAKER), ERRANDS, &first_errand)
        .unwrap();
    world.passes(0);
    world.orders(9..11, false);
    let work = errands(&world);
    let brief = &work[1].work.brief;
    assert!(brief.contains(&at_tasks));
    assert!(brief.contains(&format!("@{ERRANDS}/{first_errand}")));
}

#[test]
fn a_network_that_keeps_no_work_breaks_its_promises_and_opens_one_once_it_does() {
    let mut world = founded(None);
    let promise = world.agreed(sent_within(20));
    world.orders(1..3, false);
    assert_eq!(world.stands(promise), Stands::Broken);
    assert_eq!(world.promise(promise).task, None);
    world
        .chain
        .give_role(tasks_trait::NAME, task_contract::PROGRAM);
    let case = None;
    world.submit(MAKER, &Op::Tend { promise, case }).unwrap();
    world.passes(0);
    assert_eq!(world.works(promise).owner, Some(world.ada));
}
