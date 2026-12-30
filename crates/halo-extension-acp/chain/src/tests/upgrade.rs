//! What the builds kept that tied an agent to one command, brought to what this one reads.
use super::commands::takes_now;
use super::*;
use crate::upgrade::{HandedByTie, MOVES, Remembered, TALKS, TIES, Tie};

const SINCE: u64 = 5;

fn tied(world: &World, command: &str) -> Tie {
    Tie {
        node: NODE.to_vec(),
        command: command.into(),
        questions_allowed: true,
        by: world.owner,
        since: SINCE,
    }
}

fn remembered(since: u64) -> Remembered {
    Remembered {
        session: "s-1".into(),
        since,
    }
}

impl World {
    fn runs(&self) -> ExecCtx {
        self.chain.host(PROGRAM).exec(self.chain.env(PROGRAM))
    }

    fn walks(&self) {
        moves::walked(|| self.runs(), MOVES);
    }
}

#[test]
fn a_talk_goes_on_and_a_yes_to_every_step_stands_for_the_command_an_agent_was_tied_to() {
    let world = world();
    let talk = |name: &str| (world.agent, name.to_owned());
    let ctx = world.runs();
    TIES.put(&ctx, &world.agent, &tied(&world, CODER));
    TALKS.put(&ctx, &talk(TALK), &remembered(SINCE));
    TALKS.put(&ctx, &talk(KITCHEN), &remembered(SINCE - 1));
    drop(ctx);
    world.walks();
    assert!(world.knows(PROGRAM, TALK));
    assert!(
        !world.knows(PROGRAM, KITCHEN),
        "it was begun by another command"
    );
    world.asks_by(PROGRAM);
    assert!(world.handed(NODE)[0].questions_allowed);
    let ctx = world.reads();
    assert_eq!(TIES.all(&ctx).unwrap(), []);
    assert_eq!(TALKS.all(&ctx).unwrap(), []);
}

#[test]
fn a_yes_of_a_tie_whose_command_was_taken_back_is_let_go() {
    let world = world();
    let ctx = world.runs();
    TIES.put(&ctx, &world.agent, &tied(&world, "another"));
    drop(ctx);
    world.walks();
    assert_eq!(questions::ALLOWED.all(&world.reads()).unwrap(), []);
}

#[test]
fn a_turn_open_at_the_upgrade_goes_on() {
    let world = world();
    let id = world.begun();
    let as_before = |ask: &[u8]| {
        let handed: Handed = abi::decode(ask).unwrap();
        let before = HandedByTie {
            agent: handed.agent,
            command: handed.command,
            by: handed.by,
            questions_allowed: handed.questions_allowed,
            since: SINCE,
            body: handed.body,
        };
        Ok(Some(abi::encode(&before)))
    };
    let now = world.handed(NODE);
    halo_queue::recode_asks(&world.runs(), None, 10, as_before).unwrap();
    world.walks();
    assert_eq!(world.handed(NODE), now);
    world.ends(id, None).unwrap();
}

#[test]
fn an_agent_stays_on_the_computer_that_keeps_most_of_its_talks() {
    let world = world();
    approves(&world.chain, SPARE, CODER, Some([9; 32]));
    let ctx = world.runs();
    for (talk, node) in [(TALK, SPARE), (KITCHEN, SPARE), ("room/shed", NODE)] {
        let session = Session {
            session: "s-1".into(),
            node: node.to_vec(),
            command: CODER.into(),
        };
        SESSIONS.put(&ctx, &(world.agent, talk.to_owned()), &session);
    }
    drop(ctx);
    world.walks();
    let id = world.asks_by_in(PROGRAM, "room/attic");
    assert!(takes_now(&world, NODE, &[id]).is_empty());
    assert_eq!(takes_now(&world, SPARE, &[id]), [id]);
}
