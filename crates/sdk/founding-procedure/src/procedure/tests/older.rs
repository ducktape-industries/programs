//! A founding that goes on with a network an earlier pack founded, whose halo knows no `Place`: its own ops put
//! the same programs there, and what its founder left out stays out.
use super::placing::{placed, takes_off};
use super::*;
use crate::procedure::team;

const EGRESS: &str = egress_contract::PROGRAM;
const METRICS: &str = metrics_contract::PROGRAM;
const MODEL: &str = model::PROGRAM;

fn knowing(halo: Knows) -> Fake {
    Fake {
        halo,
        ..Fake::default()
    }
}

#[test]
fn an_older_halo_is_told_the_yes_and_whom_each_is_for_by_the_ops_it_knows() {
    for (knows, yes) in [
        (Knows::EachYes, "halo AllowProgram"),
        (Knows::OneYesForAll, "halo ChangeAllowed"),
    ] {
        let fake = knowing(knows);
        run(&fake, new()).unwrap();
        let every = ["crosspond", EGRESS, METRICS, MODEL, WORKSPACE];
        assert_eq!(placed(&fake), every);
        let sent = ops(&fake, "halo");
        assert_eq!(sent.iter().filter(|op| *op == yes).count(), 3);
        let chain = fake.chain.borrow();
        assert!(chain.attached, "the network places what works for it");
        let chief = (chain.agents.iter()).find(|(name, ..)| name == team::names()[0]);
        assert_eq!(chain.lent, [chief.unwrap().1]);
    }
}

#[test]
fn what_a_founder_left_out_as_an_earlier_pack_asked_them_stays_out() {
    for program in [EGRESS, MODEL, WORKSPACE] {
        let fake = knowing(Knows::EachYes);
        run(&fake, new()).unwrap();
        takes_off(&fake, program);
        let stood = placed(&fake);
        run(&fake, resume(Action::Continue)).unwrap();
        assert_eq!(placed(&fake), stood, "{program}");
        assert!(!fake.chain.borrow().let_in.contains_key(program));
    }
}

#[test]
fn an_older_founding_that_stopped_before_the_team_puts_workspace_there_as_it_goes_on() {
    let fake = knowing(Knows::EachYes);
    run(&fake, new()).unwrap();
    fake.chain.borrow_mut().placed.retain(|it| it != WORKSPACE);
    run(&fake, resume(Action::Continue)).unwrap();
    assert!(placed(&fake).contains(&WORKSPACE.to_owned()));
}
