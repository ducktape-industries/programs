//! Whom a vote started here asks, by name, and whose votes are cast with the press that starts it, as the
//! programs of the validators' role and of identity's answer it for the reader; and the sentences that
//! say so before the press (README).
use std::collections::BTreeMap;

use identity_role::ask::ActsAs;
use identity_role::{Ground, NamedOp};
use serde::{Deserialize, Serialize};
use validators_role::{VOTE, Voter, ask};
use view::accounts::named as read_names;
use view::prelude::*;

use crate::open::Person;

/// People who vote for the network's validators, each once, and the votes they have: one for each
/// validator.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voices {
    pub people: Vec<Person>,
    pub votes: u64,
}

/// Whom a press of the reader's asks, and who let them have their votes, by entrusting those or by agreeing
/// ahead to what the reader asks. None of these is cast for `Motion::UpgradeVouched`, which each
/// person votes for on their own computer and no page starts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voters {
    pub asked: Voices,
    pub cast: Voices,
}

/// `people` as `reader` reads them, who stands first where they are among them.
pub fn named(people: &[Person], reader: Option<u64>) -> String {
    let (you, others): (Vec<&Person>, Vec<&Person>) = people
        .iter()
        .partition(|person| Some(person.account) == reader);
    let you = you.into_iter().map(|_| say!(you).to_owned());
    let others = others.into_iter().map(|person| person.name.clone());
    let names: Vec<String> = you.chain(others).collect();
    design::listed(&names)
}

/// Whether `people` are the reader and nobody else.
pub fn is_the_reader(people: &[Person], reader: Option<u64>) -> bool {
    matches!(people, [one] if Some(one.account) == reader)
}

/// Who votes for each validator: nobody where no votes are taken here, and none where the reader may not
/// know whose a validator's key is.
pub async fn each(host: &Host) -> Result<Option<Vec<Voter>>, Error> {
    let voters = match host.query_where_offered(ask::Voters).await {
        Err(refused) if refused.code == abi::reason::UNAUTHORIZED => return Ok(None),
        answer => answer?.unwrap_or_default(),
    };
    let voters = voters.iter().filter_map(|voter| voter.read());
    Ok(Some(voters.collect()))
}

/// Those of `among` whose votes are cast as `reader` asks for one.
async fn cast_for(host: &Host, reader: Option<u64>, among: Vec<u64>) -> Result<Vec<u64>, Error> {
    let Some(by) = reader.filter(|_| !among.is_empty()) else {
        return Ok(Vec::new());
    };
    let op = NamedOp {
        program: host.seat(abi::role::VALIDATORS).await?,
        op: VOTE.to_owned(),
    };
    let entrusted = host.query(ActsAs {
        among: among.clone(),
        on: Ground::Entrusted { by, op },
    });
    let agreed = host.query(ActsAs {
        among,
        on: Ground::Agreed(by),
    });
    let (entrusted, agreed) = futures::try_join!(entrusted, agreed)?;
    Ok(entrusted.into_iter().chain(agreed).collect())
}

impl Voices {
    fn of(votes: &[&Person]) -> Voices {
        let people = votes.iter().map(|person| (person.account, *person));
        let people: BTreeMap<u64, &Person> = people.collect();
        Voices {
            people: people.into_values().cloned().collect(),
            votes: votes.len() as u64,
        }
    }
}

impl Voters {
    pub async fn read(host: &Host, reader: Option<u64>) -> Result<Voters, Error> {
        let voters = each(host).await?.unwrap_or_default();
        Voters::among(host, &voters, reader).await
    }

    /// The same, of voters the page has read already ([`each`]).
    pub async fn among(
        host: &Host,
        voters: &[Voter],
        reader: Option<u64>,
    ) -> Result<Voters, Error> {
        let accounts = voters.iter().filter_map(|voter| voter.votes);
        let accounts: Vec<u64> = accounts.collect();
        let names = read_names(host, accounts.iter().copied()).await?;
        let votes = accounts.iter().map(|account| Person::of(&names, *account));
        let votes: Vec<Person> = votes.collect();
        let cast = cast_for(host, reader, accounts).await?;
        Ok(Voters::of(&votes, &cast))
    }

    /// `votes` are the person each validator's vote is of, one for each vote, where the votes of those in
    /// `cast` come with the press.
    pub fn of(votes: &[Person], cast: &[u64]) -> Voters {
        let (cast, asked): (Vec<&Person>, Vec<&Person>) = votes
            .iter()
            .partition(|person| cast.contains(&person.account));
        Voters {
            asked: Voices::of(&asked),
            cast: Voices::of(&cast),
        }
    }

    /// Whether the votes that come with the press pass it, so that nobody is asked.
    pub fn pass_at_once(&self, needed: u64) -> bool {
        self.cast.votes >= needed
    }

    /// Whose approval it takes: theirs who gave it already, or theirs who are asked for it.
    pub fn whose(&self, needed: u64) -> &[Person] {
        match self.pass_at_once(needed) {
            true => &self.cast.people,
            false => &self.asked.people,
        }
    }

    /// Who has to approve it, where `needed` votes pass one.
    pub fn have_to_approve(&self, needed: u64, reader: Option<u64>) -> String {
        if self.pass_at_once(needed) {
            let names = named(&self.cast.people, reader);
            return say!(names_already_agreed_to_it, names);
        }
        let needed = needed - self.cast.votes;
        let Voices { people, votes } = &self.asked;
        let count = people.len() as u64;
        let has_one_vote_each = count == *votes;
        match people.as_slice() {
            [] => say!(it_needs_approval).to_owned(),
            [one] => match Some(one.account) == reader {
                true => say!(you_approve_it_yourself).to_owned(),
                false => say!(name_has_to_approve_it, name = one.name),
            },
            _ if !has_one_vote_each => say!(enough_of_these_people_have).to_owned(),
            _ if needed >= count => say!(all_of_these_people_have).to_owned(),
            _ => say!(needed_of_these_have_to, needed, count),
        }
    }

    /// Whom a press that starts one sends a request.
    pub fn are_asked(&self, reader: Option<u64>) -> String {
        match self.asked.people.as_slice() {
            [] => say!(whoever_votes_here_gets_request).to_owned(),
            [one] => match Some(one.account) == reader {
                true => say!(you_get_request_in_approvals).to_owned(),
                false => say!(name_gets_request_in_approvals, name = one.name),
            },
            several => say!(names_each_get_request_in, names = named(several, reader)),
        }
    }
}
