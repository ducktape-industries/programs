//! What an account did lately, as the `activity` program indexes it: the newest frames the
//! account acted in, each the program it went to, whether it applied and its place on the chain.
//! A phone's rows are titled by what each transaction did, as the Expo app's are; the desk's
//! list their frames and read no transaction (#378).
use ::activity_contract::{Frame, PageRequest};
use futures::future::try_join_all;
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
    pub target: String,
    /// What the transaction did, as its program describes it, else its
    /// program and size (Expo's `signed`, `members.ts:55-60`); read for a
    /// phone only, `None` on the desk
    pub title: Option<String>,
    pub applied: bool,
    pub height: u64,
    pub position: u32,
    pub time: u64,
}

impl Signed {
    /// What the row says the frame did: its transaction's title, or, on
    /// the desk, whose rows are untitled, the program it went to.
    pub fn title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.target)
    }
}

impl From<Frame> for Signed {
    fn from(frame: Frame) -> Self {
        Signed {
            target: frame.target,
            title: None,
            applied: frame.applied,
            height: frame.height,
            position: frame.position,
            time: frame.time,
        }
    }
}

/// `account`'s newest frames, each titled (`titled`, a phone) by
/// what its transaction did.
pub async fn recent(host: Host, account: u64, titled: bool) -> Result<Recent, Error> {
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
        let host = &host;
        async move {
            if !titled {
                return Ok(Some(Signed::from(frame)));
            }
            let title = frame_transaction_title(host, &frame).await?;
            Ok::<_, Error>(title.map(|title| Signed {
                title: Some(title),
                ..Signed::from(frame)
            }))
        }
    });
    let items = try_join_all(items).await?.into_iter().flatten().collect();
    Ok(Recent {
        now: tip.blocks.first().map_or(0, |block| block.time),
        items,
    })
}

async fn frame_transaction_title(host: &Host, frame: &Frame) -> Result<Option<String>, Error> {
    let at = TxAsk {
        tx: TxRef::At {
            height: frame.height,
            position: frame.position,
        },
        most: ROW_PAYLOAD,
    };
    let Some(Located { tx, .. }) = host.ask::<ChainTx>(at).await? else {
        return Ok(None);
    };
    let described = match tx.payload {
        Some(payload) => {
            host.ask::<ProgramDescribe>((tx.target.clone(), payload))
                .await
        }
        None => Ok(None),
    };
    let described = described.unwrap_or_else(|refusal| {
        let name = <crate::Members as View>::NAME;
        host.log(format!("{name}: a description refused: {refusal}"));
        None
    });
    let title = described
        .map(|op| op.title)
        .filter(|title| !title.is_empty());
    Ok(Some(title.unwrap_or_else(|| {
        crate::words::sized(&tx.target, tx.size.into())
    })))
}
