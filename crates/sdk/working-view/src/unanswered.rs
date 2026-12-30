//! Which of the conversations at work wait for an AI account: `agents` says which ask of their provider
//! no account answers yet, and `harness-provider` why none of that provider's can.
use std::collections::BTreeSet;

use abi::open::Open;
use agents_trait::ProviderWait;
use futures::future::try_join_all;
use harness_provider_trait::Standstill;
use view::prelude::*;

/// A conversation whose ask no account of its provider answers, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unanswered {
    pub conversation: u64,
    pub standstill: Standstill,
}

pub(crate) async fn unanswered(
    host: Host,
    conversations: Vec<u64>,
) -> Result<Vec<Unanswered>, Error> {
    let waits = host.query(agents_trait::ask::Unanswered { conversations });
    let waits: Vec<ProviderWait> = waits.await?.iter().filter_map(Open::read).collect();
    let providers: BTreeSet<&String> = waits.iter().map(|wait| &wait.provider).collect();
    let standstills = providers.into_iter().map(|provider| {
        host.query(harness_provider_trait::ask::Standstill {
            provider: provider.clone(),
        })
    });
    let standstills = try_join_all(standstills).await?;
    let standstills: Vec<Standstill> = (standstills.into_iter().flatten())
        .filter_map(|standstill| standstill.read())
        .collect();
    let unanswered = waits.into_iter().filter_map(|wait| {
        let standstill = (standstills.iter()).find(|still| still.provider == wait.provider)?;
        Some(Unanswered {
            conversation: wait.conversation,
            standstill: standstill.clone(),
        })
    });
    Ok(unanswered.collect())
}
