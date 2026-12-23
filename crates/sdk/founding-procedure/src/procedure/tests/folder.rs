//! The team's folder: the founder is told of it where the model account is asked for, workspace takes
//! the team's calls alone, and each member's tools stand in its own home. No agents, or a computer
//! that cannot host one, leave it out. The fake node tells what its computer can do only with halo's
//! next write, as a new node does.
use super::*;
use crate::procedure::{folder, team};

fn told(fake: &Fake) -> bool {
    fake.asked.borrow()[0]
        .caption
        .contains(&folder::told(fake.tongue))
}

fn placed(fake: &Fake) -> bool {
    fake.chain.borrow().placed.contains(&WORKSPACE.to_owned())
}

fn callers(fake: &Fake) -> Option<Vec<u64>> {
    let chain = fake.chain.borrow();
    chain.terms.as_ref().and_then(|terms| terms.callers.clone())
}

fn holds_every_tool(fake: &Fake, home: &str) -> bool {
    let chain = fake.chain.borrow();
    let mut tools = starting_team::ONBOARDING.tools.iter();
    tools.all(|(tool, _)| {
        let path = format!("{home}/tools/{tool}.toml");
        chain.written.contains(&path)
    })
}

#[test]
fn a_folder_given_is_placed_for_the_calls_of_the_founding_team_alone() {
    let fake = Fake {
        unpooled: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert!(told(&fake), "the founder signs in without knowing of it");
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
fn a_network_opened_without_agents_places_no_folder() {
    let fake = Fake {
        unpooled: true,
        way: "later",
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert!(!placed(&fake));
    assert_eq!(callers(&fake), None);
}

#[test]
fn a_computer_that_cannot_run_the_agents_commands_is_promised_no_folder() {
    let fake = Fake {
        unpooled: true,
        unconfined: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert!(!told(&fake));
    assert!(!placed(&fake));
}

#[test]
fn a_founding_stopped_between_the_folder_and_its_terms_rules_them() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let ruled = callers(&fake);
    fake.chain.borrow_mut().terms = None;
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(callers(&fake), ruled);
}

#[test]
fn each_member_gets_every_tool_in_the_home_files_names_only_when_the_folder_is_given() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    for member in team::names() {
        let home = format!("/home/{member}");
        assert!(holds_every_tool(&fake, &home), "{home}");
    }
    let later = Fake {
        unconfined: true,
        ..Fake::default()
    };
    run(&later, new()).unwrap();
    let written = &later.chain.borrow().written;
    assert!(!written.iter().any(|path| path.starts_with("/home/")));
}

#[test]
fn a_member_named_as_the_founder_gets_its_tools_in_a_home_of_its_own() {
    let fake = Fake {
        founder: "tech",
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let chain = fake.chain.borrow();
    let mut agents = chain.agents.iter();
    let (_, tech, _) = agents.find(|(name, ..)| name == "tech").unwrap();
    for home in ["/home/chief".to_owned(), format!("/home/tech-{tech}")] {
        assert!(holds_every_tool(&fake, &home), "{home}");
    }
}
