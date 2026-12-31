//! A request whose words nobody on the network reads: they stand in its body encrypted, each a part by the
//! name of the thing whose key it is under (`sealed-words`), and an app of the person whose words they are
//! tells them to the computer that answers, past the chain. That app encrypts what comes back.
use resource_trait::Resource;

use super::*;

/// Whose words those are, and what the answer to them goes under.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Own {
    /// The one whose app tells the words.
    pub person: AccountNumber,
    /// The agent they were said to. Refused unless whoever asks runs it.
    pub agent: AccountNumber,
    /// What they were said in, whose key they are encrypted under and the answer will be.
    pub of: Resource,
    /// What the names of the answer's parts begin with, itself beginning with the agent's number, as every
    /// part's does that is told for this agent: `21/12`.
    pub item: String,
}

impl Own {
    /// What the name of each part begins with that is told for the agent, so that a part copied from what
    /// was said to another opens for nobody else's.
    pub fn is_told(&self, item: &str) -> bool {
        is_of(self.agent, item)
    }
}

/// Whether a part by the name `item` was said to `agent`, or by it.
pub fn is_of(agent: AccountNumber, item: &str) -> bool {
    let named = item.split_once('/');
    named.is_some_and(|(named, rest)| (named == agent.to_string()) & !rest.is_empty())
}

/// What an agent looks up, for the computer that answers: `input` as the words of a request stand, and
/// `asks`, the start of a query of the asking program that `input`, opened, and a [`LookupStep`] end. That
/// program answers it with the bytes of a [`LookupSaid`].
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lookup {
    pub asks: Vec<u8>,
    pub input: String,
}

/// How far a look-up has come as that computer asks.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum LookupStep {
    Begins = 0,
    /// One of the reads it was given, as it was given it.
    Reads(Vec<u8>) = 1,
    /// What each of them answered, in the order they were given, and what was given beside them.
    GoesOn {
        so_far: Vec<u8>,
        read: Vec<Result<Vec<u8>, Error>>,
    } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum LookupSaid {
    /// What was found, or why nothing was.
    Found { text: String, failed: bool } = 0,
    /// More than one query has the fuel for: that computer asks each of `reads` by itself, and with
    /// what they answered goes on.
    Reads {
        reads: Vec<Vec<u8>>,
        so_far: Vec<u8>,
    } = 1,
    /// What one of them answered.
    Read(Vec<u8>) = 2,
}

/// What was found, a part as the answer to a request is, as of block `at` or a later one. That it failed
/// stands in the clear, and why does not, since a refusal repeats what was asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LookedUp {
    pub found: String,
    pub failed: bool,
    pub at: u64,
}

/// Turned down by a program that answers a request only as it stands on the chain.
pub(super) fn takes_no_own() -> Error {
    Error::new(
        code::UNSUPPORTED,
        "this program answers no request whose words are encrypted",
    )
}

/// The computer that answers the request of the asking program that `provider` was asked, delivered so.
pub fn answered_at(
    ctx: &QueryCtx,
    provider: ProgramId,
    delivery: Delivery,
) -> Result<Option<Vec<u8>>, Error> {
    match ask_of::<Op>(ctx, provider.clone(), &Query::AnsweredAt { delivery })? {
        Reply::AnsweredAt(node) => Ok(node),
        other => Err(unexpected_reply(&provider, "AnsweredAt", &other)),
    }
}

/// The computers that may answer what `person` said to `agent`, by the program that knows `provider`.
pub fn own_answered_on(
    ctx: &QueryCtx,
    program: ProgramId,
    provider: String,
    (person, agent): (AccountNumber, AccountNumber),
) -> Result<Vec<Vec<u8>>, Error> {
    let asked = Query::OwnAnsweredOn {
        provider,
        person,
        agent,
    };
    match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::OwnAnsweredOn(nodes) => Ok(nodes),
        other => Err(unexpected_reply(&program, "OwnAnsweredOn", &other)),
    }
}
