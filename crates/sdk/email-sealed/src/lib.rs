//! email's mailboxes on any device: what opens the mail of each (`keys`), its mails opened (`Opens`), and
//! its letters made of what their writers typed (`formatted`) and sealed (`sealing`). What asks encryption's
//! code (`Asks`) and reaches the network is the client's (`Mailer`). `Mailboxes` is the sealed conversation
//! each had before its key was at the role `encryption`, read for older mail.
use std::marker::PhantomData;

use abi::BlobId;
use conversations_sealed::{Client, Crossing, Holder, Readers, Sealed, Words};
use email_contract::{MAILBOX, MailboxId, PROGRAM};
use encryption_role::Resource;
use error::Error;
use mls_view::Device;

mod answers;
mod formatted;
mod keys;
mod listing;
mod opening;
mod sealing;

pub use answers::{Answered, also_sent_to, people, says_nothing, written};
pub use encryption_role::KEY_BEHIND;
pub use encryption_role::device::{Asks, Error as Unopened, Keys};
pub use formatted::{Part, Says, formatted, parts};
pub use keys::{
    Contents, Older, Secrets, Stands, bring_older, contents, decrypted, lacking, read, read_its_own,
};
pub use listing::{Held, apps, carriers, kept_as, mailboxes, names, thread};
pub use opening::{Opens, Unread};
pub use sealing::{Unsealed, for_an_app, letter, letter_id, once_more, once_rekeyed};

/// How a client reaches the sealed parts of email's mails.
pub trait Mailer: Holder {
    fn put(host: &Self::Host, parts: Vec<Vec<u8>>) -> impl Future<Output = Result<(), Error>>;
    fn part(host: &Self::Host, part: &BlobId) -> impl Future<Output = Result<Vec<u8>, Error>>;
}

/// email's mailboxes as conversations-sealed's client reads what their conversations held.
pub struct Mailboxes<S>(PhantomData<S>);

pub type Slot<S> = mls_view::Slot<Sealed<Mailboxes<S>>>;

pub fn thing(mailbox: MailboxId) -> Resource {
    email_contract::resource(PROGRAM, mailbox)
}

pub fn place(mailbox: MailboxId) -> String {
    thing(mailbox).key()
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
        ops: Vec<conversations_contract::Op>,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, conversations_sealed::Unlanded> {
        S::landed(host, ops, shown).await
    }
}
