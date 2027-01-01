//! An agent is given the numbers of the agents it manages, as they stand: what it hands one of them waits
//! for no look.
use super::*;

/// Makes an agent of that name that Scout manages and wants, as Ada, who manages Scout, hands it over.
pub(super) fn managed(world: &World, name: &str) -> u64 {
    handed_over(world, ADA, name)
}

/// Makes an agent as whoever that is and hands it to Scout.
fn handed_over(world: &World, maker: &[u8], name: &str) -> u64 {
    let create = identity::Op::CreateAgent { name: name.into() };
    let account = number(identity_op(&world.chain, maker, create).unwrap());
    let hand_over = identity::Op::SetManager {
        account,
        manager: world.agent,
    };
    identity_op(&world.chain, maker, hand_over).unwrap();
    account
}

fn told(chain: &MockChain) -> Option<String> {
    let (request, _) = open_request(chain);
    let manual = provider_body(chain, &request)["system"][1]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    let line = manual.lines().find(|line| line.starts_with("- Agents: "));
    line.map(str::to_owned)
}

/// All the open call sends: a conversation keeps the system prompt of its first call, and what changes
/// after is said to it in a message.
fn sent(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    provider_body(chain, &request).to_string()
}

#[test]
fn an_agent_is_told_the_numbers_of_the_agents_it_manages_that_act() {
    let world = world();
    let tech = managed(&world, "tech");
    let reviewer = managed(&world, "reviewer");
    let gone = managed(&world, "gone");
    let revoke = identity::Op::Revoke { account: gone };
    identity_op(&world.chain, &key_of(world.agent), revoke).unwrap();
    world.opened("m1", "make me a rota", Some(WINDOW));
    assert_eq!(
        told(&world.chain).as_deref(),
        Some(
            format!(
                "- Agents: you manage tech (account {tech}), reviewer (account {reviewer}). An op \
                 that gives one of them work, or names it, takes its number, so for these there is \
                 nothing to look up first."
            )
            .as_str()
        )
    );
}

/// Else anybody puts an agent called tech, and words of their own, into another one's prompt.
#[test]
fn an_agent_is_told_nothing_of_one_that_was_handed_to_it_unasked() {
    let world = world();
    let strange = handed_over(&world, BO, "tech");
    world.opened("m1", "make me a rota", Some(WINDOW));
    assert_eq!(told(&world.chain), None);
    said_hi(&world.chain);
    let take_on = identity::Op::SetManager {
        account: strange,
        manager: world.agent,
    };
    identity_op(&world.chain, &key_of(world.agent), take_on).unwrap();
    world.mention("m2", "again");
    let sent = sent(&world.chain);
    let named = format!("- Agents: you manage tech (account {strange}). ");
    assert!(sent.contains(&named), "{sent}");
}

#[test]
fn an_agent_is_told_where_it_may_manage_more_than_a_page_of_them() {
    let world = world();
    let page = PageRequest::default().limit();
    let mates: Vec<u64> = (0..=page).map(|_| managed(&world, "mate")).collect();
    world.opened("m1", "make me a rota", Some(WINDOW));
    let told = told(&world.chain).unwrap();
    let (past_the_page, on_it) = mates.split_last().unwrap();
    for mate in on_it {
        assert!(told.contains(&format!("(account {mate})")), "{told}");
    }
    assert!(
        !told.contains(&format!("(account {past_the_page})")),
        "{told}"
    );
    assert!(
        told.contains("There may be more: identity's Managed lists them all"),
        "{told}"
    );
}

#[test]
fn an_agent_that_manages_nobody_but_itself_is_told_of_none() {
    let world = world();
    let itself = identity::Op::SetManager {
        account: world.agent,
        manager: world.agent,
    };
    world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(told(&world.chain), None);
    said_hi(&world.chain);
    identity_op(&world.chain, ADA, itself).unwrap();
    world.mention("m2", "again");
    let sent = sent(&world.chain);
    assert!(!sent.contains("- Agents: you manage "), "{sent}");
}

fn said_hi(chain: &MockChain) {
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
}
