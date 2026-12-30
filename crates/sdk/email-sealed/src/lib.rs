//! email's mailboxes on any device: the sealed conversation each has (`Mailboxes`), its key and what
//! its readers' devices owe it (`keys`), its mails opened (`Opens`), and its letters made of what
//! their writers typed (`formatted`) and sealed (`sealing`). What holds the device's member and
//! reaches the network is the client's (`Mailer`).
use std::marker::PhantomData;

use abi::BlobId;
use conversations_contract::Resource;
use conversations_sealed::{Client, Crossing, Holder, Readers, Sealed, Words};
use email_contract::{MAILBOX, MailboxId, PROGRAM};
use error::Error;
use mls_view::{Device, ready};

mod answers;
mod formatted;
mod keys;
mod listing;
mod opening;
mod sealing;

pub use conversations_sealed::Ended;

pub use answers::{Answered, also_sent_to, people, says_nothing, written};
pub use formatted::{Part, Says, formatted, parts};
pub use keys::{Act, Secrets, Stands, kept, lend, pay, read, settled};
pub use listing::{Held, carriers, kept_as, mailboxes, names, thread};
pub use opening::{Opens, Unread};
pub use sealing::{Unsealed, letter, letter_id, once_more};

/// How a client tells email something and reaches the sealed parts of its mails.
pub trait Mailer: Holder {
    fn tell(host: &Self::Host, op: email_contract::Op) -> impl Future<Output = Result<(), Error>>;
    fn put(host: &Self::Host, parts: Vec<Vec<u8>>) -> impl Future<Output = Result<(), Error>>;
    fn part(host: &Self::Host, part: &BlobId) -> impl Future<Output = Result<Vec<u8>, Error>>;
}

/// email's mailboxes as conversations-sealed's client reads them.
pub struct Mailboxes<S>(PhantomData<S>);

pub type Slot<S> = mls_view::Slot<Sealed<Mailboxes<S>>>;

pub fn place(mailbox: MailboxId) -> String {
    email_contract::resource(PROGRAM, mailbox).key()
}

pub async fn enter<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    signer: &[u8],
    pressed: bool,
) -> Result<Ended, Error> {
    let held = ready(host, slot, me).await?;
    conversations_sealed::keep_account::<Mailboxes<S>>(host, &held, signer, pressed).await
}

impl<S: Holder> Client for Mailboxes<S> {
    const PROGRAM: &'static str = PROGRAM;
    type Host = S::Host;
    type Kept = S::Kept;
    type Keys<'a> = S::Keys<'a>;

    fn words() -> Words {
        S::words()
    }

    async fn open(host: &S::Host, chain: Vec<u8>, account: u64) -> Result<S::Kept, Error> {
        S::open(host, chain, account).await
    }

    fn keys<'a>(host: &'a S::Host, kept: &'a S::Kept) -> S::Keys<'a> {
        S::keys(host, kept)
    }

    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8> {
        conversations_contract::group_id(chain, place)
    }

    fn resource(place: &str) -> Resource {
        Resource::of_key(place).unwrap_or_else(|| Resource::new(PROGRAM, MAILBOX, place))
    }

    fn place(resource: &Resource) -> String {
        resource.key()
    }

    async fn readers(host: &S::Host, place: &str) -> Result<Readers, Error> {
        let Ok(mailbox) = Self::resource(place).id.parse() else {
            return Ok(Readers::default());
        };
        let asked = email_contract::ask::Mailbox { mailbox };
        let mailbox = host.query(asked).await?.and_then(|mailbox| mailbox.read());
        Ok(Readers {
            accounts: mailbox.map(|mailbox| mailbox.readers),
            direct: false,
            archived: false,
        })
    }

    fn between_networks(_place: &str) -> bool {
        false
    }

    fn id_there(_message_id: &str) -> Option<&str> {
        None
    }

    async fn crossing(_host: &S::Host, _place: &str) -> Result<Crossing, Error> {
        Ok(Crossing::Closed)
    }

    async fn submit(host: &S::Host, op: conversations_contract::Op) -> conversations_sealed::Sent {
        S::submit(host, op).await
    }

    async fn landed<T>(
        host: &S::Host,
        op: conversations_contract::Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        S::landed(host, op, shown).await
    }
}
