//! An account's recovery words: a key of it whose secret is twelve words on paper. Made here, they
//! join the account and its devices leave them what opens its messages, mail and secrets; typed here,
//! they let this computer onto it and open what was left them, as identity's guide says ("Recovery keys").
use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;

use error::Error;
use identity_contract::{Admission, CONSENT_NAMESPACE, Consent, Op, PageRequest, ask};
use keyscheme::Signer;
use keystore::kind::Kind;
use mls_client::left_to;
use mls_contract::ByWords;
use mls_view::recovery::{LABEL_ON_THE_ACCOUNT, Opened, SCHEME, Words};
use mls_view::{Device as _, Store as _, enrolled, ready};
use zeroize::Zeroizing;

use crate::hand::{Hand, asked};
use crate::key::where_kept;
use crate::net::{Landed, Net};
use crate::person::{Person, only_a_person};
use crate::rooms::PAGE;
use crate::shelf::Shelf;
use crate::stop::Stop;

const WORDS_NOT_SHOWN_YET: &str = "recovery/words";
const ENDS_WITH_ITS_KEYS: u64 = u64::MAX;

/// What the words make: a key that may stand on an account, and what opens what is sealed to it.
pub struct Paper {
    pub signer: Arc<dyn Signer>,
    opens: Words,
}

impl Paper {
    pub fn of(words: &str) -> Result<Self, Stop> {
        let [paper, _by_the_key_older_apps_made] = Self::by_each_key_of(words)?;
        Ok(paper)
    }

    pub fn by_each_key_of(words: &str) -> Result<[Self; 2], Stop> {
        let seed = keystore::userkey::seed_of_mnemonic(words).map_err(Stop::Here)?;
        let by = |kind: Kind| Self {
            signer: kind.signer(&seed),
            opens: Words::of(&seed),
        };
        Ok([by(Kind::MlDsa65), by(Kind::Ed25519)])
    }
}

async fn sent(net: &impl Net, signer: &dyn Signer, op: &Op) -> Landed {
    let sent = net.send_as(signer, identity_contract::PROGRAM, abi::encode(op));
    sent.await
}

async fn landed_or_shown(
    landed: Landed,
    shown: impl AsyncFnOnce() -> Result<bool, Error>,
) -> Result<(), Error> {
    match landed {
        Landed::Unknown(error) => match shown().await? {
            true => Ok(()),
            false => Err(error),
        },
        answered => answered.applied().map(drop),
    }
}

pub async fn puts_on_account(
    by: &impl Net,
    joining: &dyn Signer,
    (chain, account): (&str, u64),
    label: String,
) -> Result<(), Error> {
    let (consenting, key) = (by.signer(), joining.public_key());
    let scheme = joining.scheme().scheme();
    let generation = asked(by, ask::Generation { key: key.clone() }).await?;
    let admission = Admission {
        network: mls_view::network(chain).into_bytes(),
        scheme,
        key: key.clone(),
        generation,
        account,
        expires_at: ENDS_WITH_ITS_KEYS,
    };
    let consent = Consent {
        key: consenting.public_key(),
        account,
        expires_at: ENDS_WITH_ITS_KEYS,
        proof: consenting.sign(CONSENT_NAMESPACE, &admission.preimage()),
    };
    let add = Op::AddKey {
        scheme,
        label: Some(label),
        consent,
    };
    let shown = async || Ok(asked(by, ask::OfKey { key }).await? == Some(account));
    landed_or_shown(sent(by, joining, &add).await, shown).await
}

async fn standing_on_an_account<N: Net>(
    papers: [Paper; 2],
    speaks_by: impl Fn(&Paper) -> N,
) -> Result<(Paper, N, u64), Stop> {
    let mut stop = Stop::WordsOfNoAccount;
    for paper in papers {
        let (by_words, key) = (speaks_by(&paper), paper.signer.public_key());
        match asked(&by_words, ask::OfKey { key }).await {
            Ok(Some(account)) => return Ok((paper, by_words, account)),
            Ok(None) => {}
            Err(refused) => stop = refused.into(),
        }
    }
    Err(stop)
}

pub async fn joins_by_words<N: Net>(
    papers: [Paper; 2],
    speaks_by: impl Fn(&Paper) -> N,
    computer: &dyn Signer,
    label: String,
    chain: &str,
) -> Result<Paper, Stop> {
    let (paper, by_words, account) = standing_on_an_account(papers, speaks_by).await?;
    let key = computer.public_key();
    let is_on_an_account = asked(&by_words, ask::OfKey { key }).await?.is_some();
    if is_on_an_account {
        return Ok(paper);
    }
    only_a_person(&by_words, account).await?;
    puts_on_account(&by_words, computer, (chain, account), label).await?;
    Ok(paper)
}

fn words_not_shown_yet_or_new(shelf: &Shelf) -> Result<Zeroizing<String>, Error> {
    if let Some(kept) = shelf.kept(WORDS_NOT_SHOWN_YET)? {
        let kept = abi::decode(&kept).map_err(program::kernel::error_from)?;
        return Ok(Zeroizing::new(kept));
    }
    let words = Zeroizing::new(keystore::userkey::new_words());
    shelf.keep(WORDS_NOT_SHOWN_YET, &Zeroizing::new(abi::encode(&*words)))?;
    Ok(words)
}

/// What the account's devices left the words, of each program they seal things in.
struct Left {
    rooms: Vec<Opened>,
    mail: Vec<Opened>,
    secrets: Vec<Opened>,
    key: Vec<ByWords>,
}

async fn left_of<N: Net>(
    hand: &Hand<N>,
    program: &str,
    opened: &mut BTreeMap<String, Vec<Opened>>,
) -> Result<Vec<Opened>, Error> {
    let program = program.into();
    let kept_as = conversations_contract::ask::KeptAs { program };
    let kept_as = hand.query(kept_as).await?;
    Ok(opened.remove(&kept_as).unwrap_or_default())
}

impl<N: Net> Person<N> {
    pub async fn makes_words(
        &self,
        prints: impl FnOnce(&str, bool) -> io::Result<()>,
    ) -> Result<(), Stop> {
        let shelf = &self.hand.shelf;
        let words = words_not_shown_yet_or_new(shelf)?;
        let paper = Paper::of(&words)?;
        let published = self.publishes(&paper).await;
        published.map_err(Stop::WordsUnshown)?;
        let opens_all = self.leaves_all_to(&paper).await;
        let opens_all = opens_all.unwrap_or_else(|fault| {
            self.hand.log(&fault.to_string());
            false
        });
        let printed = prints(&words, opens_all);
        let unprinted = |error: io::Error| Error::new("not_printed", error.to_string());
        printed.map_err(|error| Stop::WordsUnshown(unprinted(error)))?;
        Ok(shelf.remove(WORDS_NOT_SHOWN_YET)?)
    }

    async fn publishes(&self, paper: &Paper) -> Result<(), Error> {
        let (net, signer) = (&*self.hand.net, &*paper.signer);
        let place = (self.hand.shelf.chain(), self.account);
        puts_on_account(net, signer, place, LABEL_ON_THE_ACCOUNT.to_owned()).await?;
        let sealing_key = paper.opens.sealing_key();
        let publish = Op::PublishRecoveryKey {
            scheme: SCHEME.to_owned(),
            sealing_key: sealing_key.clone(),
        };
        let shown = async || self.has_published(&sealing_key).await;
        landed_or_shown(sent(net, signer, &publish).await, shown).await
    }

    async fn has_published(&self, sealing_key: &[u8]) -> Result<bool, Error> {
        let account = self.account;
        let mut page = PageRequest::first(PAGE);
        loop {
            let published = self.hand.query(ask::RecoveryKeys { account, page }).await?;
            let mut keys = published.items.iter();
            if keys.any(|key| key.sealing_key == sealing_key) {
                return Ok(true);
            }
            match published.next {
                Some(next) => page = PageRequest::resume(Some(next), PAGE),
                None => return Ok(false),
            }
        }
    }

    async fn leaves_all_to(&self, paper: &Paper) -> Result<bool, Stop> {
        let (hand, mail, me) = (&self.hand, &self.mail, self.account);
        let held = ready(hand, &self.rooms, me).await?;
        let is_in_the_rooms = enrolled(hand, &held, &hand.key).await?;
        if is_in_the_rooms {
            chat_sealed::enter(hand, &self.rooms, me, &hand.key, false).await?;
        }
        let held = ready(mail, &self.mailboxes, me).await?;
        let is_in_its_older_mail = enrolled(mail, &held, &mail.key).await?;
        if is_in_its_older_mail {
            self.enters_its_older_mail(false).await?;
        }
        self.goes_on_in_secrets().await?;
        let keeps_keys = self.leaves_the_key().await?;
        self.leaves_its_mail_to_the_key().await?;
        let left = self.left_to(paper).await?;
        let opens_mail =
            !left.mail.is_empty() || !self.reads_mail().await? || self.has_encryption().await?;
        let opens_secrets = !left.secrets.is_empty() || !self.keeps_secrets().await?;
        let opens_by_key = !left.key.is_empty() | !keeps_keys;
        Ok(!left.rooms.is_empty() && opens_mail && opens_secrets && opens_by_key)
    }

    async fn leaves_its_mail_to_the_key(&self) -> Result<(), Stop> {
        if self.reads_mail().await? {
            self.keeps_all_keys().await?;
        }
        Ok(())
    }

    /// Leaves new words what opens the account's secrets, where this computer is in them already.
    async fn goes_on_in_secrets(&self) -> Result<(), Stop> {
        if self.secrets_kept_as().await?.is_none() {
            return Ok(());
        }
        let (hand, me) = (&self.for_secrets, self.account);
        let held = ready(hand, &self.secrets, me).await?;
        if enrolled(hand, &held, &hand.key).await? {
            secrets_sealed::enter(hand, &self.secrets, me, &hand.key, false).await?;
        }
        Ok(())
    }

    async fn reads_mail(&self) -> Result<bool, Error> {
        let email = programs_contract::ask::Program(email_contract::PROGRAM.into());
        let (_, running) = self.hand.query(email).await?;
        if running.is_none() {
            return Ok(false);
        }
        let addresses = email_sealed::mailboxes(&self.mail, Some(self.account)).await?;
        Ok(!addresses.is_empty())
    }

    async fn left_to(&self, paper: &Paper) -> Result<Left, Stop> {
        let key = paper.signer.public_key();
        let mut seals = Vec::new();
        let mut after = None;
        loop {
            let asked = ask::RecoverySeals {
                key: key.clone(),
                page: PageRequest::resume(after, PAGE),
            };
            let page = self.hand.query(asked).await?;
            seals.extend(page.items);
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        let mut opened = (paper.opens).open(self.hand.shelf.chain(), self.account, &seals);
        let of_secrets = self.secrets_kept_as().await?;
        let of_secrets = of_secrets.and_then(|kept_as| opened.remove(&kept_as));
        let by_key = left_to(&self.for_key, self.account, (&key, &paper.opens)).await;
        Ok(Left {
            key: where_kept(by_key)?.unwrap_or_default(),
            secrets: of_secrets.unwrap_or_default(),
            rooms: left_of(&self.hand, chat_contract::PROGRAM, &mut opened).await?,
            mail: left_of(&self.mail, email_contract::PROGRAM, &mut opened).await?,
        })
    }

    pub async fn recovers(&self, paper: &Paper) -> Result<(), Stop> {
        let key = paper.signer.public_key();
        let of = self.hand.query(ask::OfKey { key }).await?;
        if of != Some(self.account) {
            return Err(Stop::NotItsWords(self.account));
        }
        let left = self.left_to(paper).await?;
        let Left {
            rooms,
            mail,
            secrets,
            key,
        } = left;
        if !rooms.is_empty() {
            self.hand.keep_recovered(&rooms)?;
        }
        if !mail.is_empty() {
            self.mail.keep_recovered(&mail)?;
        }
        if !secrets.is_empty() {
            self.for_secrets.keep_recovered(&secrets)?;
        }
        if !key.is_empty() {
            self.for_key.keep_by_words(&key)?;
        }
        if !rooms.is_empty() {
            self.enters_its_rooms(true).await?;
            chat_sealed::send_archives(&self.hand, &self.rooms, self.account).await?;
        }
        if !mail.is_empty() {
            self.enters_its_older_mail(true).await?;
        }
        if !secrets.is_empty() {
            self.enters_its_secrets(true).await?;
        }
        if !key.is_empty() {
            self.enters_for_its_key().await?;
            self.leaves_its_mail_to_the_key().await?;
        }
        let of_older = rooms.is_empty() && mail.is_empty() && secrets.is_empty();
        match of_older && key.is_empty() {
            true => Err(Stop::WordsOpenNothing),
            false => Ok(()),
        }
    }
}
