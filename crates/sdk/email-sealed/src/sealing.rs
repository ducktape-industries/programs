//! A letter sealed on this device to its mailbox and to the carrier before anything of it leaves, and
//! one kept already sealed to its carrier once more.
use email_contract::{
    Carrier, Envelope, FIRST_WORDS, ID, LARGEST, Letter, Mail, Mailbox, MailboxId, Op, Sender,
    Standing, Taking, ThreadId, Way, What, ask, item,
};
use encryption_contract::in_thing;
use error::Error;
use mail::sealing::{Kept, Made, To};
use mls_view::Device;

use crate::{Asks, Keys, Mailer, Opens, Unopened, carriers, thing};

/// Why a letter was not sealed. Nothing of it left this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsealed {
    /// The address has no key yet.
    NoKey,
    /// Nothing carries mail for this domain.
    NoCarrier(String),
    /// It would be a mail of more than [`LARGEST`] bytes.
    TooLarge,
    /// It was not encrypted for those who read the address.
    NotEncrypted(Unopened),
    /// Nothing this device holds opens the letter that is to go once more.
    Shut,
    /// The letter that is to go once more is on its way, or went out.
    OnItsWay,
    /// A key it was to be sealed to is none.
    NotSealed,
    Failed(Error),
}

impl From<Error> for Unsealed {
    fn from(error: Error) -> Self {
        Unsealed::Failed(error)
    }
}

async fn carrier<H: Device>(host: &H, address: &str) -> Result<Carrier, Unsealed> {
    let domain = email_contract::domain(address);
    let mut carriers = carriers(host).await?.into_iter();
    let found = carriers.find(|carrier| carrier.domain == domain);
    found.ok_or_else(|| Unsealed::NoCarrier(domain.to_owned()))
}

async fn drawn<const N: usize, H: Device>(host: &H) -> Result<[u8; N], Error> {
    let mut drawn = [0; N];
    for piece in drawn.chunks_mut(32) {
        let random = host.random32().await?;
        piece.copy_from_slice(&random[..piece.len()]);
    }
    Ok(drawn)
}

fn envelope(letter: &Letter) -> Envelope {
    let first_words: String = mail::reading::first_words(&letter.text);
    Envelope {
        from: letter.from.clone(),
        sender: Sender::Us,
        to: letter.to.iter().chain(&letter.cc).cloned().collect(),
        subject: letter.subject.clone(),
        first_words: first_words.chars().take(FIRST_WORDS).collect(),
        files: letter.attached().count() as u32,
    }
}

/// An id for a letter, drawn before it is sealed: who sends it holds the id from then on, and asks by it
/// ([`kept_as`](crate::kept_as)) what became of the letter where no answer came.
pub async fn letter_id<H: Device>(host: &H) -> Result<[u8; ID], Error> {
    drawn(host).await
}

async fn encrypted<A: Asks>(
    keys: &Keys<A>,
    home: MailboxId,
    id: &[u8; ID],
    content: &[u8],
) -> Result<encryption_contract::Sealed, Unopened> {
    let thing = thing(home);
    let named = in_thing(&thing, &item(id));
    loop {
        match keys.encrypt(&named, content.to_vec()).await {
            Err(Unopened::KeyBehind) => {
                keys.wait_for_next(&thing, None).await?;
            }
            ended => return ended,
        }
    }
}

async fn made<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    kept: Kept<'_>,
    mailbox: &Mailbox,
    letter: &Letter,
) -> Result<Made, Unsealed> {
    let (envelope, body) = (envelope(letter), abi::encode(letter));
    let own = (mailbox.key.as_ref()).filter(|_| mailbox.taking == Taking::Mail);
    let made = match (&mailbox.under.0, own) {
        (Some(_), _) => {
            let content = drawn(host).await?;
            let key = encrypted(keys, mailbox.home(), &kept.mail, &content).await;
            let key = key.map_err(Unsealed::NotEncrypted)?;
            kept.under(content, (key.version, key.bytes), &envelope, body)
        }
        (None, Some(key)) => {
            let to = To::Mailbox {
                key: key.n,
                public: &key.public,
            };
            kept.mail(to, &envelope, body, &drawn(host).await?)
        }
        (None, None) => return Err(Unsealed::NoKey),
    };
    made.map_err(|_| Unsealed::NotSealed)
}

async fn keyed<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    mailbox: &Mailbox,
) -> Result<Mailbox, Unsealed> {
    match mailbox.taking {
        Taking::NewKeyOwed => past(host, keys, None, mailbox).await,
        Taking::Mail | Taking::NotYet => Ok(mailbox.clone()),
    }
}

pub async fn letter<S: Mailer, A: Asks>(
    host: &S::Host,
    keys: &Keys<A>,
    opens: &Opens,
    (mailbox, thread): (&Mailbox, Option<ThreadId>),
    id: [u8; ID],
    letter: &Letter,
) -> Result<Op, Unsealed> {
    if letter.weight() > LARGEST {
        return Err(Unsealed::TooLarge);
    }
    let carrier = carrier(host, &opens.address).await?;
    let mailbox = keyed(host, keys, mailbox).await?;
    let kept = opens.kept(id);
    let made = made(host, keys, kept, &mailbox, letter).await?;
    let wrap = drawn(host).await?;
    let to_carrier = kept.wrap(&carrier.opens, What::ToCarrier, &made.content, wrap);
    let to_carrier = to_carrier.map_err(|_| Unsealed::NotSealed)?;
    S::put(host, made.parts).await?;
    Ok(Op::Send {
        mailbox: mailbox.id,
        thread,
        sealed: made.sealed,
        to_carrier,
    })
}

pub async fn once_rekeyed<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    refused: &Op,
    mailbox: &Mailbox,
) -> Result<Mailbox, Unsealed> {
    let behind = match refused {
        Op::Send { sealed, .. } => sealed.under_a_key().map(|key| key.version),
        _ => None,
    };
    past(host, keys, behind, mailbox).await
}

async fn past<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    behind: Option<u32>,
    mailbox: &Mailbox,
) -> Result<Mailbox, Unsealed> {
    let next = keys.wait_for_next(&thing(mailbox.home()), behind).await;
    next.map_err(Unsealed::NotEncrypted)?;
    let asked = ask::Mailbox {
        mailbox: mailbox.id,
    };
    let row = host.query(asked).await.map_err(Unsealed::Failed)?;
    row.and_then(|row| row.read()).ok_or(Unsealed::NoKey)
}

pub async fn once_more<S: Mailer>(
    host: &S::Host,
    opens: &Opens,
    mail: &Mail,
) -> Result<Op, Unsealed> {
    let is_on_its_way = matches!(
        mail.way,
        Way::Out {
            standing: Standing::Waiting | Standing::Taken | Standing::Sent { .. },
            ..
        }
    );
    if is_on_its_way {
        return Err(Unsealed::OnItsWay);
    }
    let content = opens.content(&mail.sealed).ok_or(Unsealed::Shut)?;
    let carrier = carrier(host, &opens.address).await?;
    let kept = opens.kept(mail.sealed.id);
    let wrap = drawn(host).await?;
    let to_carrier = kept.wrap(&carrier.opens, What::ToCarrier, &content, wrap);
    Ok(Op::SendAgain {
        mail: mail.id,
        to_carrier: to_carrier.map_err(|_| Unsealed::NotSealed)?,
    })
}

#[cfg(test)]
#[path = "tests/guide.rs"]
mod tests;
