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
    Held {
        by: String,
    },
    Refused(String),
}

impl Page {
    pub(crate) fn url(&self, chain: &str) -> Result<String, String> {
        match self {
            Page::Held { by } => ducklink::mint(chain, by, &[BLOB.trim()])
                .ok_or_else(|| say!(connecting_to_town).into()),
            Page::Unasked | Page::Asking { .. } => Err(say!(connecting_to_town).into()),
            Page::Refused(why) => Err(say!(towns_page_could_not_be, why)),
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
        let settled = matches!(
            self.runtime.stay.page,
            Page::Asking { .. } | Page::Held { .. }
        );
        let asks = session.connected && !settled;
        if !asks {
            return;
        }
        let work = held(cx.host(), session.account.is_some());
        let work = cx.land(work, |town, held, cx| {
            town.runtime.stay.page = match held {
                Ok(by) => Page::Held { by },
                Err(error) => Page::Refused(design::sentence(&error)),
            };
            cx.notify();
        });
        self.runtime.stay.page = Page::Asking { _work: work };
    }
}

/// The program that holds the page.
async fn held(host: Host, signed_in: bool) -> Result<String, Error> {
    let digest = design::unhex(BLOB.trim()).and_then(|digest| digest.try_into().ok());
    let blob = abi::BlobId::Sha256(digest.expect("web/build.py writes a sha256"));
    let by = host.seat(abi::role::BLOBS);
    let known = host.query(blobs_role::ask::Held { blob });
    let (by, known) = futures::try_join!(by, known)?;
    if known.is_some() {
        return Ok(by);
    }
    if !signed_in {
        return Err(Error::new("signed_out", say!(this_network_does_not_hold)));
    }
    let page = NewBlob {
        kind: KIND.into(),
        body: BlobBody::Bytes(BYTES.to_vec()),
    };
    host.put(PutBlobs { blobs: vec![page] }).await?;
    Ok(by)
}
