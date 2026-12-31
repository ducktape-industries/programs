//! What mls answers another program's code on this device: what was sealed to its account, opened for the
//! program in the role `encryption` alone, and when a version of the account's key is here or no device
//! hands it on. No secret leaves this code.
use std::pin::pin;
use std::rc::Rc;

use futures::StreamExt;
use futures::future::{Either, ready, select};
use mls_client::{InApp, Slot, answer, has, is_handed_on};
use mls_contract::{Answer, Ask, PROGRAM};
use view::methods::encode;
use view::prelude::*;
use view::{Answers, Asked};

pub struct OpensWhatIsSealed {
    host: Host,
    slot: Slot<InApp>,
}

impl Answers for OpensWhatIsSealed {
    const NAME: &'static str = crate::sentences::encryption_key.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Key,
        Capability::Store,
        Capability::Device,
    ];

    fn new(host: Host) -> Self {
        Self {
            host,
            slot: Slot::default(),
        }
    }

    async fn answer(self: Rc<Self>, asked: Asked) -> Result<Vec<u8>, Error> {
        let ask = asked.read::<Ask>()?;
        let sessions = self.host.subscribe::<HostSession>(());
        let mut accounts = sessions.filter_map(|session| {
            let account = session.map(|session| session.account);
            ready(account.transpose())
        });
        let Some(account) = accounts.next().await.transpose()? else {
            return Ok(encode(&Answer::Waiting));
        };
        let answered = match ask {
            Ask::Open { .. } => self.answers(account, &asked.from, &ask).await?,
            Ask::Wait { version } => self.waits(account, &asked.from, version).await?,
            Ask::Comes { version } => self.comes(account, &asked.from, version).await?,
        };
        Ok(encode(&answered))
    }
}

impl OpensWhatIsSealed {
    async fn answers(&self, account: u64, asker: &str, ask: &Ask) -> Result<Answer, Error> {
        answer::<InApp>(&self.host, &self.slot, account, asker, ask).await
    }

    /// Ready once this device has the version. The notifier or the page keeps it here, and no row says so.
    async fn waits(&self, account: u64, asker: &str, version: u32) -> Result<Answer, Error> {
        let mut kept_anew = self.host.subscribe::<StoreChanges>(());
        let answered = self.answers(account, asker, &Ask::Wait { version }).await?;
        let mut is_here = answered == Answer::Ready;
        while !is_here {
            let Some(kept) = kept_anew.next().await else {
                return Ok(Answer::Waiting);
            };
            kept?;
            is_here = has(&self.host, account, version).await?;
        }
        Ok(Answer::Ready)
    }

    async fn comes(&self, account: u64, asker: &str, version: u32) -> Result<Answer, Error> {
        let now = self
            .answers(account, asker, &Ask::Comes { version })
            .await?;
        if now == Answer::Ready {
            return Ok(now);
        }
        let is_gone = async || {
            let is_coming = is_handed_on(&self.host, account, version).await?;
            Ok((!is_coming).then_some(Answer::Gone))
        };
        let gone = pin!(self.host.landed_by(PROGRAM, u64::MAX, is_gone));
        let here = pin!(self.waits(account, asker, version));
        match select(here, gone).await {
            Either::Left((here, _)) => here,
            Either::Right((gone, _)) => Ok(gone?.unwrap_or(Answer::Waiting)),
        }
    }
}
