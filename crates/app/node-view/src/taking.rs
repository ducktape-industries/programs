//! Taking on the votes of a validator whose key is on no account, so that nobody is asked for them
//! (valset's README, "Make a computer a validator, or take it out"): an account the reader manages for it, the consent that
//! computer's own key signs there, and its key on the account.
use abi::hex;
use identity_contract::{Account, Consent, Contract as Identity, Kind, Op, Standing};
use serde::Deserialize;
use valset_contract::Contract as Valset;
use view::Ended;
use view::accounts::Holder;
use view::prelude::*;
use vote_view::Undone;

use crate::queries::Node;
use crate::{Nodes, words};

const LABEL: &str = "node";

/// Whose votes are being taken on, and the account its key comes onto once that is made.
pub(crate) struct Taking {
    computer: Vec<u8>,
    pub(crate) account: Option<u64>,
    pub(crate) printed: TextField,
    /// Why what was pasted is not what that computer printed.
    pub(crate) misread: Option<String>,
    pub(crate) refused: Option<String>,
    sending: Option<Task<()>>,
}

/// What `ducktape wallet consent` prints.
#[derive(Deserialize)]
struct Printed {
    account: u64,
    expires_at: u64,
    key: String,
    proof: String,
}

fn name(computer: &[u8]) -> String {
    say!(
        validator_computer,
        computer = design::short_hex(&hex(computer))
    )
}

pub(crate) fn command(account: u64) -> String {
    as_is!(
        "ducktape wallet consent --node-key --account {account}",
        account = account
    )
}

/// The account made for `computer` before, so that a page left halfway goes on where it was, or a new one.
async fn account(host: Host, manager: u64, computer: Vec<u8>) -> Result<u64, String> {
    let name = name(&computer);
    let managed = host.query_all(|page| identity_contract::ask::Managed { by: manager, page });
    let managed = managed
        .await
        .map_err(|refused| design::sentence(&refused))?;
    let is_its = |account: &&Account| {
        let acts = matches!(
            account.kind(),
            Kind::Program {
                standing: Standing::Active,
                ..
            }
        );
        acts & (account.card.name == name)
    };
    if let Some(made) = managed.iter().find(is_its) {
        return Ok(made.number);
    }
    let answer = host.ask::<Submit<Identity>>(Op::CreateAgent { name }).await;
    let ended = host.ended(identity_contract::PROGRAM, answer).await;
    match &ended {
        Ended::Applied(made) => {
            abi::decode(made).map_err(|_| say!(account_was_made_for_it).to_owned())
        }
        _ => Err(design::ended(&ended).unwrap_or_default()),
    }
}

/// A terminal may break a long line, and nothing it prints here holds a space, so none is read.
fn consent(pasted: &str, computer: &[u8], account: u64) -> Result<Consent, String> {
    let pasted: String = pasted.split_whitespace().collect();
    let from = pasted.find('{').unwrap_or_default();
    let to = pasted.rfind('}').map_or(0, |last| last + 1);
    let printed = pasted.get(from..to).unwrap_or_default();
    let printed: Printed =
        serde_json::from_str(printed).map_err(|_| say!(this_is_not_what_command).to_owned())?;
    let (Some(key), Some(proof)) = (design::unhex(&printed.key), design::unhex(&printed.proof))
    else {
        return Err(say!(this_is_not_what_command).to_owned());
    };
    if key != computer {
        return Err(words::another_computers(&design::short_hex(&printed.key)));
    }
    if printed.account != account {
        return Err(words::for_another_account(printed.account));
    }
    Ok(Consent {
        account,
        expires_at: printed.expires_at,
        key,
        proof,
    })
}

/// Puts the key on its account, then has valset ask the reader for the votes that are open: one from
/// before it took that from a voter asks from the next vote on.
async fn taken(host: Host, consent: Consent) -> Result<String, Undone> {
    let add = Op::AddKey {
        scheme: abi::Scheme::Ed25519,
        label: Some(LABEL.to_owned()),
        consent,
    };
    let answer = host.ask::<Submit<Identity>>(add).await;
    let ended = host.ended(identity_contract::PROGRAM, answer).await;
    if let Some(undone) = Undone::at_the_end(&ended) {
        return Err(undone);
    }
    let tells = valset_contract::Op::TellAsked { after: None };
    let answer = host.ask::<Submit<Valset>>(tells).await;
    let ended = host.ended(valset_contract::PROGRAM, answer).await;
    Ok(match ended {
        Ended::Applied(_) => say!(you_vote_for_this_computer).to_owned(),
        _ => say!(you_vote_for_this_computer_now).to_owned(),
    })
}

impl Taking {
    pub(crate) fn sends(&self) -> bool {
        self.sending.is_some()
    }
}

impl Nodes {
    pub(crate) fn is_on_no_account(&self, node: &Node) -> bool {
        let names = self.accounts.names();
        matches!(names.holder(&node.key), Holder::Nobody)
    }

    pub(crate) fn reads_whose_it_is(&self, node: &Node) -> bool {
        let names = self.accounts.names();
        let is_coming = matches!(names.holder(&node.key), Holder::Coming);
        is_coming & self.accounts.refused().is_none()
    }

    pub(crate) fn taking(&self, computer: &[u8]) -> Option<&Taking> {
        let taking = self.taking.as_ref();
        taking.filter(|taking| taking.computer == computer)
    }

    pub(crate) fn begin_taking(&mut self, computer: Vec<u8>, cx: &mut Context<Self>) {
        let Some(reader) = self.storages.reader else {
            return;
        };
        let made = account(cx.host(), reader, computer.clone());
        let sending = cx.hear(made, |view, made, cx| {
            let Some(taking) = &mut view.taking else {
                return;
            };
            taking.sending = None;
            match made {
                Ok(account) => taking.account = Some(account),
                Err(why) => taking.refused = Some(why),
            }
            cx.notify();
        });
        self.taking = Some(Taking {
            computer,
            account: None,
            printed: TextField::default(),
            misread: None,
            refused: None,
            sending: Some(sending),
        });
        cx.notify();
    }

    pub(crate) fn finish_taking(&mut self, cx: &mut Context<Self>) {
        let pressed_on = self.open();
        let Some(taking) = &mut self.taking else {
            return;
        };
        let Some(account) = taking.account.filter(|_| taking.sending.is_none()) else {
            return;
        };
        taking.refused = None;
        taking.misread = None;
        cx.notify();
        let consent = match consent(&taking.printed.text(), &taking.computer, account) {
            Ok(consent) => consent,
            Err(why) => {
                taking.misread = Some(why);
                return;
            }
        };
        let taken = taken(cx.host(), consent);
        taking.sending = Some(cx.hear(taken, |view, taken, cx| {
            match taken {
                Ok(said) => {
                    view.taking = None;
                    view.voting.pressed_on = pressed_on;
                    view.voting.outcome = Some(Ok(said));
                    cx.haptic(Haptic::Done);
                }
                Err(undone) => {
                    if let Some(taking) = &mut view.taking {
                        taking.sending = None;
                        taking.refused = (!undone.is_declined).then_some(undone.why);
                    }
                }
            }
            cx.notify();
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPUTER: [u8; 2] = [0x9c, 0x1e];

    fn printed(key: &str, account: u64) -> String {
        format!(
            "{{\n  \"account\": {account},\n  \"expires_at\": 18446744073709551615,\n  \"key\": \"{key}\",\n  \"proof\": \"0a0b\"\n}}"
        )
    }

    #[test]
    fn what_the_command_prints_is_read_however_it_was_copied() {
        let whole = printed("9c1e", 31);
        let read = consent(&whole, &COMPUTER, 31).unwrap();
        let signed = Consent {
            account: 31,
            expires_at: u64::MAX,
            key: COMPUTER.to_vec(),
            proof: vec![10, 11],
        };
        assert_eq!(read, signed);
        let broken = format!(
            "$ ducktape wallet consent\n{}\n$",
            whole.replace("0a0b", "0a\n0b")
        );
        assert_eq!(consent(&broken, &COMPUTER, 31).unwrap(), signed);
    }

    #[test]
    fn what_another_computer_signed_or_is_for_another_account_says_so() {
        let refused = |pasted: &str| consent(pasted, &COMPUTER, 31).unwrap_err();
        assert_eq!(
            refused(&printed("abcd", 31)),
            words::another_computers("abcd")
        );
        assert_eq!(
            refused(&printed("9c1e", 30)),
            words::for_another_account(30)
        );
        for pasted in ["", "}{", "9c1e", &printed("not hex", 31)] {
            assert_eq!(refused(pasted), say!(this_is_not_what_command), "{pasted}");
        }
    }
}
