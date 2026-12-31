//! Whoever manages an agent has it hide what it reads and thinks, by acp's own op or by the one every program
//! that does turns whole may take, and both say the same of it.
use super::*;

/// The op of each road there is.
const ROADS: [fn(AccountNumber, bool) -> Vec<u8>; 2] = [by_its_own_op, by_the_trait];

fn by_its_own_op(agent: AccountNumber, hidden: bool) -> Vec<u8> {
    abi::encode(&Op::HideSteps { agent, hidden })
}

fn by_the_trait(agent: AccountNumber, hidden: bool) -> Vec<u8> {
    let hide = provider::Op::HideSteps { agent, hidden };
    Sealed::of::<provider::Op>(&hide).bytes()
}

impl World {
    fn is_hidden(&self) -> bool {
        let agent = self.agent;
        let asked = Query::HidesSteps { agent };
        let told: Reply = self.chain.query(PROGRAM, &asked).unwrap();
        let Reply::HidesSteps(is_hidden) = told else {
            panic!("acp says whether it hides them, not {told:?}");
        };
        let asked = provider::Query::Of {
            provider: PROGRAM.into(),
            asker: Some(agent),
        };
        let asked = Sealed::of::<provider::Op>(&asked);
        let reply = self.chain.query(PROGRAM, &asked).unwrap();
        let provider::Reply::Provider(Some(provider)) = reply else {
            panic!("acp knows what it is asked after: {reply:?}");
        };
        let by_the_trait = provider.read().unwrap().hides_steps.0;
        assert_eq!(by_the_trait, Some(is_hidden));
        is_hidden
    }

    fn sends(&self, key: &[u8], op: Vec<u8>) -> Result<(), Error> {
        self.chain.submit_raw(by(key), PROGRAM, op).map(drop)
    }
}

#[test]
fn an_agent_shows_its_steps_until_its_manager_hides_them_and_again_once_they_say_so() {
    for hides in ROADS {
        let world = world();
        assert!(!world.is_hidden());
        for hidden in [true, true, false] {
            let refused = world.sends(OTHER_KEY, hides(world.agent, hidden));
            assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
            world.sends(OWNER_KEY, hides(world.agent, hidden)).unwrap();
            assert_eq!(world.is_hidden(), hidden);
        }
        let of_nobodys = world.sends(OWNER_KEY, hides(world.owner, true));
        assert_eq!(of_nobodys.unwrap_err().code, code::UNAUTHORIZED);
    }
}

#[test]
fn an_agent_that_is_handed_on_hides_until_whoever_manages_it_now_shows_its_steps() {
    let world = world();
    let hides = |hidden| by_its_own_op(world.agent, hidden);
    world.sends(OWNER_KEY, hides(true)).unwrap();
    let handed_on = identity::Op::SetManager {
        account: world.agent,
        manager: world.other,
    };
    identity_op(&world.chain, OWNER_KEY, &handed_on);
    assert!(world.is_hidden());
    let refused = world.sends(OWNER_KEY, hides(false)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.sends(OTHER_KEY, hides(false)).unwrap();
    assert!(!world.is_hidden());
}
