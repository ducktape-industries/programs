//! What the code of other programs asks Email's for on this device: a mail's content key, by the name the
//! contract gives it in its address.
use email_contract::{PROGRAM, ask};
use email_sealed::Keys;
use encryption_role::device::{Encryption, Error};
use encryption_role::{Named, Resource, Sealed};
use futures::StreamExt as _;
use view::prelude::{Host, HostSession};

pub struct ContentKeys(Host);

impl From<Host> for ContentKeys {
    fn from(host: Host) -> Self {
        Self(host)
    }
}

impl ContentKeys {
    fn keys(&self) -> Keys<Host> {
        Keys(self.0.clone())
    }

    async fn address_of(&self, thing: &Resource) -> Option<String> {
        let mailbox = Named::of(thing).thing.id.parse().ok()?;
        let row = self.0.query(ask::Mailbox { mailbox }).await.ok()??;
        Some(row.read()?.address)
    }
}

impl Encryption for ContentKeys {
    const PROGRAM: &'static str = PROGRAM;
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);

    async fn encrypt(&self, thing: Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
        self.keys().encrypt(&thing, plain).await
    }

    async fn decrypt(&self, thing: Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
        let session = self.0.subscribe::<HostSession>(()).next().await;
        let chain = session.transpose()?.unwrap_or_default().chain_id;
        email_sealed::decrypted(&self.0, &self.keys(), &chain, &thing, sealed).await
    }

    async fn comes(&self, thing: Resource, version: u32) -> Result<bool, Error> {
        self.keys().comes(&thing, version).await
    }

    async fn called(&self, thing: &Resource) -> Option<String> {
        let address = self.address_of(thing).await?;
        Some(say!(mail_in_address, address))
    }
}
