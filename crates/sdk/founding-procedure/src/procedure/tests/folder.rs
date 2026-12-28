//! Where the team runs commands: what the founder is told of it, whom workspace works for there, and
//! the tools in each member's home, or none of it where the computer cannot. The fake node tells what
//! its computer can do only with halo's next write, as a new node does.
use super::*;
use crate::procedure::folder::{self, Works};
use crate::procedure::team;

fn told(fake: &Fake, works: Works) -> bool {
    let said = folder::told(fake.tongue, works);
    fake.asked.borrow()[0].caption.contains(&said)
}

fn placed(fake: &Fake) -> bool {
    fake.chain.borrow().placed.contains(&WORKSPACE.to_owned())
}

fn lent(fake: &Fake) -> Vec<u64> {
    fake.chain.borrow().lent.clone()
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
fn a_folder_given_works_for_the_founder_who_lends_their_computers_to_the_team() {
    let fake = Fake {
        unpooled: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert!(
        told(&fake, Works::Here),
        "the founder signs in without knowing of it"
    );
    assert!(placed(&fake));
    let chain = fake.chain.borrow();
    let chief = (chain.agents.iter()).find(|(name, ..)| name == team::names()[0]);
    let (_, chief, _) = chief.unwrap();
    assert_eq!(chain.lent, [*chief]);
    let others = chain.agents.iter().filter(|(name, ..)| name != "validator");
    let mut others = others.map(|(_, _, manager)| manager);
    assert!(
        others.all(|manager| manager == chief),
        "each is let in with it"
    );
}

#[test]
fn a_network_opened_without_agents_lets_the_ones_its_founder_makes_later_work_on_its_node() {
    let fake = Fake {
        unpooled: true,
        way: "later",
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert!(told(&fake, Works::Here), "it is told as the way is picked");
    assert!(placed(&fake));
    assert!(lent(&fake).is_empty());
}

#[test]
fn a_computer_that_cannot_run_the_agents_commands_is_promised_no_folder_and_later_ones_are_told_of()
{
    let fake = Fake {
        unpooled: true,
        unconfined: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert!(told(&fake, Works::Later));
    assert!(!placed(&fake));
    assert_eq!(lent(&fake).len(), 1, "the team works on those");
}

#[test]
fn a_founding_stopped_between_the_team_and_its_folder_gives_it_as_it_goes_on() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let let_in = lent(&fake);
    fake.chain.borrow_mut().placed.retain(|it| it != WORKSPACE);
    run(&fake, resume(Action::Continue)).unwrap();
    assert!(placed(&fake));
    assert_eq!(lent(&fake), let_in);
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
