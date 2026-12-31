//! What is said of an encrypted conversation with an agent.
use sealed_talk_trait::NotAnswered;
use view::prelude::*;

pub const SEALED: Words = crate::sentences::sealed_you_can_read_this;
pub const NEXT_IS_SEALED: Words = crate::sentences::what_you_write_from_now;
pub const KEY_NOT_MADE: Words = crate::sentences::this_conversations_key_is_being;
pub const KEY_NOT_HERE: Words = crate::sentences::this_device_cant_open_some;

/// Why the newest message to an agent has no answer.
pub fn has_no_answer(agent: &str, why: &NotAnswered) -> String {
    match why {
        NotAnswered::Failed(why) if why.is_empty() => say!(agent_didnt_answer, agent),
        NotAnswered::Failed(why) => say!(agent_didnt_answer_why, agent, why),
        NotAnswered::Refused => say!(agents_model_refused_your_message, agent),
        NotAnswered::Paused => say!(agent_takes_no_messages_now, agent),
        NotAnswered::Unheard => say!(agent_doesnt_answer_you_whoever, agent),
        NotAnswered::Silent => say!(agent_read_your_last_message, agent),
    }
}

pub fn not_encrypted(agent: &str) -> String {
    say!(not_encrypted_agent, agent)
}

pub const ASK_AGAIN: Words = crate::sentences::ask_again;
pub const ASKED_AGAIN: Words = crate::sentences::asked_again;

pub const WHO_CAN_READ: Words = crate::sentences::who_can_read_this;
pub const YOU_READ: Words = crate::sentences::you_who_read;

pub fn on_your_devices(agent: &str) -> String {
    say!(on_your_devices_agent_has, agent)
}

pub const COMPUTER_THAT_ANSWERS: Words = crate::sentences::computer_that_answers;
pub const READS_WHILE_IT_WORKS: Words = crate::sentences::it_reads_this_conversation_while;
pub const NO_COMPUTER_ANSWERS: Words = crate::sentences::none_can_answer_now;

pub fn computer(owner: Option<&str>, name: &str) -> String {
    match owner {
        Some(owner) => say!(owners_computer_name, owner, name),
        None => say!(the_computer_name, name),
    }
}

pub fn runs_the_model(agent: &str) -> String {
    say!(it_runs_agents_model, agent)
}

pub const EVERYONE_ELSE_SEES: Words = crate::sentences::everyone_else_on_this_network;

pub fn everyone_still_reads(agent: &str) -> String {
    say!(they_do_read_what_agent, agent)
}

pub const NOTES: Words = crate::sentences::notes;
pub const CLEAR_NOTES: Words = crate::sentences::clear_notes;
pub const NOTES_CLEARED: Words = crate::sentences::notes_cleared;

pub fn notes_about(agent: &str) -> String {
    say!(what_agent_keeps_for_this, agent)
}
