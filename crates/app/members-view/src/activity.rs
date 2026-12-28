//! What an account did lately, as the `activity` program indexes it: the newest frames the account
//! acted in, each said by what its transaction did, whether it applied and its place on the chain.
use ::activity_contract::{Frame, PageRequest};
use futures::future::join_all;
use view::described;
use view::prelude::*;

pub const SHOWN: usize = 8;

#[derive(Clone, Default, PartialEq)]
pub struct Recent {
    pub now: u64,
    pub items: Vec<Signed>,
}

/// One frame it acted in. Described once, it stays so: a frame never changes, and nodes forget it.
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
    let tip = host.ask::<ChainBlocks>(BlockPage {
        before: None,
        limit: 1,
        most: 0,
    });
    let acted = host.query(::activity_contract::ask::Acted {
        account,
        page: PageRequest::first(SHOWN as u64),
    });
    let (tip, acted) = futures::try_join!(tip, acted)?;
    let items = acted.items.into_iter().map(|frame| {
        let held = held.iter().find(|held| held.is_of(&frame)).cloned();
        let host = &host;
        async move {
            match held {
                Some(held) => held,
                None => signed(host, frame).await,
            }
        }
    });
    Ok(Recent {
        now: tip.blocks.first().map_or(0, |block| block.time),
        items: join_all(items).await,
    })
}

impl Signed {
    fn is_of(&self, frame: &Frame) -> bool {
        let is_its_place = (self.height, self.position) == (frame.height, frame.position);
        self.is_described & is_its_place
    }
}

async fn signed(host: &Host, frame: Frame) -> Signed {
    let said = said(host, &frame).await;
    let is_described = matches!(said, Said::Described(_));
    let title = match said {
        Said::Described(title) => title,
        Said::Sized(size) => described::sized(&frame.target, size),
        Said::Nothing => described::untold(&frame.target),
    };
    Signed {
        title,
        is_described,
        applied: frame.applied,
        height: frame.height,
        position: frame.position,
        time: frame.time,
    }
}

/// What is known of a transaction.
enum Said {
    Described(String),
    Sized(u64),
    Nothing,
}

async fn said(host: &Host, frame: &Frame) -> Said {
    let at = TxAsk {
        tx: TxRef::At {
            height: frame.height,
            position: frame.position,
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
