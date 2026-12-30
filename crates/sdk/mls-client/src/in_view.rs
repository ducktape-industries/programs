//! The code of mls on a device as the client: the app keeps the device's member, signs the ops with nobody
//! looking, and opened what was left for the account's recovery words as they were typed. A pass that no
//! node answered is run again as one does.
use error::Error;
use mls_contract::{AccountNumber, BY_WORDS, ByWords, Contract, Op, PROGRAM};
use mls_keys::{Asked, Hosted};
use program::abi::encode;
use view::host::{Ended, unanswered};
use view::methods::{Call, NamedSubmit, SignForProgram, Submitted, refusal};
use view::{AskAgain, Host};

use crate::{Client, Holder, Slot, Stands, enter};

impl Client for Host {
    async fn send(&self, op: Op) -> Result<(), Error> {
        let host = self.unfelt();
        let signs_unasked = (host.hosted().await).is_some_and(|app| app.signs_for_program());
        let sent = match signs_unasked {
            true => host.ask::<SignForProgram>(encode(&op)).await,
            false => {
                let call = Call::unmarked::<Contract>(PROGRAM, &op);
                host.ask::<NamedSubmit>(call).await
            }
        };
        let cut_short = |why: &str| Err(Error::new(refusal::REQUEST_CLOSED, why));
        match ended(&host, sent).await {
            Ended::Applied(_) => Ok(()),
            Ended::Refused(refusal) | Ended::Unsent(refusal) => Err(refusal),
            Ended::Lost => cut_short("no block took what this device sent"),
            Ended::Unknown => cut_short("no answer came back to what this device sent"),
        }
    }

    async fn by_words(&self) -> Result<Vec<ByWords>, Error> {
        let opened = view::store::secret_get(self, BY_WORDS).await?;
        Ok(opened.unwrap_or_default())
    }
}

/// How an op ended, waited for over a connection that was lost: a commit proposed while the one before it
/// may still land would leave this device behind its own group.
async fn ended(host: &Host, sent: Result<Submitted, Error>) -> Ended {
    let is_told_by_a_block = matches!(&sent, Ok(Submitted::InDoubt { until, .. }) if *until > 0);
    let mut again = None;
    loop {
        let ended = host.ended(PROGRAM, sent.clone()).await;
        let waits = is_told_by_a_block & (ended == Ended::Unknown);
        if !waits {
            return ended;
        }
        let again = again.get_or_insert_with(|| AskAgain::new(host.clone()));
        if !again.due().await {
            return ended;
        }
    }
}

/// Runs this device's pass with nobody looking, and again as a node answers where none answered it. A
/// program's refusal ends it: it would refuse the same again.
pub async fn keeps_up(
    host: &Host,
    slot: &Slot<InApp>,
    me: AccountNumber,
    signer: &[u8],
) -> Result<Stands, Error> {
    let mut again = None;
    loop {
        let ended = enter::<InApp>(host, slot, me, signer, None).await;
        let is_due = ended.as_ref().is_err_and(unanswered);
        if !is_due {
            return ended;
        }
        let again = again.get_or_insert_with(|| AskAgain::new(host.clone()));
        if !again.due().await {
            return ended;
        }
    }
}

/// This device's member of its account's group, which the app keeps.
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
