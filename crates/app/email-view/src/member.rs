//! This device's member of the sealed conversation each mailbox has, through which the mailbox's key
//! reaches its readers' devices: email's `conversations_sealed::Client`.
use conversations_contract::{Op, Resource};
use conversations_sealed::{Client, Crossing, Readers, Sent, Words};
use email_contract::{MAILBOX, MailboxId, PROGRAM};
use mls_view::mls_keys;
use view::prelude::{Error, Host};

pub(crate) struct Mailboxes;

pub(crate) type Slot = mls_view::Slot<conversations_sealed::Sealed<Mailboxes>>;
pub(crate) type Held = conversations_sealed::Held<Mailboxes>;

pub(crate) fn place(mailbox: MailboxId) -> String {
    email_contract::resource(PROGRAM, mailbox).key()
}

impl Client for Mailboxes {
    const PROGRAM: &'static str = PROGRAM;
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

    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8> {
        conversations_contract::group_id(chain, place)
    }

    fn resource(place: &str) -> Resource {
        Resource::of_key(place).unwrap_or_else(|| Resource::new(PROGRAM, MAILBOX, place))
    }

    fn place(resource: &Resource) -> String {
        resource.key()
    }

    async fn readers(host: &Host, place: &str) -> Result<Readers, Error> {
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

    async fn crossing(_host: &Host, _place: &str) -> Result<Crossing, Error> {
        Ok(Crossing::Closed)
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
