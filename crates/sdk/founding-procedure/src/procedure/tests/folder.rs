//! The folder question: a yes places workspace for the team's calls alone and writes each member's
//! tools, a no or a computer that cannot host one leaves both out, and a resume asks no more. The
//! fake node tells what its computer can do only with halo's next write, as a new node does.
use super::*;
use crate::procedure::{folder, team};

fn questions(fake: &Fake) -> usize {
    let asked = fake.asked.borrow();
    asked
        .iter()
        .filter(|input| input.title == folder::TITLE)
        .count()
}

fn placed(fake: &Fake) -> bool {
    fake.chain.borrow().placed.contains(&WORKSPACE.to_owned())
}

fn callers(fake: &Fake) -> Option<Vec<u64>> {
    let chain = fake.chain.borrow();
    chain.terms.as_ref().and_then(|terms| terms.callers.clone())
}

fn members() -> Vec<team::Member> {
    let member = |(name, account): (&str, u64)| team::Member {
        name: name.to_owned(),
        account,
        manager: FOUNDER_ACCOUNT,
    };
    team::names().into_iter().zip(20..).map(member).collect()
}

fn written(folder: bool) -> Vec<(String, String)> {
    let model = crate::procedure::models::Selected {
        provider: "anthropic".into(),
        id: "claude-sonnet-5-5".into(),
    };
    let at = team::Where {
        network: "mynet",
        node: &HALO,
        read: &[],
        folder,
    };
    let files = team::files(&members(), &model, &at);
    let text = |(path, bytes): (String, Vec<u8>)| (path, String::from_utf8(bytes).unwrap());
    files.into_iter().map(text).collect()
}

#[test]
fn a_folder_given_is_placed_for_the_calls_of_the_founding_team_alone() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    assert_eq!(questions(&fake), 1);
    assert!(placed(&fake));
    let team: Vec<u64> = {
        let chain = fake.chain.borrow();
        let team = chain.agents.iter().filter(|(name, ..)| name != "validator");
        team.map(|(_, account, _)| *account).collect()
    };
    assert_eq!(team.len(), team::names().len());
    assert_eq!(callers(&fake), Some(team));
}

#[test]
fn a_folder_kept_for_later_places_nothing_and_the_founding_goes_on() {
    let fake = Fake {
        folder: folder::LATER,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert_eq!(questions(&fake), 1);
    assert!(!placed(&fake));
    assert_eq!(callers(&fake), None);
    assert_eq!(fake.chain.borrow().welcome, welcome::Welcome::Posted);
}

#[test]
fn a_computer_that_cannot_run_the_agents_commands_is_never_asked_about() {
    let fake = Fake {
        unconfined: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert_eq!(questions(&fake), 0);
    assert!(!placed(&fake));
}

#[test]
fn a_founding_stopped_between_the_folder_and_its_terms_rules_them_without_asking_again() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let ruled = callers(&fake);
    fake.chain.borrow_mut().terms = None;
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(questions(&fake), 1);
    assert_eq!(callers(&fake), ruled);
}

#[test]
fn each_member_holds_every_tool_over_the_folder_only_when_it_is_given() {
    let given = written(true);
    for member in team::names() {
        for (tool, _) in crate::procedure::pack::ONBOARDING.tools {
            let path = format!("/home/{member}/tools/{tool}.toml");
            let (_, text) = given.iter().find(|(at, _)| *at == path).unwrap();
            assert_eq!(
                text.matches("[[step]]").count(),
                text.matches("[[step]]\nworkspace = {}\n").count(),
                "{path}"
            );
            assert!(text.contains("workspace = {}"), "{path}");
        }
    }
    let held = written(false);
    assert!(!held.iter().any(|(path, _)| path.starts_with("/home/")));
}
