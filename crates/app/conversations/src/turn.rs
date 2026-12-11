//! The turn a new message passes: the one rule saying which accounts, if any, it hands its
//! conversation to, read from the message and what its place knows. Everything else only carries it.
use ::program::Error;

use crate::AccountNumber;

/// What an account is, as the turn tells accounts apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// A person: an account of kind user.
    Person,
    /// An agent: an account with a manager, with what it hears in the place.
    Agent(Hears),
    /// Anyone else: a program's own account, a foreign account, root.
    Other,
}

/// What an agent hears in a place, by its own choice or by the place's default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hears {
    /// It chose Listen: every top-level post.
    Listens,
    Whole,
    /// It chose nothing there.
    Unchosen,
    /// It chose mentions only.
    Mentions,
    /// It turned the place off.
    Off,
}

/// The facts of one new message.
#[derive(Clone, Copy, Debug)]
pub struct Said<'a> {
    /// Its author's account; none for root.
    pub author: Option<AccountNumber>,
    /// Whether its author is a person.
    pub by_person: bool,
    /// Whether it is said at its place's top level rather than in a thread.
    pub top_level: bool,
    /// Whether it is said at the top level of a place that uses threads, where listeners hear.
    pub in_room: bool,
    /// The accounts it tags in order, or a notice's concerns.
    pub tags: &'a [AccountNumber],
    /// Whether it is a notice, told to every account it concerns.
    pub notice: bool,
    /// Whether it calls the room's agents (`@agents`).
    pub calls_agents: bool,
    /// A direct room's peers.
    pub direct_peers: Option<&'a [AccountNumber]>,
}

/// Who answers (`Answer`) at the message's own part, and at each part around it, nearest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answering {
    pub at_its_part: Vec<AccountNumber>,
    pub around_it_nearest_first: Vec<Vec<AccountNumber>>,
}

/// What the turn reads of the message's place, asked only as a branch needs it.
pub trait Place {
    /// What an account is, and for an agent what it hears there.
    fn who(&self, account: AccountNumber) -> Result<Who, Error>;
    /// Who listens there, the earliest to choose first, the owner's default before any choice.
    fn listening(&self) -> Result<Vec<AccountNumber>, Error>;
    /// The agent holding the message's discussion, or a room's top level for a message said there:
    /// the last agent to write there, or the agent a person's tag there last passed the turn to.
    fn last_responder(&self) -> Result<Option<AccountNumber>, Error>;
    /// The place's agents a person's `@agents` calls.
    fn agents(&self) -> Result<Vec<AccountNumber>, Error>;
    fn answering(&self) -> Result<Answering, Error>;
}

/// Whom a message passes the turn to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    /// No one.
    Nobody,
    /// One account.
    One(AccountNumber),
    /// The first agent the message's tags name, which holds its thread from then on.
    Tagged(AccountNumber),
    /// Several agents: the place's for a person's top-level `@agents`, or a notice's.
    Agents(Vec<AccountNumber>),
}

impl Turn {
    pub fn takers(self) -> Vec<AccountNumber> {
        match self {
            Turn::Nobody => Vec::new(),
            Turn::One(account) | Turn::Tagged(account) => vec![account],
            Turn::Agents(agents) => agents,
        }
    }
}

pub fn passed(said: &Said, place: &impl Place) -> Result<Turn, Error> {
    if said.notice {
        return agents_taking_a_call(said, place, said.tags.to_vec());
    }
    let not_author = |account: &AccountNumber| Some(*account) != said.author;
    if let Some(peers) = said.direct_peers {
        let others: Vec<AccountNumber> = peers.iter().copied().filter(not_author).collect();
        if let [peer] = others[..] {
            return Ok(match place.who(peer)? {
                Who::Agent(_) => Turn::One(peer),
                Who::Person | Who::Other => Turn::Nobody,
            });
        }
    }
    let by_person = said.by_person;
    let person_calls_agents = by_person && said.top_level && said.calls_agents;
    if person_calls_agents {
        return called(said, place);
    }
    if !said.tags.is_empty() {
        return first_tagged_agent(said, place);
    }
    if !by_person {
        return Ok(Turn::Nobody);
    }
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
        let listening = listening_agents(place)?;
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
    Ok(match hearing_whole(place)? {
        Some(owner) => Turn::One(owner),
        None => Turn::Nobody,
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
    agents_taking_a_call(said, place, place.agents()?)
}

fn agents_taking_a_call(
    said: &Said,
    place: &impl Place,
    accounts: Vec<AccountNumber>,
) -> Result<Turn, Error> {
    let mut agents = Vec::new();
    for account in accounts {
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

fn listening_agents(place: &impl Place) -> Result<Vec<AccountNumber>, Error> {
    let mut agents = Vec::new();
    for account in place.listening()? {
        if matches!(
            place.who(account)?,
            Who::Agent(Hears::Listens | Hears::Whole)
        ) {
            agents.push(account);
        }
    }
    Ok(agents)
}

fn hearing_whole(place: &impl Place) -> Result<Option<AccountNumber>, Error> {
    for account in place.listening()? {
        if place.who(account)? == Who::Agent(Hears::Whole) {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
