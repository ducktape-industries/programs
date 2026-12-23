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

fn holds_every_tool(fake: &Fake, home: &str) -> bool {
    let chain = fake.chain.borrow();
    let mut tools = crate::procedure::pack::ONBOARDING.tools.iter();
    tools.all(|(tool, _)| {
        let path = format!("{home}/tools/{tool}.toml");
        chain.written.contains(&path)
    })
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
fn each_member_gets_every_tool_in_the_home_files_names_only_when_the_folder_is_given() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    for member in team::names() {
        let home = format!("/home/{member}");
        assert!(holds_every_tool(&fake, &home), "{home}");
    }
    let later = Fake {
        folder: folder::LATER,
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

#[test]
fn every_step_of_a_tool_over_the_folder_names_a_node_that_takes_it() {
    for (path, text) in folder::tools(&["/home/chief".to_owned()]) {
        let text = String::from_utf8(text).unwrap();
        let steps = text.matches("[[step]]").count();
        let placed = text.matches("[[step]]\nworkspace = {}\n").count();
        assert!(steps > 0, "{path}");
        assert_eq!(placed, steps, "{path}");
    }
}
