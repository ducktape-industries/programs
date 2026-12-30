//! What the view sends: an op and the words of its refusal, and a letter sealed on this device
//! (email-sealed) and the words of why it was not.
use email_contract::{Contract, ID, Letter, Mail, MailId, Mailbox, Op, ThreadId};
use email_sealed::{Keys, Opens, Unopened, Unsealed};
use view::Ended;
use view::methods::{Interface, Submit, refusal};
use view::prelude::*;

use crate::member::InApp;
use crate::words;

async fn ended<P: Interface>(host: &Host, op: P::Op) -> Ended {
    let answer = host.ask::<Submit<P>>(op).await;
    host.ended(P::NAME, answer).await
}

/// An op the reader pressed for: what it returned, or the words of why it did not go.
pub(crate) async fn pressed(host: Host, op: Op) -> Result<Vec<u8>, String> {
    pressed_to::<Contract>(host, op).await
}

/// One of another program's.
pub(crate) async fn pressed_to<P: Interface>(host: Host, op: P::Op) -> Result<Vec<u8>, String> {
    let ended = ended::<P>(&host, op).await;
    let said = design::ended(&ended);
    match ended {
        Ended::Applied(output) => Ok(output),
        _ => Err(said.unwrap_or_default()),
    }
}

/// An op the view sends by itself, felt by nobody.
pub(crate) async fn unasked(host: &Host, op: Op) -> Result<(), Error> {
    match ended::<Contract>(&host.unfelt(), op).await {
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
    /// Nobody knows whether a block took it.
    Unknown,
}

/// A letter, the mailbox it goes out from and the thread it goes in.
pub(crate) struct Leaving {
    pub(crate) mailbox: Mailbox,
    pub(crate) opens: Opens,
    pub(crate) thread: Option<ThreadId>,
    pub(crate) letter: Letter,
}

fn unsealed(why: &Unsealed) -> String {
    match why {
        Unsealed::NoKey => say!(this_address_has_no_lock).to_owned(),
        Unsealed::NotEncrypted(Unopened::NoKey) => say!(this_address_has_no_lock).to_owned(),
        Unsealed::NotEncrypted(why) => words::shut(why),
        Unsealed::NoCarrier(domain) => words::no_carrier(domain),
        Unsealed::TooLarge => say!(this_letter_is_too_large).to_owned(),
        Unsealed::Shut => say!(this_device_cant_open_this_mail).to_owned(),
        Unsealed::OnItsWay => say!(this_letter_is_on_its).to_owned(),
        Unsealed::NotSealed => say!(it_could_not_be_sealed).to_owned(),
        Unsealed::Failed(refusal) => design::sentence(refusal),
    }
}

pub(crate) async fn letter(host: Host, mut leaving: Leaving, id: [u8; ID]) -> Went {
    let keys = Keys(host.clone());
    let ended = loop {
        let place = (&leaving.mailbox, leaving.thread);
        let (opens, letter) = (&leaving.opens, &leaving.letter);
        let sealed = email_sealed::letter::<InApp, _>(&host, &keys, opens, place, id, letter);
        let op = match sealed.await {
            Ok(op) => op,
            Err(why) => return Went::Refused(unsealed(&why)),
        };
        let ended = ended::<Contract>(&host, op.clone()).await;
        let is_behind =
            matches!(&ended, Ended::Refused(why) if why.code == email_sealed::KEY_BEHIND);
        if !is_behind {
            break ended;
        }
        let rekeyed = email_sealed::once_rekeyed(&host, &keys, &op, &leaving.mailbox).await;
        leaving.mailbox = match rekeyed {
            Ok(mailbox) => mailbox,
            Err(why) => return Went::Refused(unsealed(&why)),
        };
    };
    let said = design::ended(&ended).unwrap_or_default();
    match ended {
        Ended::Applied(output) => match abi::decode::<MailId>(&output) {
            Ok(mail) => Went::Kept(mail),
            Err(_) => Went::Refused(say!(network_took_it_and_named).to_owned()),
        },
        Ended::Unknown => Went::Unknown,
        Ended::Refused(_) | Ended::Unsent(_) | Ended::Lost => Went::Refused(said),
    }
}

pub(crate) async fn again(host: Host, opens: Opens, mail: Mail) -> Result<Vec<u8>, String> {
    let op = email_sealed::once_more::<InApp>(&host, &opens, &mail).await;
    let op = op.map_err(|why| unsealed(&why))?;
    pressed(host, op).await
}
