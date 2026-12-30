//! What each conversation at work does now, as `agents` says it, and, of one whose ask no account of
//! its provider takes, why none does, as `harness-provider` says it.
use std::collections::BTreeSet;

use abi::open::Open;
use agents_trait::{Followed, Now};
use futures::future::join_all;
use harness_provider_trait::{Provider, Standstill};
use view::prelude::*;

/// Why no AI account answers a conversation, and the provider it asks: by the word its agent's
/// settings name it by, and as people call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unanswered {
    pub provider: String,
    pub called: String,
    pub standstill: Standstill,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Does {
    pub(crate) now: Now,
    pub(crate) unanswered: Option<Unanswered>,
}

pub(crate) async fn does(host: Host, conversations: Vec<u64>) -> Result<Vec<Does>, Error> {
    let of = conversations.into_iter().map(Followed::by_its_turn);
    let now = host.query(agents_trait::ask::Now { of: of.collect() });
    let now: Vec<Now> = now.await?.iter().filter_map(Open::read).collect();
    let asked = now.iter().filter_map(|now| now.unanswered.clone());
    let asked: BTreeSet<String> = asked.collect();
    let why = asked
        .into_iter()
        .map(|provider| at_a_stand(&host, provider));
    let why = join_all(why).await;
    let why: Vec<Unanswered> = why.into_iter().flatten().collect();
    let does = now.into_iter().map(|now| {
        let provider = now.unanswered.as_ref();
        let unanswered = why.iter().find(|one| Some(&one.provider) == provider);
        Does {
            unanswered: unanswered.cloned(),
            now,
        }
    });
    Ok(does.collect())
}

/// Nothing where it is refused, so that the turns are told still.
async fn at_a_stand(host: &Host, provider: String) -> Option<Unanswered> {
    let asked = provider.clone();
    let known = host.query(harness_provider_trait::ask::Of {
        provider: asked,
        asker: None,
    });
    let known: Provider = match known.await {
        Ok(known) => known?.read()?,
        Err(refused) => {
            crate::heard::log_refused(host, "why no AI account answers", &refused);
            return None;
        }
    };
    Some(Unanswered {
        called: known.name.0.unwrap_or_else(|| provider.clone()),
        provider,
        standstill: known.standstill.0?,
    })
}
