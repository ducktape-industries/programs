//! What an account did lately, as whoever keeps it lists it (the `activity` trait): the newest ops the
//! account sent, each said by what its transaction did, whether it applied and its place on the chain.
use activity_trait::Sent;
use futures::future::join_all;
use store::PageRequest;
use view::described;
use view::prelude::*;

pub const SHOWN: usize = 8;

#[derive(Clone, Default, PartialEq)]
pub struct Recent {
    pub now: u64,
    pub items: Vec<Signed>,
}

/// One op it sent. Described once, it stays so: an op that ran never changes, and nodes forget it.
#[derive(Clone, PartialEq)]
pub struct Signed {
    pub title: String,
    is_described: bool,
    pub applied: bool,
    pub height: u64,
    pub position: u32,
    pub time: u64,
}

pub async fn recent(host: Host, account: u64, held: Vec<Signed>) -> Result<Recent, Error> {
    let is_listed_by_none = host.seated(activity_trait::NAME).await?.is_none();
    if is_listed_by_none {
        return Ok(Recent::default());
    }
    let tip = host.ask::<ChainBlocks>(BlockPage {
        before: None,
        limit: 1,
        most: 0,
    });
    let sent = host.query(activity_trait::ask::Sent {
        account,
        page: PageRequest::first(SHOWN as u64),
    });
    let (tip, sent) = futures::try_join!(tip, sent)?;
    let sent = sent.items.into_iter().filter_map(|row| row.read());
    let items = sent.map(|sent| {
        let held = held.iter().find(|held| held.is_of(&sent)).cloned();
        let host = &host;
        async move {
            match held {
                Some(held) => held,
                None => signed(host, sent).await,
            }
        }
    });
    Ok(Recent {
        now: tip.blocks.first().map_or(0, |block| block.time),
        items: join_all(items).await,
    })
}

impl Signed {
    fn is_of(&self, sent: &Sent) -> bool {
        let is_its_place = (self.height, self.position) == (sent.height, sent.position);
        self.is_described & is_its_place
    }
}

async fn signed(host: &Host, sent: Sent) -> Signed {
    let said = said(host, &sent).await;
    let is_described = matches!(said, Said::Described(_));
    let title = match said {
        Said::Described(title) => title,
        Said::Sized(size) => described::sized(&sent.program, size),
        Said::Nothing => described::untold(&sent.program),
    };
    Signed {
        title,
        is_described,
        applied: sent.applied,
        height: sent.height,
        position: sent.position,
        time: sent.time,
    }
}

/// What is known of a transaction.
enum Said {
    Described(String),
    Sized(u64),
    Nothing,
}

async fn said(host: &Host, sent: &Sent) -> Said {
    let at = TxAsk {
        tx: TxRef::At {
            height: sent.height,
            position: sent.position,
        },
        most: described::MOST_READ_FOR_A_ROW,
    };
    let located = host.ask::<ChainTx>(at).await;
    let Some(located) = read_logged(host, "a transaction", located).flatten() else {
        return Said::Nothing;
    };
    let tx = located.tx;
    let said = match tx.payload {
        Some(payload) => {
            let said = described::op(host, &tx.target, payload, tx.receipt.as_ref()).await;
            read_logged(host, "a description", said).flatten()
        }
        None => None,
    };
    let title = said.map(|op| op.title).filter(|title| !title.is_empty());
    title.map_or_else(|| Said::Sized(tx.size.into()), Said::Described)
}

fn read_logged<T>(host: &Host, what: &str, answer: Result<T, Error>) -> Option<T> {
    match answer {
        Ok(read) => Some(read),
        Err(refusal) => {
            let name = <crate::Members as View>::NAME;
            host.log(format!("{name}: {what} refused: {refusal}"));
            None
        }
    }
}
