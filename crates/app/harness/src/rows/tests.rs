//! Which written keys move each thing a reader shows, and that another agent's or conversation's
//! never do.
use super::Rows;
use crate::{UsageFacet, Written};
use ::program::Reads;

const AGENT: u64 = 12;
const THREAD: u64 = 7;

fn hears(rows: Rows, wrote: &Written) -> bool {
    rows.touched_by(crate::PROGRAM, &[wrote.key()])
}

fn of_the_agent(agent: u64) -> Vec<Written> {
    let hour = 3;
    let facet = UsageFacet::Whole;
    vec![
        Written::Listed(agent),
        Written::Bound(agent),
        Written::Usage { agent, facet, hour },
        Written::Record { agent, time: 9 },
    ]
}

fn of_the_conversation(thread: u64) -> Vec<Written> {
    let call = "call-1".to_owned();
    vec![
        Written::Thread(thread),
        Written::Topic(thread),
        Written::Tally(thread),
        Written::Kept(thread),
        Written::Armed(thread),
        Written::Frame { thread, seq: 4 },
        Written::Call { thread, call },
        Written::Held(thread),
        Written::Withheld(thread),
        Written::Partial(thread),
    ]
}

#[test]
fn an_agent_hears_its_own_rows_and_no_other_agents() {
    let rows = Rows::Agent(AGENT);
    assert!(of_the_agent(AGENT).iter().all(|wrote| hears(rows, wrote)));
    let claimed = |agent: u64| crate::tables::CONVERSATIONS.key(&agent);
    assert!(rows.touched_by(crate::PROGRAM, &[claimed(AGENT)]));
    assert!(!rows.touched_by(crate::PROGRAM, &[claimed(13)]));
    assert!(!of_the_agent(13).iter().any(|wrote| hears(rows, wrote)));
    assert!(
        !of_the_conversation(THREAD)
            .iter()
            .any(|wrote| hears(rows, wrote))
    );
}

#[test]
fn a_conversation_hears_its_own_rows_and_no_other_conversations() {
    let rows = Rows::Conversation(THREAD);
    assert!(
        of_the_conversation(THREAD)
            .iter()
            .all(|wrote| hears(rows, wrote))
    );
    assert!(
        !of_the_conversation(8)
            .iter()
            .any(|wrote| hears(rows, wrote))
    );
    assert!(!of_the_agent(AGENT).iter().any(|wrote| hears(rows, wrote)));
}

#[test]
fn the_agents_hear_where_a_conversation_stands_and_nothing_said_in_it() {
    let stands = [
        Written::Thread(THREAD),
        Written::Topic(THREAD),
        Written::Tally(THREAD),
        Written::Kept(THREAD),
        Written::Armed(THREAD),
        Written::Agent(AGENT),
        Written::Listed(AGENT),
        Written::Route,
    ];
    let said = [
        Written::Frame {
            thread: THREAD,
            seq: 4,
        },
        Written::Held(THREAD),
        Written::Partial(THREAD),
        Written::Heard(AGENT),
    ];
    assert!(stands.iter().all(|wrote| hears(Rows::Agents, wrote)));
    assert!(!said.iter().any(|wrote| hears(Rows::Agents, wrote)));
}

#[test]
fn a_model_offered_moves_the_models_and_a_sum_the_spending() {
    let (agent, thread) = (AGENT, THREAD);
    assert!(hears(Rows::Places, &Written::Bound(agent)));
    assert!(!hears(Rows::Places, &Written::Thread(thread)));
    let facet = UsageFacet::Whole;
    let sum = Written::Usage {
        agent,
        facet,
        hour: 3,
    };
    assert!(hears(Rows::Models, &Written::Route));
    assert!(!hears(Rows::Models, &sum));
    assert!(hears(Rows::Spending, &sum));
    assert!(hears(
        Rows::Spending,
        &Written::FinalError { agent, thread }
    ));
    assert!(!hears(Rows::Spending, &Written::Route));
}
