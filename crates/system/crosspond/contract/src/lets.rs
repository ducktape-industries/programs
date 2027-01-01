//! What this network lets another one use: how crosspond announces that a role opened to it or shut, for
//! whoever keeps something of its own for each network; who may say so, which is whoever holds this
//! network's links; and what the roles that mean the same on every network let another one do, in words
//! for the people who decide it.
use std::collections::BTreeSet;

use ::program::{Error, Principal, ProgramId, QueryCtx, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_trait::Which;

use crate::{Holder, NetworkId, OpenedBy};

/// What the address of each other network ([`network_at`]) stands below.
pub const NETWORK: &str = "network";

/// The kind of what is announced at a network's address as a role opens to it here or shuts, whoever
/// decided it and whether a link to it stands or not; its event is a [`Let`]. Whoever keeps something
/// for a network by its id forgets it as its role is shut, so that nothing kept from before counts once
/// the role opens again.
pub const LET_KIND: &str = "let";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Let {
    pub network: NetworkId,
    pub role: String,
    /// What lets the network use the role from now on; none where nothing does.
    pub by: Option<OpenedBy>,
}

pub fn network_at(crosspond: &ProgramId, network: &NetworkId) -> Option<String> {
    ducklink::path(crosspond, &[NETWORK, &abi::hex(network)])
}

pub fn let_use(event: &[u8]) -> Result<Let, Error> {
    abi::decode(event).map_err(::program::kernel::error_from)
}

/// Each network this one lets use a role by name, over a link that stands.
pub fn named_for(ctx: &QueryCtx, role: &str) -> Result<BTreeSet<NetworkId>, Error> {
    let mut named = BTreeSet::new();
    let mut after = None;
    loop {
        let heard = Which::Heard {
            role: role.to_owned(),
        };
        let page = crosspond_trait::links(ctx, heard, after, None)?;
        for number in page.links {
            if crosspond_trait::opened_by(ctx, number, role)? == Some(OpenedBy::Name) {
                named.extend(crosspond_trait::link(ctx, number)?.map(|link| link.network));
            }
        }
        if page.next.is_none() {
            return Ok(named);
        }
        after = page.next;
    }
}

/// Refuses whoever neither holds this network's links nor is the validators' vote. `role` is one the
/// asking program fills, which a vote on its op names, and `does` says what they alone do, as in "does
/// this".
pub fn by_whoever_holds_links(
    ctx: &QueryCtx,
    holder: &Holder,
    role: &str,
    does: &str,
) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let account = env.sender.as_ref().and_then(Principal::account);
    if account.is_some_and(|account| holder.lists(account)) {
        return Ok(());
    }
    let by_vote = env.ask_to_vote(role);
    let accounts = match holder {
        Holder::Vote => {
            return Err(unauthorized(format!(
                "only the validators' vote {does} here. {by_vote}"
            )));
        }
        Holder::Account(account) => std::slice::from_ref(account),
        Holder::Accounts(accounts) => accounts.as_slice(),
    };
    Err(unauthorized(format!(
        "only {}, whom the validators' vote named for it (crosspond's Hold), or the vote {does}. {}",
        programs_role::one_of(accounts),
        programs_role::asked_of_accounts_or_the_vote(ctx, accounts, &by_vote)
    )))
}

/// A role in words for the people who say whether another network may use it. They read the words as two
/// networks connect, and those are the same on every network, so they never say `your` or name one.
#[derive(Clone, Copy, Debug)]
pub struct InWords {
    pub role: &'static str,
    /// What people call it, like the app they know it by.
    pub title: &'static str,
    pub says: &'static str,
    /// It works with a yes of this network alone, since the other one gives nothing back for it.
    pub one_sided: bool,
}

pub const IN_WORDS: [InWords; 5] = [
    InWords {
        role: "crosspond/messaging",
        title: "Messages",
        says: "One channel both workspaces share, and the agents who are in it.",
        one_sided: false,
    },
    InWords {
        role: "crosspond/forge-sync",
        title: "Repositories",
        says: "Copies of the ones picked for that workspace, and nothing before that.",
        one_sided: false,
    },
    InWords {
        role: "crosspond/release",
        title: "App updates",
        says: "New versions of the apps this workspace releases.",
        one_sided: false,
    },
    InWords {
        role: "push",
        title: "Phone notifications",
        says: "Its notices reach phones through this workspace’s sender.",
        one_sided: true,
    },
    InWords {
        role: "crosspond/profile",
        title: "Logo",
        says: "The two workspaces show each other’s logo.",
        one_sided: false,
    },
];

pub fn in_words(role: &str) -> Option<&'static InWords> {
    IN_WORDS.iter().find(|words| words.role == role)
}
