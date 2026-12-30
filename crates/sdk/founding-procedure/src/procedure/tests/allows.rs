//! What the apps that work from the start may do on the founder's computer: the powers named for each and
//! no more, with nothing asked, and an app its founder left out stays out as a founding goes on.
use ::program::Program;
use ::program::requires::Halo;

use super::*;
use crate::procedure::allows::FROM_THE_START;
use crate::procedure::folder;

const EGRESS: &str = egress_contract::PROGRAM;
const METRICS: &str = metrics_contract::PROGRAM;
const MODEL: &str = model::PROGRAM;

fn placed(fake: &Fake) -> Vec<String> {
    let mut placed = fake.chain.borrow().placed.clone();
    placed.sort();
    placed
}

fn leaves_out(fake: &Fake, program: &str) {
    let mut chain = fake.chain.borrow_mut();
    chain.let_in.remove(program);
    chain.placed.retain(|it| it != program);
}

#[test]
fn the_three_work_from_the_start_by_the_powers_named_for_them_and_nothing_is_asked() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    assert!(fake.asked.borrow().is_empty());
    let every = ["crosspond", EGRESS, METRICS, MODEL, WORKSPACE];
    assert_eq!(placed(&fake), every);
    let named = FROM_THE_START.map(|(program, powers)| (program.to_owned(), powers.to_vec()));
    assert_eq!(fake.chain.borrow().let_in, BTreeMap::from(named));
    let sent = fake.sent.borrow();
    let at = |op: &str| sent.iter().position(|sent| sent == op).unwrap();
    assert!(at("halo Claim") < at("halo AllowProgram"));
    assert!(at("halo AllowProgram") < at("valset Vote"));
}

#[test]
fn each_is_let_in_to_all_it_needs_there_and_to_nothing_its_code_does_not_name() {
    let stated: [(&str, Option<Halo>); 3] = [
        (MODEL, model::Model::REQUIRES.halo),
        (WORKSPACE, workspace::Workspace::REQUIRES.halo),
        (EGRESS, egress::Egress::REQUIRES.halo),
    ];
    for ((program, powers), (stating, stated)) in FROM_THE_START.into_iter().zip(stated) {
        assert_eq!(program, stating);
        let Halo {
            grants, optional, ..
        } = stated.expect("it works on a computer");
        let mut needs = grants.iter().filter(|need| halo::over_a_computer(**need));
        assert!(
            needs.all(|need| powers.contains(need)),
            "{program} needs a power there that no person has said yes to"
        );
        let names = |power| grants.contains(power) || optional.contains(power);
        assert!(
            powers.iter().all(names),
            "{program} is let in to more than it asks for"
        );
    }
}

#[test]
fn a_founding_that_goes_on_keeps_out_an_app_its_founder_left_out() {
    for program in [EGRESS, MODEL, WORKSPACE] {
        let fake = Fake::default();
        run(&fake, new()).unwrap();
        leaves_out(&fake, program);
        let stood = placed(&fake);
        run(&fake, resume(Action::Continue)).unwrap();
        assert_eq!(placed(&fake), stood, "{program}");
        assert!(!fake.chain.borrow().let_in.contains_key(program));
    }
}

#[test]
fn a_founder_who_left_egress_out_is_promised_no_updates() {
    let fake = Fake::default();
    recommending(Some(RECOMMENDED), &fake, new()).unwrap();
    leaves_out(&fake, EGRESS);
    fake.showings.borrow_mut().clear();
    recommending(Some(RECOMMENDED), &fake, resume(Action::Continue)).unwrap();
    assert_eq!(whose_updates(&fake), [""]);
}

#[test]
fn a_founder_who_left_the_commands_out_is_told_the_team_runs_none_there() {
    let fake = Fake {
        unpooled: true,
        said: RefCell::new([choose("later"), choose("later")].into()),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    leaves_out(&fake, WORKSPACE);
    run(&fake, resume(Action::Continue)).unwrap();
    let asked = fake.asked.borrow();
    let told: Vec<bool> = asked
        .iter()
        .map(|input| input.caption.contains(&folder::told(Works::Later)))
        .collect();
    assert_eq!(told, [false, true]);
}

#[test]
fn a_founding_that_stopped_before_they_started_starts_them_as_it_goes_on() {
    let fake = Fake {
        running: Some(vec![MODEL, EGRESS]),
        ..Fake::default()
    };
    fake.chain.borrow_mut().founder = Some(FOUNDER_ACCOUNT);
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(placed(&fake), [EGRESS, MODEL]);
}

#[test]
fn a_network_of_an_earlier_pack_is_told_the_yes_in_the_one_list_its_halo_keeps() {
    let fake = Fake {
        keeps_one_list: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let every = ["crosspond", EGRESS, METRICS, MODEL, WORKSPACE];
    assert_eq!(placed(&fake), every);
    let sent = ops(&fake, "halo");
    let allowed = sent.iter().filter(|op| *op == "halo ChangeAllowed");
    assert_eq!(allowed.count(), 3);
}
