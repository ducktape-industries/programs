//! The page Town is drawn in. The view carries it, so a network that holds none yet is given it by
//! the first signed-in person who opens Town, and no one publishes it by hand.
use crate::Town;
use view::Host;
use view::methods::{BlobBody, NewBlob, PutBlobs};
use view::prelude::*;

const BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/page.html"));
const BLOB: &str = include_str!(concat!(env!("OUT_DIR"), "/page-blob.txt"));
const KIND: &str = "artifact";

#[derive(Default)]
pub(crate) enum Page {
    #[default]
    Unasked,
    Asking {
        _work: Task<()>,
    },
    Held,
    Refused(String),
}

impl Page {
    pub(crate) fn url(&self, chain: &str) -> Result<String, String> {
        match self {
            Page::Held => ducklink::mint(chain, blobs_contract::PROGRAM, &[BLOB.trim()])
                .ok_or_else(|| "Connecting to Town…".into()),
            Page::Unasked | Page::Asking { .. } => Err("Connecting to Town…".into()),
            Page::Refused(why) => Err(format!("Town's page could not be opened: {why}")),
        }
    }
}

impl Town {
    /// Whether asking again can give another answer. Someone signed out is let in by signing in.
    pub(crate) fn may_hold_page_again(&self) -> bool {
        let is_refused = matches!(self.runtime.stay.page, Page::Refused(_));
        is_refused & self.runtime.session.account.is_some()
    }

    pub(crate) fn hold_page(&mut self, cx: &mut Context<Self>) {
        let session = &self.runtime.session;
        let settled = matches!(self.runtime.stay.page, Page::Asking { .. } | Page::Held);
        let asks = session.connected && !settled;
        if !asks {
            return;
        }
        let work = held(cx.host(), session.account.is_some());
        let work = cx.land(work, |town, held, cx| {
            town.runtime.stay.page = match held {
                Ok(()) => Page::Held,
                Err(error) => Page::Refused(error.message),
            };
            cx.notify();
        });
        self.runtime.stay.page = Page::Asking { _work: work };
    }
}

async fn held(host: Host, signed_in: bool) -> Result<(), Error> {
    let digest = design::unhex(BLOB.trim()).and_then(|digest| digest.try_into().ok());
    let blob = abi::BlobId::Sha256(digest.expect("web/build.py writes a sha256"));
    let known = host.ask::<Query<blobs_contract::Contract>>(blobs_contract::Query::Held { blob });
    if let blobs_contract::Reply::Held(Some(_)) = known.await? {
        return Ok(());
    }
    if !signed_in {
        return Err(Error::new(
            "signed_out",
            "this network does not hold it yet. Sign in, and Town puts it there.",
        ));
    }
    let page = NewBlob {
        kind: KIND.into(),
        body: BlobBody::Bytes(BYTES.to_vec()),
    };
    host.put(PutBlobs { blobs: vec![page] }).await?;
    Ok(())
}
