//! What the view sends: an op and the words of its refusal, and a letter, sealed on this device to
//! its mailbox and to the carrier before anything of it leaves.
use email_contract::{
    BODY, Carrier, Envelope, FIRST_WORDS, ID, LARGEST, Letter, Mail, MailId, Mailbox, Op, PROGRAM,
    Sender, ThreadId, What, ask,
};
use mail::sealing::{Kept, RANDOM, WRAP};
use view::Ended;
use view::methods::{BlobBody, HostRandom, NewBlob, PutBlobs, Submit, refusal};
use view::prelude::*;

use crate::opens::Opens;
use crate::words;

async fn ended(host: &Host, op: Op) -> Ended {
    let answer = host.ask::<Submit<email_contract::Contract>>(op).await;
    host.ended(PROGRAM, answer).await
}

/// An op the reader pressed for: what it returned, or the words of why it did not go.
pub(crate) async fn pressed(host: Host, op: Op) -> Result<Vec<u8>, String> {
    let ended = ended(&host, op).await;
    let said = design::ended(&ended);
    match ended {
        Ended::Applied(output) => Ok(output),
        _ => Err(said.unwrap_or_default()),
    }
}

/// An op the view sends by itself, felt by nobody.
pub(crate) async fn unasked(host: &Host, op: Op) -> Result<(), Error> {
    match ended(&host.unfelt(), op).await {
        Ended::Applied(_) => Ok(()),
        Ended::Refused(refused) | Ended::Unsent(refused) => Err(refused),
        Ended::Lost => Err(Error::new("wrong_state", say!(network_did_not_take_it))),
        Ended::Unknown => Err(Error::new(
            refusal::NODE_FAILED,
            say!(network_did_not_take_it),
        )),
    }
}

/// How the sending of a letter ended.
pub(crate) enum Went {
    /// The network keeps it under this number and sends it on its way.
    Kept(MailId),
    Refused(String),
    /// Nobody knows whether a block took this op: sent again, the network keeps one letter.
    InDoubt(Op, String),
}

/// A letter, the mailbox it goes out from and the thread it goes in.
pub(crate) struct Leaving {
    pub(crate) mailbox: Mailbox,
    pub(crate) opens: Opens,
    pub(crate) thread: Option<ThreadId>,
    pub(crate) letter: Letter,
}

fn unsealed(_: impl std::fmt::Debug) -> Error {
    Error::new("invalid_input", say!(it_could_not_be_sealed))
}

async fn carrier(host: &Host, address: &str) -> Result<Carrier, Error> {
    let domain = email_contract::domain(address);
    let carriers = host.query_all(|page| ask::Carriers { page }).await?;
    let mut carriers = carriers.into_iter().filter_map(|carrier| carrier.read());
    let found = carriers.find(|carrier| carrier.domain == domain);
    found.ok_or_else(|| Error::new("not_found", words::no_carrier(domain)))
}

async fn drawn<const N: usize>(host: &Host) -> Result<[u8; N], Error> {
    let drawn = host.ask::<HostRandom>(N as u32).await?;
    let drawn = <[u8; N]>::try_from(drawn);
    drawn.map_err(|_| Error::new("host_fault", say!(this_device_gave_too_few)))
}

fn envelope(letter: &Letter) -> Envelope {
    let first_words: String = mail::reading::first_words(&letter.text);
    Envelope {
        from: letter.from.clone(),
        sender: Sender::Us,
        to: letter.to.iter().chain(&letter.cc).cloned().collect(),
        subject: letter.subject.clone(),
        first_words: first_words.chars().take(FIRST_WORDS).collect(),
        files: letter.files.len() as u32,
    }
}

async fn sealed(host: &Host, leaving: &Leaving) -> Result<Op, Error> {
    let Leaving {
        mailbox,
        opens,
        thread,
        letter,
    } = leaving;
    let key = mailbox.key.as_ref();
    let key = key.ok_or_else(|| Error::new("wrong_state", say!(this_address_has_no_lock)))?;
    let carrier = carrier(host, &mailbox.address).await?;
    let kept = Kept {
        network: &opens.network,
        program: PROGRAM,
        address: &mailbox.address,
        mail: drawn::<ID>(host).await?,
    };
    let to = mail::sealing::Mailbox {
        key: key.n,
        public: &key.public,
    };
    let random = drawn::<RANDOM>(host).await?;
    let wrap = drawn::<WRAP>(host).await?;
    let body = abi::encode(letter);
    if body.len() as u64 > LARGEST {
        return Err(Error::new("invalid_input", say!(these_files_are_too_large)));
    }
    let made = kept.mail(to, &envelope(letter), body, &random);
    let made = made.map_err(unsealed)?;
    let to_carrier = kept.wrap(&carrier.opens, What::ToCarrier, &made.content, wrap);
    let to_carrier = to_carrier.map_err(unsealed)?;
    let blobs = made.parts.into_iter().map(|part| NewBlob {
        kind: BODY.to_owned(),
        body: BlobBody::Bytes(part),
    });
    let blobs = blobs.collect();
    host.put(PutBlobs { blobs }).await?;
    Ok(Op::Send {
        mailbox: mailbox.id,
        thread: *thread,
        sealed: made.sealed,
        to_carrier,
    })
}

/// Sends a letter; `in_doubt` is the op that sent the same one before, where nobody knows whether a
/// block took it.
pub(crate) async fn letter(host: Host, leaving: Leaving, in_doubt: Option<Op>) -> Went {
    let op = match in_doubt {
        Some(op) => op,
        None => match sealed(&host, &leaving).await {
            Ok(op) => op,
            Err(refused) => return Went::Refused(design::sentence(&refused)),
        },
    };
    let ended = ended(&host, op.clone()).await;
    let said = design::ended(&ended).unwrap_or_default();
    match ended {
        Ended::Applied(output) => match abi::decode::<MailId>(&output) {
            Ok(mail) => Went::Kept(mail),
            Err(_) => Went::Refused(say!(network_took_it_and_named).to_owned()),
        },
        Ended::Unknown => Went::InDoubt(op, said),
        Ended::Refused(_) | Ended::Unsent(_) | Ended::Lost => Went::Refused(said),
    }
}

/// A letter kept here sent on its way once more, its content key wrapped to the keys its carrier
/// holds now.
pub(crate) async fn again(host: Host, opens: Opens, mail: Mail) -> Result<Vec<u8>, String> {
    let rewrapped = async {
        let content = opens.content(&mail.sealed);
        let content = content
            .ok_or_else(|| Error::new("unauthorized", say!(this_device_cant_open_this_mail)))?;
        let carrier = carrier(&host, &opens.address).await?;
        let kept = Kept {
            network: &opens.network,
            program: PROGRAM,
            address: &opens.address,
            mail: mail.sealed.id,
        };
        let wrap = drawn::<WRAP>(&host).await?;
        let to_carrier = kept.wrap(&carrier.opens, What::ToCarrier, &content, wrap);
        to_carrier.map_err(unsealed)
    };
    let to_carrier = rewrapped
        .await
        .map_err(|refused| design::sentence(&refused))?;
    let op = Op::SendAgain {
        mail: mail.id,
        to_carrier,
    };
    pressed(host, op).await
}
