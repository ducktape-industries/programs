//! The turn a new message passes, decided here alone: which agents, if any, take the next move.
//! A tag hands it on; an agent's untagged word hands it back to each agent whose tag gave it a turn
//! the word answers, and no further; a person's untagged one goes to the agent answering its place.
use ::conversations_contract::Hears;
use ::program::Error;
use identity_contract::{AccountNumber, Standing};

/// What an account is, as the turn tells accounts apart: identity's `Nature`, which for a linked
/// network's account is what that network's card says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    /// A person, here or on a linked network.
    Person,
    /// An agent, here or on a linked network, with what it hears in the place.
    Agent(Hears),
    /// A suspended or revoked agent, which takes no turn.
    Stopped(Standing),
    /// Anyone else: a program's own account, an account identity says nothing of, root.
    Other,
}

/// The facts of one new message.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Said<'a> {
    /// Its author's account; none for root.
    pub(crate) author: Option<AccountNumber>,
    /// Whether its author is a person.
    pub(crate) by_person: bool,
    /// Whether it is said at its place's top level rather than in a thread.
    pub(crate) top_level: bool,
    /// Whether it is said at the top level of a place that uses threads, where listeners hear.
    pub(crate) in_room: bool,
    /// The accounts it tags, in order.
    pub(crate) tags: &'a [AccountNumber],
    /// Whether it calls the room's agents (`@agents`).
    pub(crate) calls_agents: bool,
    pub(crate) handed_the_turn_by: &'a [AccountNumber],
}

/// Who answers at the message's own part, and at each part around it, nearest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Answering {
    pub(crate) at_its_part: Vec<AccountNumber>,
    pub(crate) around_it_nearest_first: Vec<Vec<AccountNumber>>,
}

/// What the turn reads of the message's place, asked only as a branch needs it.
pub(crate) trait Place {
    /// What an account is, and for an agent what it hears there.
    fn who(&self, account: AccountNumber) -> Result<Who, Error>;
    /// Who hears every top-level post there: the owner hearing it whole, then each listener in
    /// the order it chose to.
    fn listening(&self) -> Result<Vec<AccountNumber>, Error>;
    /// The agent that last answered the message's part: wrote there, or took a person's tag there.
    fn last_responder(&self) -> Result<Option<AccountNumber>, Error>;
    /// The place's agents a person's `@agents` calls.
    fn agents(&self) -> Result<Vec<AccountNumber>, Error>;
    fn answering(&self) -> Result<Answering, Error>;
}

/// Whom a message passes the turn to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// No one.
    Nobody,
    /// One account.
    One(AccountNumber),
    /// The first agent the message's tags name, which holds its part from then on.
    Tagged(AccountNumber),
    /// The place's agents, for a person's top-level `@agents`.
    Agents(Vec<AccountNumber>),
    HandedBack(Vec<AccountNumber>),
}

impl Turn {
    pub(crate) fn takers(self) -> Vec<AccountNumber> {
        match self {
            Turn::Nobody => Vec::new(),
            Turn::One(account) | Turn::Tagged(account) => vec![account],
            Turn::Agents(agents) | Turn::HandedBack(agents) => agents,
        }
    }
}

/// What `passed` does with a person's message at a room's top level that tags nobody, for whoever
/// has an agent listen there.
pub(crate) const UNTAGGED_IN_A_ROOM: &str = "what a person writes at a room's top level and tags no agent in goes to one agent alone, and to no other: the one whose conversation is bound there, else of those that listen the one that answered there last, else the first of them to listen";

pub(crate) fn passed(said: &Said, place: &impl Place) -> Result<Turn, Error> {
    let by_person = said.by_person;
    let person_calls_agents = by_person && said.top_level && said.calls_agents;
    if person_calls_agents {
        return called(said, place);
    }
    if !said.tags.is_empty() {
        return first_tagged_agent(said, place);
    }
    if !by_person {
        return handed_back(said, place);
    }
    let not_author = |account: &AccountNumber| Some(*account) != said.author;
    let answering = place.answering()?;
    let last = place.last_responder()?.filter(not_author);
    let last_takes_it = match last {
        Some(last) => takes_untagged(place.who(last)?),
        None => false,
    };
    let last_taking_it = last.filter(|_| last_takes_it);
    if said.in_room {
        if let Some(answerer) = first_answering(said, place, answering.at_its_part)? {
            return Ok(Turn::One(answerer));
        }
        let listening = listening_agents(said, place)?;
        if let Some(&earliest) = listening.first() {
            let answered_last = last.filter(|account| listening.contains(account));
            return Ok(Turn::One(answered_last.unwrap_or(earliest)));
        }
        if let Some(last) = last_taking_it {
            return Ok(Turn::One(last));
        }
    } else {
        if let Some(last) = last_taking_it {
            return Ok(Turn::One(last));
        }
        if let Some(answerer) = first_answering(said, place, answering.at_its_part)? {
            return Ok(Turn::One(answerer));
        }
    }
    for around in answering.around_it_nearest_first {
        if let Some(answerer) = first_answering(said, place, around)? {
            return Ok(Turn::One(answerer));
        }
    }
    Ok(match hearing_whole(said, place)? {
        Some(owner) => Turn::One(owner),
        None => Turn::Nobody,
    })
}

fn handed_back(said: &Said, place: &impl Place) -> Result<Turn, Error> {
    let mut agents = Vec::new();
    for &agent in said.handed_the_turn_by {
        if !agents.contains(&agent) && takes_untagged(place.who(agent)?) {
            agents.push(agent);
        }
    }
    Ok(match agents.is_empty() {
        true => Turn::Nobody,
        false => Turn::HandedBack(agents),
    })
}

fn takes_untagged(who: Who) -> bool {
    matches!(
        who,
        Who::Agent(Hears::Listens | Hears::Whole | Hears::Unchosen)
    )
}

fn takes_a_call(who: Who) -> bool {
    matches!(who, Who::Agent(hears) if hears != Hears::Off)
}

fn called(said: &Said, place: &impl Place) -> Result<Turn, Error> {
    let mut agents = Vec::new();
    for account in place.agents()? {
        let is_author = Some(account) == said.author;
        if is_author {
            continue;
        }
        if takes_a_call(place.who(account)?) {
            agents.push(account);
        }
    }
    Ok(match agents.is_empty() {
        true => Turn::Nobody,
        false => Turn::Agents(agents),
    })
}

fn first_answering(
    said: &Said,
    place: &impl Place,
    answerers: Vec<AccountNumber>,
) -> Result<Option<AccountNumber>, Error> {
    for account in answerers {
        let is_author = Some(account) == said.author;
        if is_author {
            continue;
        }
        if takes_a_call(place.who(account)?) {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

fn first_tagged_agent(said: &Said, place: &impl Place) -> Result<Turn, Error> {
    for &account in said.tags {
        let is_author = Some(account) == said.author;
        if is_author {
            continue;
        }
        if takes_a_call(place.who(account)?) {
            return Ok(Turn::Tagged(account));
        }
    }
    Ok(Turn::Nobody)
}

fn listening_agents(said: &Said, place: &impl Place) -> Result<Vec<AccountNumber>, Error> {
    let mut agents = Vec::new();
    for account in place.listening()? {
        let is_author = Some(account) == said.author;
        if is_author {
            continue;
        }
        if matches!(
            place.who(account)?,
            Who::Agent(Hears::Listens | Hears::Whole)
        ) {
            agents.push(account);
        }
    }
    Ok(agents)
}

fn hearing_whole(said: &Said, place: &impl Place) -> Result<Option<AccountNumber>, Error> {
    for account in place.listening()? {
        let is_author = Some(account) == said.author;
        if is_author {
            continue;
        }
        if place.who(account)? == Who::Agent(Hears::Whole) {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
