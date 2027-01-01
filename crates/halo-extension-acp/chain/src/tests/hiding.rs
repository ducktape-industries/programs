//! Whoever manages an agent has it hide what it reads and thinks, by acp's own op. The `harness-provider` trait
//! says how it stands and carries that op, turned the other way, for whoever draws a switch.
use super::*;

fn hides(agent: AccountNumber, hidden: bool) -> Vec<u8> {
    abi::encode(&Op::HideSteps { agent, hidden })
}

impl World {
    fn is_hidden(&self) -> bool {
        let agent = self.agent;
        let asked = Query::HidesSteps { agent };
        let told: Reply = self.chain.query(PROGRAM, &asked).unwrap();
        let Reply::HidesSteps(is_hidden) = told else {
            panic!("acp says whether it hides them, not {told:?}");
        };
        let provider = self.says_of(Some(agent));
        assert_eq!(provider.hides_steps.0, Some(is_hidden));
        assert_eq!(provider.switches_hiding.0, Some(hides(agent, !is_hidden)));
        is_hidden
    }

    fn says_of(&self, asker: Option<AccountNumber>) -> provider::Provider {
        let asked = provider::Query::Of {
            provider: PROGRAM.into(),
            asker,
        };
        let asked = Sealed::of::<provider::Op>(&asked);
        let reply = self.chain.query(PROGRAM, &asked).unwrap();
        let provider::Reply::Provider(Some(provider)) = reply else {
            panic!("acp knows what it is asked after: {reply:?}");
        };
        provider.read().unwrap()
    }

    fn sends(&self, key: &[u8], op: Vec<u8>) -> Result<(), Error> {
        self.chain.submit_raw(by(key), PROGRAM, op).map(drop)
    }
}

#[test]
fn an_agent_shows_its_steps_until_its_manager_hides_them_and_again_once_they_say_so() {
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

#[test]
fn a_provider_nobody_asks_for_says_nothing_of_hiding() {
    let provider = world().says_of(None);
    assert_eq!(provider.hides_steps.0, None);
    assert_eq!(provider.switches_hiding.0, None);
}

#[test]
fn an_agent_that_is_handed_on_hides_until_whoever_manages_it_now_shows_its_steps() {
    let world = world();
    let hides = |hidden| hides(world.agent, hidden);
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
