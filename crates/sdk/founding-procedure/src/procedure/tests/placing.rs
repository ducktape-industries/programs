//! What works on the founder's computer from the start: by the powers named for each and no more, with nothing
//! asked and for whom each is, and what its founder took off stays off as a founding goes on.
use ::program::Program;
use ::program::requires::Halo;

use super::*;
use crate::procedure::folder;
use crate::procedure::placing::FROM_THE_START;

const EGRESS: &str = egress_contract::PROGRAM;
const METRICS: &str = metrics_contract::PROGRAM;
const MODEL: &str = model::PROGRAM;

pub(super) fn placed(fake: &Fake) -> Vec<String> {
    let mut placed = fake.chain.borrow().placed.clone();
    placed.sort();
    placed
}

pub(super) fn takes_off(fake: &Fake, program: &str) {
    let mut chain = fake.chain.borrow_mut();
    chain.let_in.remove(program);
    chain.answers.remove(program);
    chain.placed.retain(|it| it != program);
}

#[test]
fn each_works_from_the_start_by_the_powers_named_for_it_and_nothing_is_asked() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    assert!(fake.asked.borrow().is_empty());
    let every = ["crosspond", EGRESS, METRICS, MODEL, WORKSPACE];
    assert_eq!(placed(&fake), every);
    let named = FROM_THE_START.map(|(program, powers)| (program.to_owned(), powers.to_vec()));
    assert_eq!(fake.chain.borrow().let_in, BTreeMap::from(named));
    let sent = fake.sent.borrow();
    let at = |op: &str| sent.iter().position(|sent| sent == op).unwrap();
    assert!(at("halo Claim") < at("halo Place"));
    assert!(at("halo Place") < at("valset Vote"));
}

#[test]
fn an_agents_call_and_a_page_from_outside_come_here_for_everyone_and_the_rest_answers_its_founder()
{
    let fake = Fake {
        way: "later",
        unpooled: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let chain = fake.chain.borrow();
    assert_eq!(chain.works_for_the_network, [MODEL, EGRESS]);
    let its_founder = || Some(vec![FOUNDER_ACCOUNT]);
    let answers = [
        ("crosspond", its_founder()),
        (EGRESS, None),
        (METRICS, its_founder()),
        (MODEL, None),
        (WORKSPACE, its_founder()),
    ];
    let answers = answers.map(|(program, answers)| (program.to_owned(), answers));
    assert_eq!(chain.answers, BTreeMap::from(answers));
}

#[test]
fn each_is_let_in_to_all_it_needs_there_and_to_nothing_its_code_does_not_name() {
    let stated: [(&str, Option<Halo>); 4] = [
        (MODEL, model::Model::REQUIRES.halo),
        (WORKSPACE, workspace::Workspace::REQUIRES.halo),
        (EGRESS, egress::Egress::REQUIRES.halo),
        (METRICS, metrics::Metrics::REQUIRES.halo),
    ];
    for ((program, powers), (stating, stated)) in FROM_THE_START.into_iter().zip(stated) {
        assert_eq!(program, stating);
        let Halo {
            grants, optional, ..
        } = stated.expect("it works on a computer");
        let mut needs = grants.iter().filter(|need| halo::named_by_place(**need));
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
fn an_agents_commands_are_kept_to_their_folder_wherever_the_computer_can_name_that() {
    let lets_in = |fake: Fake| {
        run(&fake, new()).unwrap();
        let chain = fake.chain.borrow();
        chain.let_in.get(WORKSPACE).cloned()
    };
    let by = |power| Some(vec![halo::Capability::Workdir, power]);
    assert_eq!(lets_in(Fake::default()), by(halo::Capability::Confined));
    let older = Fake {
        has_an_older_core: true,
        ..Fake::default()
    };
    assert_eq!(lets_in(older), by(halo::Capability::Shell));
    let cannot = Fake {
        unconfined: true,
        ..Fake::default()
    };
    assert_eq!(
        lets_in(cannot),
        None,
        "nobody was asked for a shell in its place"
    );
}

#[test]
fn what_its_founder_took_off_stays_off_as_the_founding_goes_on() {
    for program in ["crosspond", EGRESS, METRICS, MODEL, WORKSPACE] {
        let fake = Fake::default();
        run(&fake, new()).unwrap();
        takes_off(&fake, program);
        let stood = placed(&fake);
        run(&fake, resume(Action::Continue)).unwrap();
        assert_eq!(placed(&fake), stood, "{program}");
        assert!(!fake.chain.borrow().let_in.contains_key(program));
    }
}

#[test]
fn a_founder_who_took_the_commands_off_is_told_the_team_runs_none_there() {
    let fake = Fake {
        unpooled: true,
        said: RefCell::new([choose("later"), choose("later")].into()),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    takes_off(&fake, WORKSPACE);
    run(&fake, resume(Action::Continue)).unwrap();
    let asked = fake.asked.borrow();
    let told: Vec<bool> = asked
        .iter()
        .map(|input| input.caption.contains(folder::told(Works::Later).unwrap()))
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
fn a_network_from_before_place_is_told_to_update_before_its_founding_goes_on() {
    let fake = Fake {
        knows_no_place: true,
        ..Fake::default()
    };
    fake.chain.borrow_mut().founder = Some(FOUNDER_ACCOUNT);
    let stopped = run(&fake, resume(Action::Continue)).unwrap_err();
    assert!(stopped.contains("update it in Software"), "{stopped}");
    assert_eq!(placed(&fake), Vec::<String>::new());
}
