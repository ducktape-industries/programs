//! What an account did lately, as the `activity` program indexes it: the newest frames the account
//! acted in, each said by what its transaction did, whether it applied and its place on the chain.
use ::activity_contract::{Frame, PageRequest};
use futures::future::join_all;
use view::described;
use view::prelude::*;

pub const SHOWN: usize = 8;
const ROW_PAYLOAD: u32 = 4 << 10;

#[derive(Clone, Default, PartialEq)]
pub struct Recent {
    pub now: u64,
    pub items: Vec<Signed>,
}

#[derive(Clone, PartialEq)]
pub struct Signed {
    pub title: String,
    pub applied: bool,
    pub height: u64,
    pub position: u32,
    pub time: u64,
}

pub async fn recent(host: Host, account: u64) -> Result<Recent, Error> {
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
    let items = acted.items.into_iter().map(|frame| signed(&host, frame));
    Ok(Recent {
        now: tip.blocks.first().map_or(0, |block| block.time),
        items: join_all(items).await,
    })
}

async fn signed(host: &Host, frame: Frame) -> Signed {
    let title = title(host, &frame).await;
    Signed {
        title: title.unwrap_or_else(|| described::called(&frame.target).to_owned()),
        applied: frame.applied,
        height: frame.height,
        position: frame.position,
        time: frame.time,
    }
}

async fn title(host: &Host, frame: &Frame) -> Option<String> {
    let at = TxAsk {
        tx: TxRef::At {
            height: frame.height,
            position: frame.position,
        },
        most: ROW_PAYLOAD,
    };
    let located = host.ask::<ChainTx>(at).await;
    let tx = read(host, "a transaction", located).flatten()?.tx;
    let said = match tx.payload {
        Some(payload) => {
            let said = described::op(host, &tx.target, payload, tx.receipt.as_ref()).await;
            read(host, "a description", said).flatten()
        }
        None => None,
    };
    let title = said.map(|op| op.title).filter(|title| !title.is_empty());
    Some(title.unwrap_or_else(|| described::sized(&tx.target, tx.size.into())))
}

fn read<T>(host: &Host, what: &str, answer: Result<T, Error>) -> Option<T> {
    match answer {
        Ok(read) => Some(read),
        Err(refusal) => {
            let name = <crate::Members as View>::NAME;
            host.log(format!("{name}: {what} refused: {refusal}"));
            None
        }
    }
}
