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

fn placed(mentioned: &[AccountNumber]) -> attribution::Placed {
    attribution::Placed {
        key: "7.1".into(),
        mentioned: mentioned.to_vec(),
    }
}

#[test]
fn a_placed_note_wakes_its_first_mentioned_agent_or_the_agent_a_person_answers() {
    let wakes = |hearing: Hearing| hearing.wake;
    let first = placed_hearing(
        &placed(&[ME, CHIEF]),
        Heard::Mention,
        ME,
        vec![ME, CHIEF],
        false,
    );
    assert_eq!(first.wake, Wake::Now);
    assert_eq!(first.also_tagged, vec![CHIEF]);
    let second = placed_hearing(
        &placed(&[CHIEF, ME]),
        Heard::Mention,
        ME,
        vec![CHIEF, ME],
        false,
    );
    assert_eq!(wakes(second), Wake::Not);
    let by_agent = placed_hearing(&placed(&[ME]), Heard::Mention, ME, vec![ME], false);
    assert_eq!(wakes(by_agent), Wake::Now);
    let answered_by_person = placed_hearing(&placed(&[]), Heard::Thread, ME, Vec::new(), true);
    assert_eq!(wakes(answered_by_person), Wake::Now);
    let answered_by_agent = placed_hearing(&placed(&[]), Heard::Thread, ME, Vec::new(), false);
    assert_eq!(wakes(answered_by_agent), Wake::Not);
    let answered_past_a_mention = placed_hearing(
        &placed(&[EDDY, CHIEF]),
        Heard::Thread,
        ME,
        vec![CHIEF],
        false,
    );
    assert_eq!(wakes(answered_past_a_mention), Wake::Not);
}

fn reply(seq: u64, author: AccountNumber, text: &str) -> MsgRow {
    MsgRow {
        seq,
        thread: Some(1),
        blocks: ::conversations::parse_message(text),
        ..MsgRow::by(Principal::Account(author))
    }
}

#[test]
fn a_message_of_only_mentions_is_a_call() {
    let call = |text: &str| is_call(&::conversations::parse_message(text));
    assert!(call("<@21>"));
    assert!(call("<@21> <@17>!"));
    assert!(call("  <@21>, ?"));
    assert!(!call("<@21> please look"));
    assert!(!call("thanks"));
    assert!(!call(""));
    assert!(!is_call(&[Block::Divider]));
}

#[test]
fn an_untagged_reply_after_a_call_wakes_whom_the_message_before_the_call_was_said_to() {
    let asked_chief = reply(2, EDDY, "<@17> what broke?");
    let (said, floor) = floor_after(None, &asked_chief, None);
    assert_eq!(said, vec![CHIEF]);
    let floor = floor.expect("the first message sets the floor");
    let call = reply(3, EDDY, "<@21>");
    assert_eq!(floor_after(Some(&floor), &call, None), (vec![ME], None));
    let called_again = reply(4, EDDY, "<@21>");
    assert_eq!(floor_after(Some(&floor), &called_again, None).1, None);
    let untagged = reply(5, EDDY, "and the logs too");
    let (said, moved) = floor_after(Some(&floor), &untagged, None);
    assert_eq!(said, vec![CHIEF]);
    assert_eq!(moved.map(|floor| floor.seq), Some(5));
    let heard_by = |recipient| Facts {
        reply: true,
        by_person: true,
        said_to_recipient: said.contains(&recipient),
        ..Facts::default()
    };
    assert_eq!(decide(Heard::Thread, &heard_by(CHIEF), CHIEF), Wake::Now);
    assert_eq!(decide(Heard::Thread, &heard_by(ME), ME), Wake::Not);
}

#[test]
fn a_call_with_nothing_heard_before_it_sets_the_floor_as_any_message_does() {
    let call = reply(2, EDDY, "<@21>");
    let (said, floor) = floor_after(None, &call, None);
    assert_eq!(said, vec![ME]);
    let floor = floor.expect("a call on an empty floor sets it");
    let untagged = reply(3, EDDY, "are you there?");
    assert_eq!(floor_after(Some(&floor), &untagged, None).0, vec![ME]);
}
