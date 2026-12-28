//! This device's member of the sealed conversation each mailbox has, as email-sealed's `Mailer`: the
//! app host keeps it, and the view signs, sends and sees its ops land.
use conversations_contract::Op;
use conversations_sealed::{Holder, Sent, Words};
use email_contract::{BODY, BlobId, PROGRAM};
use email_sealed::Mailer;
use mls_view::mls_keys;
use view::methods::{BlobBody, NewBlob, PutBlobs};
use view::pictures::read_blob;
use view::prelude::{Error, Host};

use crate::send;

pub(crate) struct InApp;

pub(crate) type Mailboxes = email_sealed::Mailboxes<InApp>;
pub(crate) type Slot = email_sealed::Slot<InApp>;

impl Holder for InApp {
    type Host = Host;
    type Kept = mls_keys::Hosted;
    type Keys<'a> = mls_keys::Asked<mls_keys::Hosted>;

    fn words() -> Words {
        Words {
            unopened: say!(this_device_cant_open_this_mail),
            waits: say!(this_device_waits_for_another),
            not_live: say!(this_device_waits_for_another),
            not_landed: say!(network_did_not_take_it),
        }
    }

    async fn open(host: &Host, _chain: Vec<u8>, _account: u64) -> Result<mls_keys::Hosted, Error> {
        mls_keys::Hosted::open(host, PROGRAM).await
    }

    fn keys<'a>(_host: &'a Host, kept: &'a mls_keys::Hosted) -> mls_keys::Asked<mls_keys::Hosted> {
        mls_keys::Asked(kept.clone())
    }

    async fn submit(host: &Host, op: Op) -> Sent {
        conversations_sealed::submit(
            host,
            op,
            say!(network_did_not_take_it),
            say!(no_answer_came_back),
        )
        .await
    }

    async fn landed<T>(
        host: &Host,
        op: Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        conversations_sealed::landed(host, op, shown).await
    }
}

impl Mailer for InApp {
    async fn tell(host: &Host, op: email_contract::Op) -> Result<(), Error> {
        send::unasked(host, op).await
    }

    async fn put(host: &Host, parts: Vec<Vec<u8>>) -> Result<(), Error> {
        let blobs = parts.into_iter().map(|part| NewBlob {
            kind: BODY.to_owned(),
            body: BlobBody::Bytes(part),
        });
        let blobs = blobs.collect();
        host.put(PutBlobs { blobs }).await.map(drop)
    }

    async fn part(host: &Host, part: &BlobId) -> Result<Vec<u8>, Error> {
        read_blob(host, part).await
    }
}
