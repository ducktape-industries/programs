//! What each app may do on the founder's computer: asked once, app by app, before any runs there, with
//! nothing ticked, and only what the founder ticked is placed.
use super::*;
use crate::procedure::folder;

const EGRESS: &str = egress_contract::PROGRAM;
const METRICS: &str = metrics_contract::PROGRAM;
const MODEL: &str = model::PROGRAM;

fn leaving_out(leaves_out: Vec<&'static str>) -> Fake {
    Fake {
        leaves_out,
        ..Fake::default()
    }
}

fn placed(fake: &Fake) -> Vec<String> {
    let mut placed = fake.chain.borrow().placed.clone();
    placed.sort();
    placed
}

#[test]
fn each_app_is_asked_about_by_name_with_all_it_would_do_before_any_is_placed() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let asked = fake.allows.borrow();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        offered(&asked[0]),
        [
            (ALL, "All of these", ""),
            (
                MODEL,
                "Models: use the internet and keep keys and sign-ins there sealed",
                ""
            ),
            (
                WORKSPACE,
                "Workspace: keep files in a folder of its own and run any command as you",
                ""
            ),
            (EGRESS, "Egress: use the internet", ""),
            (LATER, "None of these yet", ""),
        ]
    );
    let InputKind::Choose { choices, many } = &asked[0].kind else {
        panic!("{:?}", asked[0].kind);
    };
    assert!(*many && choices.iter().all(|row| !row.chosen));
    let sent = fake.sent.borrow();
    let at = |op: &str| sent.iter().position(|sent| sent == op).unwrap();
    assert!(at("halo Claim") < at("halo AllowProgram"));
    assert!(at("halo AllowProgram") < at("valset Vote"));
    let every = ["crosspond", EGRESS, METRICS, MODEL, WORKSPACE];
    assert_eq!(placed(&fake), every);
}

#[test]
fn an_app_left_out_is_not_placed_and_the_network_opens_without_what_it_does() {
    let fake = leaving_out(vec![WORKSPACE]);
    run(&fake, new()).unwrap();
    assert_eq!(placed(&fake), ["crosspond", EGRESS, METRICS, MODEL]);
    assert!(!fake.chain.borrow().agents.is_empty(), "the team is made");

    let fake = leaving_out(vec![EGRESS]);
    recommending(Some(RECOMMENDED), &fake, new()).unwrap();
    assert_eq!(placed(&fake), ["crosspond", METRICS, MODEL, WORKSPACE]);
    assert!(fake.chain.borrow().catalog.is_none());

    let fake = leaving_out(vec![MODEL]);
    run(&fake, new()).unwrap();
    assert_eq!(placed(&fake), ["crosspond", EGRESS, METRICS, WORKSPACE]);
    assert!(fake.asked.borrow().is_empty(), "no AI is asked for");
    let rooms: Vec<&str> = starting_team::rooms().collect();
    assert_eq!(fake.chain.borrow().rooms, rooms);
    assert!(ops(&fake, "ducktape-industries/conversations").is_empty());
}

#[test]
fn without_egress_the_network_still_wants_its_updates_and_the_founder_is_told_where_they_start() {
    let fake = leaving_out(vec![EGRESS]);
    recommending(Some(RECOMMENDED), &fake, new()).unwrap();
    let chain = fake.chain.borrow();
    let Recommended {
        network,
        name,
        origin,
    } = RECOMMENDED;
    assert_eq!(chain.reached, [(network, origin.to_owned())]);
    assert!(!chain.followed.is_empty() & chain.installer.is_some());
    let told = format!(
        "Updates from {name} do not come yet, since you left Egress out. Network settings says how to start them."
    );
    assert_eq!(whose_updates(&fake), ["", told.as_str()]);
}

#[test]
fn the_question_says_that_updates_come_through_egress_where_it_asks_of_egress() {
    let told = format!(
        "Updates from {} come through Egress and install by themselves.",
        RECOMMENDED.name
    );
    let says = |recommended, running| {
        let fake = Fake {
            running,
            ..Fake::default()
        };
        recommending(recommended, &fake, new()).unwrap();
        let asked = fake.allows.borrow();
        asked.iter().any(|input| input.caption.contains(&told))
    };
    assert!(says(Some(RECOMMENDED), None));
    assert!(!says(None, None), "a pack that recommends none");
    let no_releases = vec![crosspond::PROGRAM, EGRESS];
    assert!(!says(Some(RECOMMENDED), Some(no_releases)));
}

#[test]
fn a_founder_who_leaves_the_commands_out_is_told_the_team_runs_none_there() {
    let fake = Fake {
        unpooled: true,
        ..leaving_out(vec![WORKSPACE])
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    assert!(asked[0].caption.contains(&folder::told(Works::Later)));
}

#[test]
fn all_of_them_are_let_in_by_the_one_row_that_says_so() {
    for ids in [vec![ALL], vec![ALL, MODEL]] {
        let ids: Vec<String> = ids.into_iter().map(str::to_owned).collect();
        let fake = Fake {
            allows_said: RefCell::new([Reply::Chosen(ids)].into()),
            ..Fake::default()
        };
        run(&fake, new()).unwrap();
        let every = ["crosspond", EGRESS, METRICS, MODEL, WORKSPACE];
        assert_eq!(placed(&fake), every);
    }
}

#[test]
fn none_of_them_is_let_in_by_the_row_that_says_so_whatever_else_is_ticked() {
    let said = [vec![], vec![LATER], vec![ALL, MODEL, LATER]];
    for ids in said {
        let ids: Vec<String> = ids.into_iter().map(str::to_owned).collect();
        let fake = Fake {
            allows_said: RefCell::new([Reply::Chosen(ids)].into()),
            ..Fake::default()
        };
        run(&fake, new()).unwrap();
        assert_eq!(placed(&fake), ["crosspond", METRICS]);
        assert!(!ops(&fake, "halo").contains(&"halo AllowProgram".to_owned()));
    }
}

#[test]
fn an_answer_that_names_no_app_asked_about_is_asked_again_and_says_why() {
    let said = [choose("nobody"), Reply::Text("yes".into())];
    let fake = Fake {
        allows_said: RefCell::new(said.into()),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.allows.borrow();
    let says_why = |input: &Input| input.caption.starts_with("That is not one of the ways");
    let why: Vec<bool> = asked.iter().map(says_why).collect();
    assert_eq!(why, [false, true, true]);
}

#[test]
fn a_founding_that_goes_on_asks_no_more_and_keeps_out_what_was_left_out() {
    let fake = leaving_out(vec![EGRESS]);
    run(&fake, new()).unwrap();
    let stood = placed(&fake);
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(fake.allows.borrow().len(), 1);
    assert_eq!(placed(&fake), stood);
}

#[test]
fn a_founding_that_stopped_before_the_answer_asks_as_it_goes_on() {
    let fake = Fake {
        running: Some(vec![MODEL, EGRESS]),
        ..Fake::default()
    };
    fake.chain.borrow_mut().founder = Some(FOUNDER_ACCOUNT);
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(fake.allows.borrow().len(), 1);
    assert_eq!(placed(&fake), [EGRESS, MODEL]);
}

#[test]
fn a_network_of_an_earlier_pack_is_told_the_yes_in_the_one_list_its_halo_keeps() {
    let fake = Fake {
        keeps_one_list: true,
        ..leaving_out(vec![EGRESS])
    };
    run(&fake, new()).unwrap();
    assert_eq!(fake.allows.borrow().len(), 1);
    assert_eq!(placed(&fake), ["crosspond", METRICS, MODEL, WORKSPACE]);
    let sent = ops(&fake, "halo");
    let allowed = sent.iter().filter(|op| *op == "halo ChangeAllowed");
    assert_eq!(allowed.count(), 2);
}
