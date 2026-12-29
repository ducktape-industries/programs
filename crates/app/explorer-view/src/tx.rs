//! One transaction's page: the transaction whole, what its program says it does and who signed it,
//! or, where the node has its block no longer, what activity recorded of it for its account.
use activity_contract::Sent;
use identity_contract::Account;
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::Explorer;
use crate::chain::{self, TxRow};
use crate::decode;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OpenTx {
    height: u64,
    position: u32,
    by: Option<u64>,
    read: Loadable<Option<TxRow>>,
    #[serde(skip)]
    recorded: Reread<Option<Sent>>,
    #[serde(skip)]
    signer: Reread<Option<Account>>,
    #[serde(skip)]
    describing: Option<Task<()>>,
}

/// What is known of a transaction.
pub(crate) enum Known<'a> {
    Whole(&'a TxRow),
    Recorded { by: u64, sent: &'a Sent },
    Nothing,
    ToCome,
    Refused(&'a Error),
}

impl OpenTx {
    pub(crate) fn open(
        place: TxPlace,
        by: Option<u64>,
        held: Option<TxRow>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self {
            height: place.height,
            position: place.position,
            by,
            read: held.map_or(Loadable::Idle, |row| Loadable::Ready(Some(row))),
            ..Self::default()
        };
        page.ask(cx);
        page
    }

    pub(crate) fn is_at(&self, place: TxPlace, by: Option<u64>) -> bool {
        (self.height, self.position, self.by) == (place.height, place.position, by)
    }

    pub(crate) fn known(&self) -> Known<'_> {
        match &self.read {
            Loadable::Ready(Some(tx)) | Loadable::Reloading(Some(tx), _) => Known::Whole(tx),
            Loadable::Ready(None) | Loadable::Reloading(None, _) => self.known_of_its_sender(),
            Loadable::Failed(refusal) => Known::Refused(refusal),
            Loadable::Idle | Loadable::Loading(_) => Known::ToCome,
        }
    }

    fn known_of_its_sender(&self) -> Known<'_> {
        let Some(by) = self.by else {
            return Known::Nothing;
        };
        match self.recorded.ready() {
            Some(Some(sent)) => Known::Recorded { by, sent },
            Some(None) => Known::Nothing,
            None => self.recorded.failed().map_or(Known::ToCome, Known::Refused),
        }
    }

    pub(crate) fn tx(&self) -> Option<&TxRow> {
        self.read.ready()?.as_ref()
    }

    pub(crate) fn signer(&self) -> Option<&Account> {
        self.signer.ready()?.as_ref()
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        if self.signer.failed().is_some() {
            self.signer = Reread::default();
        }
        if self.tx().is_some() {
            return self.describe(cx);
        }
        let found = cx.host().ask::<ChainTx>(self.whole());
        self.read = Loadable::Idle;
        cx.load_then(
            self,
            async move { found.await.map(|found| found.map(chain::located)) },
            |page| &mut page.read,
            Self::landed,
        );
    }

    fn landed(&mut self, cx: &mut Context<Self>) {
        let is_gone = matches!(self.read, Loadable::Ready(None));
        let Some(account) = self.by.filter(|_| is_gone) else {
            return self.describe(cx);
        };
        if self.recorded.failed().is_some() {
            self.recorded = Reread::default();
        }
        cx.stand(
            self,
            |page| &mut page.recorded,
            activity_contract::ask::SentAt {
                account,
                height: self.height,
                position: self.position,
            },
            |sent| sent.and_then(|sent| sent.read()),
            |_, _| {},
        );
    }

    pub(crate) fn signed_by(&mut self, number: u64, cx: &mut Context<Self>) {
        cx.stand(
            self,
            |page| &mut page.signer,
            identity_contract::ask::Get { number },
            |account| account,
            |_, _| {},
        );
    }

    pub(crate) fn rest(&mut self) {
        self.signer.rest();
        self.recorded.rest();
    }

    fn whole(&self) -> TxAsk {
        TxAsk {
            tx: TxRef::At {
                height: self.height,
                position: self.position,
            },
            most: u32::MAX,
        }
    }

    fn describe(&mut self, cx: &mut Context<Self>) {
        let Some(tx) = self.tx().filter(|tx| tx.op().is_none()) else {
            return;
        };
        if self.describing.is_some() {
            return;
        }
        let (target, held) = (tx.target.clone(), tx.payload.clone());
        let ran = tx.receipt.clone();
        let (host, whole) = (cx.host(), self.whole());
        let says = async move {
            let payload = match held {
                Some(payload) => Ok(Some(payload)),
                None => {
                    let located = host.ask::<ChainTx>(whole).await;
                    located.map(|located| located.and_then(|located| located.tx.payload))
                }
            };
            Ok::<_, Error>(match payload {
                Ok(Some(payload)) => described(&host, &target, payload, ran.as_ref()).await,
                Ok(None) => Description::default(),
                Err(refusal) => {
                    log_refused(&host, "a transaction's payload", &refusal);
                    Description::default()
                }
            })
        };
        self.describing = Some(cx.land(says, |page, said, cx| {
            page.describing = None;
            let tx = page.read.ready_mut().and_then(Option::as_mut);
            if let (Some(tx), Ok(op)) = (tx, said) {
                tx.say(op);
                cx.notify();
            }
        }));
    }
}

pub(crate) async fn described(
    host: &Host,
    target: &str,
    payload: Vec<u8>,
    ran: Option<&Receipt>,
) -> Description {
    match view::described::op(host, target, payload.clone(), ran).await {
        Ok(Some(op)) => op,
        Ok(None) => decode::bytes(&payload),
        Err(refusal) => {
            log_refused(host, "a description", &refusal);
            decode::bytes(&payload)
        }
    }
}

pub(crate) fn log_refused(host: &Host, what: &str, refusal: &Error) {
    host.log(format!("{}: {what} refused: {refusal}", Explorer::NAME));
}
