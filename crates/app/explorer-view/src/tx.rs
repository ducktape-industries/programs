//! One transaction's page: the transaction whole, what its program says it does, and the account
//! that signed it. It holds its own reads; a transaction whose row was read already starts from it.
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
    pub(crate) read: Loadable<Option<TxRow>>,
    #[serde(skip)]
    signer: Reread<Option<Account>>,
    #[serde(skip)]
    describing: Option<Task<()>>,
}

impl OpenTx {
    pub(crate) fn open(place: TxPlace, held: Option<TxRow>, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            height: place.height,
            position: place.position,
            read: held.map_or(Loadable::Idle, |row| Loadable::Ready(Some(row))),
            ..Self::default()
        };
        page.ask(cx);
        page
    }

    pub(crate) fn is_at(&self, place: TxPlace) -> bool {
        (self.height, self.position) == (place.height, place.position)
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
            Self::describe,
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
        let (target, held, size) = (tx.target.clone(), tx.payload.clone(), tx.size);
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
                Ok(None) => unread(&target, size),
                Err(refusal) => {
                    log_refused(&host, "a transaction's payload", &refusal);
                    unread(&target, size)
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
        Ok(None) => decode::bytes(target, &payload),
        Err(refusal) => {
            log_refused(host, "a description", &refusal);
            decode::bytes(target, &payload)
        }
    }
}

fn unread(target: &str, size: u32) -> Description {
    Description {
        title: view::described::sized(target, u64::from(size)),
        fields: Vec::new(),
    }
}

pub(crate) fn log_refused(host: &Host, what: &str, refusal: &Error) {
    host.log(format!("{}: {what} refused: {refusal}", Explorer::NAME));
}
