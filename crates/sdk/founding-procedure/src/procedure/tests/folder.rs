//! Where the team runs commands: what the founder is told of it, whom workspace answers there, and the tools in
//! each member's home, or none of it where the computer cannot. The fake node tells what its computer can do
//! only with halo's next write, as a new node does.
use super::*;
use crate::procedure::folder::{self, Works};
use crate::procedure::team;

fn told(fake: &Fake, works: Works) -> bool {
    let told = folder::told(works).unwrap();
    fake.asked.borrow()[0].caption.contains(told)
}

fn placed(fake: &Fake) -> bool {
    fake.chain.borrow().placed.contains(&WORKSPACE.to_owned())
}

/// Whom workspace answers there beside the founder.
fn let_in(fake: &Fake) -> Vec<u64> {
    let answers = fake.chain.borrow().answers.get(WORKSPACE).cloned();
    let answers = answers.map(|answers| answers.expect("never everyone"));
    let answers = answers.unwrap_or_default().into_iter();
    answers.filter(|it| *it != FOUNDER_ACCOUNT).collect()
}

fn team_of(fake: &Fake) -> Vec<u64> {
    let chain = fake.chain.borrow();
    let account = |member: &str| {
        let mut agents = chain.agents.iter();
        let (_, account, _) = agents.find(|(name, ..)| name == member).unwrap();
        *account
    };
    team::names().into_iter().map(account).collect()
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
fn the_team_is_let_in_to_workspace_beside_the_founder_by_name() {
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
    assert_eq!(let_in(&fake), team_of(&fake));
}

#[test]
fn a_network_opened_without_agents_has_workspace_answer_its_founder_alone() {
    let fake = Fake {
        unpooled: true,
        way: "later",
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert!(told(&fake, Works::Here), "it is told as the way is picked");
    assert!(placed(&fake));
    assert!(let_in(&fake).is_empty());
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
    assert!(let_in(&fake).is_empty());
}

#[test]
fn a_founding_stopped_between_the_team_and_its_folder_gives_it_as_it_goes_on_and_once() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let team = team_of(&fake);
    let alone = Some(vec![FOUNDER_ACCOUNT]);
    let answers = |answers| {
        let mut chain = fake.chain.borrow_mut();
        chain.answers.insert(WORKSPACE.to_owned(), answers);
    };
    answers(alone);
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(let_in(&fake), team);
    let but_one = [vec![FOUNDER_ACCOUNT], team[1..].to_vec()].concat();
    answers(Some(but_one));
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(
        let_in(&fake),
        team[1..],
        "whom its founder took off stays off"
    );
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
