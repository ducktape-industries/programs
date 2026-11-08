//! SetExtensions: the vote or harness's name holder names the programs harness tells as a
//! conversation's frames settle, as it compacts and as it closes, each told through the scheduler
//! the block after, under its own tag.
use super::*;

const EXTENSION: &str = "narrative";
const TAG: [u8; 1] = [0];

fn vote() -> Origin {
    Origin::Program(::program::MockHost::role(abi::role::VALIDATORS))
}

fn extensions() -> Vec<Extension> {
    vec![Extension {
        program: EXTENSION.into(),
        deliver: TAG.to_vec(),
    }]
}

fn told(chain: &MockChain) -> Vec<Settled> {
    let mut told = Vec::new();
    for height in 1..=8 {
        let asked = scheduler::Query::Due {
            height,
            after: None,
            limit: None,
        };
        let scheduler::Reply::Due { entries, .. } =
            chain.query(scheduler::PROGRAM, &asked).unwrap()
        else {
            panic!("Due answers as Due")
        };
        for entry in entries {
            if entry.target != EXTENSION {
                continue;
            }
            let (tag, settled) = entry.payload.split_at(TAG.len());
            assert_eq!(tag, TAG);
            told.push(abi::decode(settled).unwrap());
        }
    }
    told
}

#[test]
fn only_the_vote_or_the_names_holder_names_the_extensions() {
    let world = world();
    let set = Op::SetExtensions {
        extensions: extensions(),
    };
    assert!(world.chain.submit(signed(BO), PROGRAM, &set).is_err());
    world.chain.submit(vote(), PROGRAM, &set).unwrap();
    let Reply::Extensions(listed) = world.chain.query(PROGRAM, &Query::Extensions).unwrap() else {
        panic!("Extensions answers as Extensions")
    };
    assert_eq!(listed, extensions());
}

#[test]
fn a_conversation_is_told_as_it_compacts_and_as_it_closes() {
    let world = world();
    let chain = &world.chain;
    let set = Op::SetExtensions {
        extensions: extensions(),
    };
    chain.submit(vote(), PROGRAM, &set).unwrap();
    let thread = world.opened("m1", "remember the plan", Some(2_000));
    chain.at(3, 0);
    model_says_after(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
        1000,
    );
    world.mention("m2", "and now?");
    assert_eq!(told(chain), Vec::new(), "a post or a turn settles nothing");

    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    assert_eq!(told(chain), vec![Settled { thread }]);

    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert_eq!(told(chain), vec![Settled { thread }, Settled { thread }]);
}

#[test]
fn with_no_extensions_nothing_is_told() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(2_000));
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert_eq!(told(chain), Vec::new());
}
