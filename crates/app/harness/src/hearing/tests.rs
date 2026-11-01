use super::*;

const ME: AccountNumber = 21;
const CHIEF: AccountNumber = 17;
const EDDY: AccountNumber = 18;

fn facts(first_agent: Option<AccountNumber>) -> Facts {
    Facts {
        first_agent,
        ..Facts::default()
    }
}

#[test]
fn of_the_agents_a_message_tags_only_the_first_wakes_and_the_rest_wait() {
    let tagged_after = Facts {
        tags_recipient: true,
        ..facts(Some(CHIEF))
    };
    assert_eq!(decide(Heard::Mention, &facts(Some(ME)), ME), Wake::Now);
    assert_eq!(decide(Heard::Mention, &tagged_after, ME), Wake::Held);
    assert_eq!(decide(Heard::Thread, &facts(Some(CHIEF)), ME), Wake::Not);
    assert_eq!(decide(Heard::Listen, &facts(Some(CHIEF)), ME), Wake::Not);
}

#[test]
fn an_untagged_message_wakes_only_from_a_person_and_in_a_thread_only_whom_it_answers() {
    let person = |reply: bool, said_to_recipient: bool| Facts {
        reply,
        said_to_recipient,
        by_person: true,
        ..Facts::default()
    };
    assert_eq!(decide(Heard::Thread, &person(true, true), ME), Wake::Now);
    assert_eq!(decide(Heard::Thread, &person(true, false), ME), Wake::Not);
    assert_eq!(decide(Heard::Listen, &person(false, false), ME), Wake::Now);
    let agent = Facts {
        reply: true,
        said_to_recipient: true,
        ..Facts::default()
    };
    assert_eq!(decide(Heard::Thread, &agent, ME), Wake::Not);
    assert_eq!(decide(Heard::Listen, &Facts::default(), ME), Wake::Not);
}

#[test]
fn direct_messages_and_notices_wake_and_reactions_and_watches_do_not() {
    let none = Facts::default();
    assert_eq!(decide(Heard::Direct, &none, ME), Wake::Now);
    assert_eq!(decide(Heard::Notice, &none, ME), Wake::Now);
    assert_eq!(decide(Heard::Reaction, &none, ME), Wake::Not);
    assert_eq!(decide(Heard::Watch, &none, ME), Wake::Not);
}

fn floor(author: AccountNumber, tagged: &[AccountNumber], said_to: &[AccountNumber]) -> Floor {
    Floor {
        seq: 1,
        author: Principal::Account(author),
        tagged: tagged.to_vec(),
        said_to: said_to.to_vec(),
    }
}

#[test]
fn an_untagged_reply_answers_whom_the_message_before_tagged_else_its_author() {
    let eddy = Principal::Account(EDDY);
    let chief_answered = floor(CHIEF, &[], &[EDDY]);
    assert_eq!(said_to(Some(&chief_answered), &eddy, &[]), vec![CHIEF]);
    let chief_handed_over = floor(CHIEF, &[ME], &[ME]);
    assert_eq!(said_to(Some(&chief_handed_over), &eddy, &[]), vec![ME]);
    let chief_tagged_eddy = floor(CHIEF, &[EDDY], &[EDDY]);
    assert_eq!(said_to(Some(&chief_tagged_eddy), &eddy, &[]), vec![CHIEF]);
    let eddy_again = floor(EDDY, &[], &[ME]);
    assert_eq!(said_to(Some(&eddy_again), &eddy, &[]), vec![ME]);
    assert_eq!(said_to(Some(&chief_answered), &eddy, &[ME]), vec![ME]);
    assert_eq!(said_to(None, &eddy, &[]), Vec::<AccountNumber>::new());
}

#[test]
fn a_persons_top_level_call_to_agents_wakes_every_agent_it_reaches_and_an_agents_none() {
    let calls = |first_agent| Facts {
        person_calls_agents: true,
        ..facts(first_agent)
    };
    for heard in [Heard::Agents, Heard::Listen, Heard::Mention] {
        assert_eq!(decide(heard, &calls(None), ME), Wake::Now);
        assert_eq!(decide(heard, &calls(Some(CHIEF)), ME), Wake::Now);
    }
    assert_eq!(decide(Heard::Reaction, &calls(None), ME), Wake::Not);
    let by_an_agent = Facts::default();
    for heard in [Heard::Agents, Heard::Listen] {
        assert_eq!(decide(heard, &by_an_agent, ME), Wake::Not);
    }
}
