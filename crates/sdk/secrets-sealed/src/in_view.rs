//! A view as the client: the app keeps the device's member, signs and sends the ops as one act, and
//! lets go of the copies it put once the act that names them applies.
use blobs_contract::{Contract as Blobs, Query as OfBlobs, Reply as FromBlobs};
use error::Error;
use mls_keys::{Asked, Hosted};
use program::Ask;
use secrets_contract::{AccountNumber, BlobId, COPY_KIND, Op, PROGRAM};
use view::methods::{BlobBody, BulkStep, Bulked, NewBlob, PutBlobs, Query, encode, refusal};
use view::pictures::read_blob;
use view::{Ended, Host, bulk, design};

use crate::{Client, Holder, copies_in};

fn step(target: &str, body: Vec<u8>) -> BulkStep {
    BulkStep {
        target: target.to_owned(),
        body,
        fills: Vec::new(),
    }
}

/// Takes the copies of a refused act off the network again, which one put brought under one number.
async fn takes_back(host: &Host, copies: Vec<BlobId>) -> Result<(), Error> {
    let Some(blob) = copies.first().copied() else {
        return Ok(());
    };
    let held = host.ask::<Query<Blobs>>(OfBlobs::Held { blob }).await?;
    let FromBlobs::Held(Some(held)) = held else {
        return Ok(());
    };
    let release = blobs_contract::Op::Release {
        from: held.bundle,
        to: held.bundle + 1,
        kind: COPY_KIND.to_owned(),
    };
    let step = step(blobs_contract::PROGRAM, encode(&release));
    bulk::send(host, vec![step]).await.map(drop)
}

impl Client for Host {
    async fn network(&self) -> Result<Vec<u8>, Error> {
        let chain_id = mls_view::Device::chain_id(self).await?;
        Ok(mls_view::network(&chain_id).into_bytes())
    }

    async fn answer<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        Host::query(self, ask).await
    }

    async fn put(&self, copies: Vec<Vec<u8>>) -> Result<Vec<BlobId>, Error> {
        let blob = |copy| NewBlob {
            kind: COPY_KIND.to_owned(),
            body: BlobBody::Bytes(copy),
        };
        let blobs = copies.into_iter().map(blob).collect();
        let digests = Host::put(self, PutBlobs { blobs }).await?;
        Ok(digests.into_iter().map(BlobId::Sha256).collect())
    }

    async fn land(&self, ops: Vec<Op>) -> Result<(), Error> {
        let steps = ops.iter().map(|op| step(PROGRAM, encode(op)));
        let steps = steps.collect();
        let answer = bulk::send(self, steps).await.map(Bulked::submitted);
        let ended = self.ended(PROGRAM, answer).await;
        let said = design::ended(&ended);
        match ended {
            Ended::Applied(_) => Ok(()),
            Ended::Refused(refused) | Ended::Unsent(refused) => {
                if let Err(kept) = takes_back(self, copies_in(&ops)).await {
                    let why = kept.message;
                    self.log(format!(
                        "secrets: copies nobody has stay on the network: {why}"
                    ));
                }
                Err(refused)
            }
            Ended::Lost | Ended::Unknown => {
                Err(Error::new(refusal::NODE_FAILED, said.unwrap_or_default()))
            }
        }
    }

    async fn blob(&self, copy: &BlobId) -> Result<Vec<u8>, Error> {
        read_blob(self, copy).await
    }
}

/// This device's member of its account's group for secrets, which the app keeps.
pub struct InApp;

impl Holder for InApp {
    type Host = Host;
    type Kept = Hosted;
    type Keys<'a> = Asked<Hosted>;

    async fn open(host: &Host, _chain: Vec<u8>, _account: AccountNumber) -> Result<Hosted, Error> {
        Hosted::open(host, PROGRAM).await
    }

    fn keys<'a>(_host: &'a Host, kept: &'a Hosted) -> Asked<Hosted> {
        Asked(kept.clone())
    }
}
