//! What a program that listens at a figure hears of its readings.
use std::cell::RefCell;

use subscriptions::Announcement;

use super::*;

const DESK: &str = "desk";

thread_local! {
    static HEARD: RefCell<Vec<Announcement>> = const { RefCell::new(Vec::new()) };
}

struct Desk;

impl Program for Desk {
    const NAME: &'static str = DESK;
    type Op = Announcement;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, heard: Announcement) -> Result<(), Error> {
        HEARD.with_borrow_mut(|all| all.push(heard));
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn listens(world: &World, figure: &str) {
    HEARD.take();
    let mut chain = world.chain.borrow_mut();
    chain.seat::<Desk>(DESK);
    let subscribe = subscriptions::Op::Subscribe {
        address: ducklink::path(PROGRAM, &[figure]).unwrap(),
        deliver: Vec::new(),
    };
    let desk = Origin::Program(DESK.into());
    chain
        .submit(desk, subscriptions::PROGRAM, &subscribe)
        .unwrap();
}

fn heard() -> Vec<String> {
    let heard = HEARD.take().into_iter().map(|heard| heard.kind);
    heard.collect()
}

#[test]
fn a_figure_with_nothing_in_it_is_told_as_read_each_round() {
    let world = network();
    world.installs::<Shops>();
    let figure = world.defines(waiting(true));
    listens(&world, &figure);
    world.rounds(1);
    assert_eq!(heard(), [READ]);
    assert_eq!(world.newest(&figure), Vec::new());
    world.shop("Mill", 4, 100);
    world.rounds(2);
    assert_eq!(heard(), [READ, READ]);
}

#[test]
fn a_count_of_which_nothing_ever_came_is_told_as_read_once_its_computer_told() {
    let world = network();
    listens(&world, Counted::QueriesCut.name());
    let queries = tells(&[(Some(SHOP), None, Counted::Queries, 50)]);
    world.submit(HERE, &queries).unwrap();
    world.settles();
    assert_eq!(heard(), [READ]);
    let free = tells(&[(None, None, Counted::DiskFree, 70)]);
    world.rounds(1);
    world.submit(HERE, &free).unwrap();
    world.settles();
    assert_eq!(
        heard(),
        Vec::<String>::new(),
        "its halo told, and its node counts that"
    );
}
