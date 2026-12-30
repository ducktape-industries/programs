//! What the secret commands do: a value sealed on this computer to everyone who may read it, a copy
//! opened here, and who may read one. An agent may use them too, on a key of its own; one that has
//! none seals values and opens none (`lent.rs`).
use std::collections::{BTreeMap, BTreeSet};

use mls_view::{Store as _, ready};
use program::code;
use secrets_contract::{AccountNumber, Op, RefRow, SecretRef, ask};
use secrets_sealed::{Client, Ended, New, Opened, Reader, Shut, Stands, Unput, enter};
use zeroize::Zeroizing;

use crate::net::Net;
use crate::person::Person;
use crate::stop::Stop;

/// The secret a name says: `github` is `me`'s own, `15/github` account 15's.
pub fn refer(named: &str, me: AccountNumber) -> SecretRef {
    let of_another = named.split_once('/').and_then(|(owner, name)| {
        let owner = owner.parse().ok()?;
        (!name.is_empty()).then(|| (owner, name.to_owned()))
    });
    let (owner, name) = of_another.unwrap_or_else(|| (me, named.to_owned()));
    SecretRef { owner, name }
}

/// The name that says a secret to `me`.
pub fn called(of: &SecretRef, me: AccountNumber) -> String {
    match refer(&of.name, me) == *of {
        true => of.name.clone(),
        false => format!("{}/{}", of.owner, of.name),
    }
}

/// The name this network's Secrets keeps device groups under, or why it seals no value.
pub async fn kept_as(client: &impl Client) -> Result<String, Stop> {
    let kept_as = client.answer(ask::KeptAs).await;
    kept_as.map_err(|refused| match refused.code.as_str() {
        code::UNKNOWN_PROGRAM => Stop::NoSecrets,
        code::INVALID_INPUT => Stop::OlderSecrets,
        _ => Stop::Failed(refused),
    })
}

/// A value to put, and whom to let in with it.
pub struct Given {
    pub label: Option<String>,
    pub readers: Vec<AccountNumber>,
    pub value: Zeroizing<Vec<u8>>,
}

/// Stops at an account nothing can be sealed to, and at an agent unless `agrees` to what is said of
/// who could open what it is let read.
pub async fn may_let_in(
    client: &impl Client,
    accounts: &[AccountNumber],
    agrees: impl Fn(&str) -> bool,
) -> Result<(), Stop> {
    for account in accounts.iter().copied() {
        let reader = secrets_sealed::reader(client, account).await?;
        let (manager, on) = match reader.ok_or(Stop::NoSuchAccount(account))? {
            Reader::Person => continue,
            Reader::Nobody => return Err(Stop::NothingToSealTo(account)),
            Reader::Agent { manager, on } => (manager, on),
        };
        let on = match on.is_empty() {
            true => String::new(),
            false => format!(" ({})", on.join(", ")),
        };
        let warning = format!(
            "account {account} is an agent: what it may read opens on the computer that keeps its \
             key{on}, for whoever controls that computer, and for account {manager}, which manages \
             the agent"
        );
        if !agrees(&warning) {
            return Err(Stop::AgentNotLetIn(warning));
        }
    }
    Ok(())
}

/// Seals a value to everyone who may read it and puts it. Answers who of them has no copy yet.
pub async fn puts(
    client: &impl Client,
    of: &SecretRef,
    given: &Given,
) -> Result<Vec<AccountNumber>, Stop> {
    let stands = secrets_sealed::stands(client, of).await?;
    let new = New {
        over: stands.as_ref(),
        label: given.label.as_deref(),
        readers: &given.readers,
        value: &given.value,
    };
    let put = secrets_sealed::put(client, of, new).await;
    put.map_err(|unput| match unput {
        Unput::OwnerHasNoKey => Stop::MakerHasNoKey(of.clone()),
        Unput::NobodyHasAKey => Stop::NobodyToSealTo(of.name.clone()),
        Unput::Failed(error) | Unput::Unlanded(error) => Stop::Failed(error),
    })
}

/// The secrets an account made, with how each stands, and those others let it read.
pub struct Listed {
    pub mine: Vec<(RefRow, Stands)>,
    pub shared: Vec<RefRow>,
}

/// One secret with how it stands, and the names of the accounts that read it.
pub struct Shown {
    pub of: SecretRef,
    pub stands: Stands,
    pub names: BTreeMap<AccountNumber, String>,
}

impl<N: Net> Person<N> {
    fn my_own(&self, named: &str) -> Result<SecretRef, Stop> {
        let of = refer(named, self.account);
        match of.owner == self.account {
            true => Ok(of),
            false => Err(Stop::NotYourSecret(named.to_owned())),
        }
    }

    pub async fn enters_its_secrets(&self, presses: bool) -> Result<(), Stop> {
        let (hand, me) = (&self.for_secrets, self.account);
        kept_as(hand).await?;
        let held = ready(hand, &self.secrets, me).await?;
        self.takes_its_place(hand, &held).await?;
        match enter(hand, &self.secrets, me, &hand.key, presses).await? {
            Ended::Within => {}
            Ended::Waits => hand.log(
                "this computer is not among your devices in Secrets yet. Open Secrets in the app on \
                 another device of yours, or run `ducktape-sealed secret list` there, and your \
                 secrets open here. Where none is left, run `ducktape-sealed secret start-again` \
                 here: what you and others put from then on opens",
            ),
            Ended::Taken => hand.log(
                "your secrets were last opened by another app on this computer's key, as where this \
                 computer was copied or restored from a backup, so they open there alone. Run \
                 `ducktape-sealed secret start-again` here, and they open here instead",
            ),
        }
        Ok(())
    }

    async fn opens(&self, named: &str) -> Result<Opened, Stop> {
        let (hand, me) = (&self.for_secrets, self.account);
        let of = refer(named, me);
        let opened = secrets_sealed::open(hand, &self.secrets, me, &of).await;
        opened.map_err(|why| Stop::SecretShut {
            named: named.to_owned(),
            why,
        })
    }

    pub async fn opens_secret(&self, named: &str) -> Result<Opened, Stop> {
        self.enters_its_secrets(false).await?;
        self.opens(named).await
    }

    pub async fn opens_secrets(&self, named: &[&str]) -> Result<Vec<Opened>, Stop> {
        self.enters_its_secrets(false).await?;
        let mut values = Vec::new();
        for named in named {
            values.push(self.opens(named).await?);
        }
        Ok(values)
    }

    pub async fn lists_secrets(&self) -> Result<Listed, Stop> {
        self.enters_its_secrets(false).await?;
        let hand = &self.for_secrets;
        let mut mine = Vec::new();
        for row in secrets_sealed::mine(hand, self.account).await? {
            let of = SecretRef {
                owner: row.owner,
                name: row.name.clone(),
            };
            let stands = secrets_sealed::stands(hand, &of).await?;
            mine.extend(stands.map(|stands| (row, stands)));
        }
        let shared = secrets_sealed::shared(hand, self.account).await?;
        Ok(Listed { mine, shared })
    }

    pub async fn shows_secret(&self, named: &str) -> Result<Shown, Stop> {
        self.enters_its_secrets(false).await?;
        let of = refer(named, self.account);
        let stands = secrets_sealed::stands(&self.for_secrets, &of).await?;
        let stands = stands.ok_or_else(|| Stop::NoSuchSecret(named.to_owned()))?;
        let readers = stands.readers.iter().chain([&stands.owner]);
        let accounts: BTreeSet<AccountNumber> = readers.map(|reader| reader.account).collect();
        let names = self.names(accounts).await?;
        Ok(Shown { of, stands, names })
    }

    pub async fn puts_secret(
        &self,
        named: &str,
        given: &Given,
    ) -> Result<Vec<AccountNumber>, Stop> {
        let of = self.my_own(named)?;
        self.enters_its_secrets(true).await?;
        puts(&self.for_secrets, &of, given).await
    }

    /// Lets accounts read a secret of this person's. Answers who of them has no copy yet.
    pub async fn shares_secret(
        &self,
        named: &str,
        accounts: &[AccountNumber],
    ) -> Result<Vec<AccountNumber>, Stop> {
        let of = self.my_own(named)?;
        self.enters_its_secrets(false).await?;
        let (hand, me) = (&self.for_secrets, self.account);
        let shared = secrets_sealed::share(hand, &self.secrets, me, &of.name, accounts).await;
        shared.map_err(|why| match why {
            Shut::NoSuchSecret => Stop::NoSuchSecret(named.to_owned()),
            Shut::Failed(error) | Shut::Unlanded(error) => error.into(),
            why => Stop::SecretShut {
                named: named.to_owned(),
                why,
            },
        })
    }

    async fn sends_secret(&self, op: Op) -> Result<(), Stop> {
        kept_as(&self.for_secrets).await?;
        let landed = self.for_secrets.land(vec![op]).await;
        landed.map_err(|unlanded| Stop::Failed(unlanded.into()))
    }

    pub async fn unshares_secret(
        &self,
        named: &str,
        accounts: Vec<AccountNumber>,
    ) -> Result<(), Stop> {
        let name = self.my_own(named)?.name;
        self.sends_secret(Op::Withdraw { name, accounts }).await
    }

    pub async fn removes_secret(&self, named: &str) -> Result<(), Stop> {
        let name = self.my_own(named)?.name;
        self.sends_secret(Op::Remove { name }).await
    }

    /// The name secrets keeps device groups under, or none on a network where it seals no value.
    pub async fn secrets_kept_as(&self) -> Result<Option<String>, Stop> {
        match kept_as(&self.for_secrets).await {
            Ok(kept_as) => Ok(Some(kept_as)),
            Err(Stop::NoSecrets | Stop::OlderSecrets) => Ok(None),
            Err(stop) => Err(stop),
        }
    }

    /// Whether the account keeps a key in secrets, so that values are sealed to it.
    pub async fn keeps_secrets(&self) -> Result<bool, Stop> {
        if self.secrets_kept_as().await?.is_none() {
            return Ok(false);
        }
        let accounts = vec![self.account];
        let keys = self.for_secrets.answer(ask::Keys { accounts }).await?;
        Ok(keys.into_iter().flatten().next().is_some())
    }
}
