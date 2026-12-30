//! What a computer says of a person's plan, and what whoever asks after one of their agents is told of it.
use harness_provider_trait::{Lasts, Left, Plan};

use super::*;

fn a_week(used: u32) -> Limit {
    Limit {
        name: Some("Weekly".into()),
        part: None,
        lasts: Some(Lasts::Minutes(10_080)),
        used,
        resets: None,
    }
}

fn half() -> Told {
    Told::Read(vec![a_week(500_000).into()])
}

impl World {
    fn plans(&self, agent: Option<AccountNumber>) -> Vec<Plan> {
        let asked = provider::Query::Of {
            provider: PROGRAM.into(),
            asker: agent,
        };
        let asked = Sealed::of::<provider::Op>(&asked);
        let reply = self.chain.query(PROGRAM, &asked).unwrap();
        let provider::Reply::Provider(Some(provider)) = reply else {
            panic!("acp knows what it is asked after: {reply:?}");
        };
        let plans = provider.read().unwrap().plans.0;
        if let Some(agent) = agent {
            let provider = PROGRAM.to_owned();
            let asked = Query::Plans { agent, provider };
            let told: Reply = self.chain.query(PROGRAM, &asked).unwrap();
            assert_eq!(
                told,
                Reply::Plans(plans.clone()),
                "whoever asks is told the same"
            );
        }
        plans.iter().map(|plan| plan.read().unwrap()).collect()
    }

    /// How much of the one plan of this agent is used.
    fn left(&self) -> Left {
        let [plan] = self.plans(Some(self.agent)).try_into().unwrap();
        assert_eq!((plan.owner, plan.name.as_str()), (self.owner, CODER));
        plan.left
    }

    fn tells(&self, node: [u8; 32], left: Told) -> Result<(), Error> {
        self.tells_of(node, CODER, left)
    }

    fn tells_of(&self, node: [u8; 32], command: &str, left: Told) -> Result<(), Error> {
        let session = Some("s-9".to_owned());
        let command = command.to_owned();
        let left = Op::Left {
            command,
            session,
            left,
        };
        self.says(node, &left)
    }

    fn now(&self) -> u64 {
        self.chain.env(PROGRAM).time
    }

    fn is_read(&self, at: u64, used_since: bool) {
        let limits = vec![a_week(500_000).into()];
        let read = Left::Read {
            at,
            used_since,
            limits,
        };
        assert_eq!(self.left(), read);
    }
}

#[test]
fn what_a_computer_read_of_a_plan_stands_with_its_time_until_it_reads_again() {
    let world = world();
    assert_eq!(world.left(), Left::NotYet);
    world.tells(NODE, Told::Unread).unwrap();
    let at = world.now();
    assert_eq!(world.left(), Left::Unread { at });
    world.tells(NODE, half()).unwrap();
    world.is_read(at, false);
    world.a_block_later();
    let id = world.begun();
    world.is_read(at, false);
    world.ends(id, None).unwrap();
    world.is_read(at, true);
    world.tells(NODE, Told::Unread).unwrap();
    world.is_read(at, true);
    world.tells(NODE, half()).unwrap();
    world.is_read(world.now(), false);
    world.tells(NODE, Told::Unsaid).unwrap();
    assert_eq!(world.left(), Left::Unsaid);
    assert_eq!(world.plans(None), [], "nobody's plan is named unasked");
}

#[test]
fn a_look_that_failed_leaves_the_figures_before_it_as_of_their_time() {
    let world = world();
    world.tells(NODE, half()).unwrap();
    world.tells(NODE, Told::Unread).unwrap();
    world.is_read(world.now(), true);
}

#[test]
fn an_answer_used_of_the_plan_however_it_ended_and_a_turn_that_never_began_did_not() {
    let world = world();
    world.tells(NODE, half()).unwrap();
    let at = world.now();
    let id = world.asks_for_a_turn();
    world.withdraws();
    assert_eq!(world.stage(id), None);
    world.is_read(at, false);
    world.begun();
    world.withdraws();
    world.is_read(at, true);
}

#[test]
fn a_plan_is_its_persons_and_counts_by_the_command_as_they_approved_it() {
    let world = world();
    world.tells(NODE, half()).unwrap();
    let second = agent_of(&world.chain, OWNER_KEY, "Fern");
    assert_eq!(world.plans(Some(second)), world.plans(Some(world.agent)));
    let of_another = agent_of(&world.chain, OTHER_KEY, "Moss");
    assert_eq!(world.plans(Some(of_another)), []);
    let elsewhere = halo_contract::Command {
        folder: "/home/ada/shed".into(),
        ..command(CODER, Some([9; 32]))
    };
    approves_as(&world.chain, OWNER_KEY, NODE, CODER, elsewhere);
    assert_eq!(world.left(), Left::NotYet);
}

#[test]
fn each_computer_that_may_answer_has_a_plan_of_its_own() {
    let world = world();
    approves(&world.chain, SPARE, CODER, Some([9; 32]));
    world.tells(SPARE, half()).unwrap();
    let left = world.plans(Some(world.agent)).into_iter();
    let mut left: Vec<Left> = left.map(|plan| plan.left).collect();
    left.sort_by_key(|left| *left != Left::NotYet);
    let [Left::NotYet, Left::Read { .. }] = left.as_slice() else {
        panic!("one was read and one was not: {left:?}");
    };
}

#[test]
fn a_computer_tells_of_what_was_approved_on_it_alone_and_within_bounds() {
    let world = world();
    let elsewhere = world.tells(SPARE, half()).unwrap_err();
    assert_eq!(elsewhere.code, code::WRONG_STATE);
    let another = world.tells_of(NODE, "shed", half()).unwrap_err();
    assert_eq!(another.code, code::WRONG_STATE);
    let long = |letters: usize| Limit {
        part: Some("é".repeat(letters)),
        ..a_week(1)
    };
    let of = |limits: Vec<Limit>| Told::Read(limits.into_iter().map(Into::into).collect());
    world.tells(NODE, of(vec![long(LONGEST_NAME)])).unwrap();
    world.tells(NODE, of(vec![a_week(1); MOST_LIMITS])).unwrap();
    for beyond in [
        of(vec![long(LONGEST_NAME + 1)]),
        of(vec![a_week(1); MOST_LIMITS + 1]),
        Told::Read(vec![abi::open::Open::carried(vec![9])]),
    ] {
        let refused = world.tells(NODE, beyond).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
}
