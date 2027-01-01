//! The turn a new message passes, decided here alone: to every agent it tags, and to every agent a
//! person's word calls the room by; from an agent's untagged word back to each agent whose tag gave
//! it a turn the word answers, and no further; from a person's untagged word to the one agent
//! answering its place.
use ::messaging_trait::Hears;
use ::program::Error;
use identity_role::{AccountNumber, Standing};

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
    /// Whether it is said at the top level of a place that uses threads, where listeners hear.
    pub(crate) in_room: bool,
    /// The accounts it tags, in order.
    pub(crate) tags: &'a [AccountNumber],
    /// Whether it calls the room's agents (`@agents`, `@here`).
    pub(crate) calls_agents: bool,
    /// Whether it calls the room's people (`@here`, `@all`).
    pub(crate) calls_people: bool,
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
    /// The agent that last answered the message's part: wrote there, took a person's tag there, or
    /// answered above it, buried, what it had the turn in.
    fn last_responder(&self) -> Result<Option<AccountNumber>, Error>;
    /// The agent the message this thread hangs under went to, where this message's author wrote that
    /// one too, the thread has no last answerer and no other person has spoken in it.
    fn heard_its_author(&self) -> Result<Option<AccountNumber>, Error>;
    /// Everyone the message reaches by itself, the agents it calls and tags among them.
    fn reached(&self) -> Result<Vec<AccountNumber>, Error>;
    fn answering(&self) -> Result<Answering, Error>;
}

/// Whom a message passes the turn to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// No one.
    Nobody,
    /// One account.
    One(AccountNumber),
    /// Every agent the message's tags name, in order.
    Tagged(Vec<AccountNumber>),
    /// The place's agents, for a person's `@agents` or `@here`, and those tagged beside it.
    Agents(Vec<AccountNumber>),
    HandedBack(Vec<AccountNumber>),
}

impl Turn {
    pub(crate) fn takers(self) -> Vec<AccountNumber> {
        match self {
            Turn::Nobody => Vec::new(),
            Turn::One(account) => vec![account],
            Turn::Tagged(agents) | Turn::Agents(agents) | Turn::HandedBack(agents) => agents,
        }
    }
}

/// What `passed` does with a person's message at a room's top level that calls nobody, for whoever
/// has an agent listen there.
pub(crate) const UNTAGGED_IN_A_ROOM: &str = "what a person writes at a room's top level, tagging no agent and calling none by @here or @agents, goes to one agent alone, and to no other: the one whose conversation is bound there, else of those that listen the one that answered there last, else the first of them to listen";

pub(crate) fn passed(said: &Said, place: &impl Place) -> Result<Turn, Error> {
    let by_person = said.by_person;
    let person_calls_agents = by_person && said.calls_agents;
    if person_calls_agents {
        let mut accounts = place.reached()?;
        accounts.extend(said.tags);
        let agents = called(said, place, &accounts)?;
        let is_said_to_agents_alone = !said.calls_people;
        let passes = is_said_to_agents_alone || !agents.is_empty();
        if passes {
            return Ok(given(agents, Turn::Agents));
        }
    }
    if !said.tags.is_empty() {
        return Ok(given(called(said, place, said.tags)?, Turn::Tagged));
    }
    if !by_person {
        return handed_back(said, place);
    }
    let not_author = |account: &AccountNumber| Some(*account) != said.author;
    let answering = place.answering()?;
    let last = place.last_responder()?.filter(not_author);
    if said.in_room {
        if let Some(answerer) = first_answering(said, place, answering.at_its_part)? {
            return Ok(Turn::One(answerer));
        }
        if let Some(listener) = one_of(&listening_agents(said.author, place)?, last) {
            return Ok(Turn::One(listener));
        }
        if let Some(last) = last
            && takes_a_rooms_word(place.who(last)?)
        {
            return Ok(Turn::One(last));
        }
    } else {
        let the_one_it_answers_first = last
            .into_iter()
            .chain(answering.at_its_part)
            .chain(place.heard_its_author()?)
            .collect();
        if let Some(answerer) = first_answering(said, place, the_one_it_answers_first)? {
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

/// Who takes over what `author` wrote at a room's top level from an agent that can't answer it: of those that
/// listen there, but for the ones passed over, the one a word that calls nobody goes to.
pub(crate) fn left_to(
    author: Option<AccountNumber>,
    place: &impl Place,
    passed_over: &[AccountNumber],
) -> Result<Option<AccountNumber>, Error> {
    let mut listening = listening_agents(author, place)?;
    listening.retain(|agent| !passed_over.contains(agent));
    Ok(one_of(&listening, place.last_responder()?))
}

/// Of those that listen, in the order they chose to, the one that answered last, else the first.
fn one_of(listening: &[AccountNumber], last: Option<AccountNumber>) -> Option<AccountNumber> {
    let answered_last = last.filter(|account| listening.contains(account));
    answered_last.or(listening.first().copied())
}

fn handed_back(said: &Said, place: &impl Place) -> Result<Turn, Error> {
    let mut agents = Vec::new();
    for &agent in said.handed_the_turn_by {
        if !agents.contains(&agent) && takes_what_is_meant_for_it(place.who(agent)?) {
            agents.push(agent);
        }
    }
    Ok(given(agents, Turn::HandedBack))
}

fn given(agents: Vec<AccountNumber>, turn: fn(Vec<AccountNumber>) -> Turn) -> Turn {
    match agents.is_empty() {
        true => Turn::Nobody,
        false => turn(agents),
    }
}

fn takes_a_rooms_word(who: Who) -> bool {
    matches!(
        who,
        Who::Agent(Hears::Listens | Hears::Whole | Hears::Unchosen)
    )
}

/// What is meant for an agent reaches it whatever it chose there short of `Off`: a tag, a call, the
/// word after its own in a thread, the answer to its own tag.
fn takes_what_is_meant_for_it(who: Who) -> bool {
    matches!(who, Who::Agent(hears) if hears != Hears::Off)
}

fn called(
    said: &Said,
    place: &impl Place,
    accounts: &[AccountNumber],
) -> Result<Vec<AccountNumber>, Error> {
    let mut agents = Vec::new();
    for &account in accounts {
        let is_author = Some(account) == said.author;
        let is_called_already = agents.contains(&account);
        let is_passed_over = is_author || is_called_already;
        if is_passed_over {
            continue;
        }
        if takes_what_is_meant_for_it(place.who(account)?) {
            agents.push(account);
        }
    }
    Ok(agents)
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
        if takes_what_is_meant_for_it(place.who(account)?) {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

fn listening_agents(
    author: Option<AccountNumber>,
    place: &impl Place,
) -> Result<Vec<AccountNumber>, Error> {
    let mut agents = Vec::new();
    for account in place.listening()? {
        let is_author = Some(account) == author;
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
