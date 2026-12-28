//! Why no AI account answers what is asked here, in one sentence, and the one step that ends it: the
//! reader's own account to put back in use first, for nobody else can, then the limit that ends by
//! itself, then whose account it is, then that there is none.
use model_contract::{Kind, OutOfUse, PROGRAM, Standstill, State};
use view::prelude::*;

use crate::{Conversation, Pane};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) provider: String,
    pub(crate) said: String,
    pub(crate) step: String,
    pub(crate) link: Option<String>,
}

/// What the pane says of it, once a provider however many questions wait.
pub(crate) fn told(chat: &Conversation, pane: Pane, cx: &App) -> Vec<Told> {
    let standstills = crate::working::standstills(chat, pane).into_iter();
    standstills.map(|still| Told::of(chat, still, cx)).collect()
}

/// An account whose owner alone puts it back in use, by the login or key it takes.
fn is_put_back(out: &&OutOfUse) -> bool {
    matches!(out.account.kind, Kind::Grant | Kind::Key)
}

impl Told {
    fn of(chat: &Conversation, still: Standstill, cx: &App) -> Told {
        let me = chat.my_account();
        let mut out = still.out.iter().filter(is_put_back);
        let mine = out.clone().find(|out| Some(out.account.owner) == me);
        let named = &still.provider_name;
        let (said, mends) = match (mine, still.limited, out.next()) {
            (Some(mine), ..) => (yours(named, mine), Some(mine)),
            (None, Some(limit), _) => (limited(named, limit.until, cx), None),
            (None, None, Some(theirs)) => {
                let owner = chat_contract::Principal::Account(theirs.account.owner);
                let owner = chat.names().member(&owner);
                (somebodys(named, theirs, &owner), None)
            }
            (None, None, None) => (none(named, still.out.is_empty()), None),
        };
        let step = match mends.map(|mine| mine.account.kind) {
            None | Some(Kind::None) => say!(add_account),
            Some(Kind::Grant) => say!(sign_in_again),
            Some(Kind::Key) => say!(enter_new_key),
        };
        let account = mends.map(|mine| mine.account.name.as_str());
        let path: Vec<&str> = [still.provider.as_str()]
            .into_iter()
            .chain(account)
            .collect();
        Told {
            link: ducklink::mint(&chat.session.chain_id, PROGRAM, &path),
            provider: still.provider.clone(),
            step: step.to_owned(),
            said,
        }
    }
}

fn is_running_nowhere(out: &OutOfUse) -> bool {
    matches!(out.account.state, State::Failed(_))
}

fn yours(provider: &str, mine: &OutOfUse) -> String {
    match (mine.account.kind, is_running_nowhere(mine)) {
        (Kind::Grant, false) => say!(your_provider_account_is_signed, provider),
        (Kind::Grant, true) => say!(your_provider_account_isnt_running, provider),
        (_, false) => say!(provider_refused_your_key_agents, provider),
        (_, true) => say!(your_provider_key_isnt_running, provider),
    }
}

fn somebodys(provider: &str, theirs: &OutOfUse, owner: &str) -> String {
    match (theirs.account.kind, is_running_nowhere(theirs)) {
        (Kind::Grant, false) => say!(owner_s_provider_account_is, owner, provider),
        (_, true) => say!(owner_s_provider_account_isnt, owner, provider),
        (_, false) => say!(provider_refused_owner_s_key, provider, owner),
    }
}

fn limited(provider: &str, until: Option<u64>, cx: &App) -> String {
    let until = until.map(|until| {
        let said = cx.timed(move |now| design::moment(until, now));
        said.unwrap_or_else(|| design::moment(until, 0))
    });
    match until {
        Some(until) => say!(provider_s_usage_limit_is, provider, until),
        None => say!(provider_s_usage_limit_is_reached, provider),
    }
}

fn none(provider: &str, has_none: bool) -> String {
    match has_none {
        true => say!(this_network_has_no_provider, provider),
        false => say!(no_provider_account_here_works, provider),
    }
}
