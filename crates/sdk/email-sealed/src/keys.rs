//! A mailbox's key on this device: every secret of it the device opens, and the one thing its
//! readers' devices still owe the mailbox (its group sealed or committed, its next key made or
//! handed on), told from what the network holds and done by whichever device comes first.
use std::collections::BTreeSet;

use conversations_contract::{Address, Group, Principal, generation_of};
use conversations_sealed::{Client as _, Holder, Lost, Opened, Post, Posted, Readers, Standing};
use email_contract::{Keyring, Mailbox, MailboxId, MailboxKey, Op, Taking};
use error::Error;
use mls_keys::Keys as _;
use mls_view::{Device, Store as _, ready};

use crate::{Mailboxes, Mailer, Slot, place};

/// A mailbox's secret halves by their numbers.
pub type Secrets = BTreeSet<(u32, [u8; mail::sealing::KEY])>;

type Held<S> = conversations_sealed::Held<Mailboxes<S>>;

const ROWS: u32 = 200;
const NAMED: usize = 16;

/// A message of the mailbox's conversation that this device opened, and the keyring in it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Carried {
    post: u64,
    by: u64,
    generation: u64,
    epoch: u64,
    secrets: Secrets,
}

/// What a mailbox is owed, `at` the generation and epoch of its group it was told from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Seal,
    StartAgain {
        at: (u64, u64),
    },
    Commit {
        at: (u64, u64),
    },
    /// Make key `n` and post it beside every earlier one this device holds.
    Make {
        n: u32,
        at: (u64, u64),
    },
    /// Post the key that stands again, for whoever came after it.
    HandOn {
        at: (u64, u64),
    },
    /// Say on chain which key the message holds.
    Name {
        post: u64,
        public: Vec<u8>,
    },
}

/// What the network holds of a mailbox, as this device reads it: the secrets it opens, whether the
/// key that stands is one of them, and what the mailbox is owed next by a device like this one
/// ([`Stands::due`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stands {
    group: Option<Group>,
    standing: Standing,
    pub secrets: Secrets,
    pub opens: bool,
    owed: Option<Act>,
}

impl Stands {
    /// The key mail is sealed to now, where this device has it.
    pub fn key(&self) -> Option<(u32, [u8; mail::sealing::KEY])> {
        self.secrets.last().copied().filter(|_| self.opens)
    }

    /// What a device does for the mailbox now, by itself or as its person pressed.
    pub fn due(&self, pressed: bool) -> Option<&Act> {
        self.owed.as_ref().filter(|_| pressed | !self.is_taken())
    }

    /// Whether the mailbox's group has to be started again over the account's own seat in it, which
    /// an app on a copy of this computer may read by: its person's press alone does that.
    pub fn is_taken(&self) -> bool {
        let starts_again = matches!(self.owed, Some(Act::StartAgain { .. }));
        starts_again & (self.standing.lost == Some(Lost::OwnSeat))
    }

    pub fn is_in_its_group(&self) -> bool {
        self.standing.joined
    }
}

fn numbers(secrets: &Secrets, most: u32) -> BTreeSet<u32> {
    let numbers = secrets.iter().map(|(n, _)| *n);
    numbers.filter(|n| *n <= most).collect()
}

/// The secrets this mailbox has had, out of every keyring this device opens: up to the key that
/// stands, and of that number its own alone. Any other was posted and never named: whoever left
/// before it was may hold it, so no key is ever made of it.
fn had<'a>(mailbox: &Mailbox, rings: impl IntoIterator<Item = &'a Secrets>) -> Secrets {
    let Some(key) = &mailbox.key else {
        return Secrets::new();
    };
    let mut had: Secrets = rings.into_iter().flatten().copied().collect();
    had.retain(|(n, secret)| {
        let is_earlier = *n < key.n;
        is_earlier || (*n == key.n && mail::sealing::public_of(*secret) == key.public)
    });
    had
}

fn opens(secrets: &Secrets, key: &MailboxKey) -> bool {
    let mut of_it = secrets.iter().filter(|(n, _)| *n == key.n);
    of_it.any(|(_, secret)| mail::sealing::public_of(*secret) == key.public)
}

/// The next thing owed, for a device of `me` in the group: the same for every device that reads the
/// same, so the first to do it does it for all.
fn next(
    me: u64,
    mailbox: &Mailbox,
    group: Option<&Group>,
    standing: Standing,
    carried: &[Carried],
) -> Option<Act> {
    if !standing.within {
        return None;
    }
    let Some(group) = group else {
        return Some(Act::Seal);
    };
    let at = (generation_of(&group.group_id), group.epoch);
    if !standing.may_commit {
        return None;
    }
    if standing.lost.is_some() {
        return Some(Act::StartAgain { at });
    }
    if !standing.joined {
        return None;
    }
    if standing.owed {
        return Some(Act::Commit { at });
    }
    let known = had(mailbox, carried.iter().map(|ring| &ring.secrets));
    let mine_now = |ring: &&Carried| (ring.by == me) & ((ring.generation, ring.epoch) == at);
    match (mailbox.taking, &mailbox.key) {
        (Taking::Mail, Some(key)) => {
            let came_after = |leaf: &conversations_contract::Leaf| {
                let reads_from = leaf.added + 1;
                reads_from > key.epoch
            };
            let started_again = at.0 != key.generation;
            let somebody_came = started_again || group.leaves.iter().flatten().any(came_after);
            let standing_ring = carried.iter().find(|ring| ring.post == key.post);
            let all = numbers(&known, key.n);
            let lacks = standing_ring.is_some_and(|ring| numbers(&ring.secrets, key.n) != all);
            let is_owed = opens(&known, key) && (somebody_came || lacks);
            if !is_owed {
                return None;
            }
            let handed =
                |ring: &&Carried| opens(&ring.secrets, key) && numbers(&ring.secrets, key.n) == all;
            let posted = carried.iter().filter(mine_now).find(handed);
            Some(match posted {
                Some(ring) => Act::Name {
                    post: ring.post,
                    public: key.public.clone(),
                },
                None => Act::HandOn { at },
            })
        }
        (_, key) => {
            let n = key.as_ref().map_or(1, |key| key.n + 1);
            let made = |ring: &Carried| {
                let mut of_it = ring.secrets.iter().filter(|(made, _)| *made == n);
                of_it.next().map(|(_, secret)| (ring.post, *secret))
            };
            let posted = carried.iter().filter(mine_now).find_map(made);
            Some(match posted {
                Some((post, secret)) => Act::Name {
                    post,
                    public: mail::sealing::public_of(secret),
                },
                None => Act::Make { n, at },
            })
        }
    }
}

/// A message sealed in a mailbox's conversation: who posted it, and the group's generation and
/// epoch it is sealed to.
struct SealedPost {
    seq: u64,
    by: u64,
    generation: u64,
    epoch: u64,
}

async fn posts<H: Device>(host: &H, mailbox: MailboxId) -> Result<Vec<SealedPost>, Error> {
    let mut posts = Vec::new();
    let mut after = 0;
    loop {
        let asked = conversations_contract::ask::MlsSealed {
            resource: email_contract::resource(email_contract::PROGRAM, mailbox),
            after,
            limit: ROWS,
        };
        let rows = host.query(asked).await?;
        let goes_on = rows.len() == ROWS as usize;
        after = rows.last().map_or(after, |row| row.seq);
        posts.extend(rows.into_iter().filter_map(|row| {
            let Principal::Account(by) = row.author else {
                return None;
            };
            let sealed_to = mls_check::application(&row.message).ok()?;
            Some(SealedPost {
                seq: row.seq,
                by,
                generation: generation_of(&sealed_to.group_id),
                epoch: sealed_to.epoch,
            })
        }));
        if !goes_on {
            return Ok(posts);
        }
    }
}

async fn carried<S: Holder>(
    host: &S::Host,
    held: &Held<S>,
    mailbox: MailboxId,
) -> Result<Vec<Carried>, Error> {
    let posts = posts(host, mailbox).await?;
    let seqs: Vec<u64> = posts.iter().map(|post| post.seq).collect();
    let place = place(mailbox);
    let mut opened =
        conversations_sealed::open_posts::<Mailboxes<S>>(host, held, &place, &seqs).await?;
    let read = posts.into_iter().filter_map(|post| {
        let Some(Opened::Said(said)) = opened.remove(&post.seq) else {
            return None;
        };
        let ring = Keyring::of_blocks(&said.blocks).filter(|ring| ring.mailbox == mailbox)?;
        Some(Carried {
            post: post.seq,
            by: post.by,
            generation: post.generation,
            epoch: post.epoch,
            secrets: ring.secrets,
        })
    });
    Ok(read.collect())
}

/// The secrets a mailbox's mail opens with as this device kept them, where it opened the message that
/// brought the key that stands: read here alone, with nothing asked of the network.
pub async fn kept<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    mailbox: &Mailbox,
) -> Result<Secrets, Error> {
    let Some(key) = &mailbox.key else {
        return Ok(Secrets::new());
    };
    let held = ready(host, slot, me).await?;
    let at = place(mailbox.id);
    let mut posts =
        conversations_sealed::kept_posts::<Mailboxes<S>>(host, &held, &at, &[key.post]).await?;
    let said = posts.remove(&key.post);
    let ring = said.and_then(|said| Keyring::of_blocks(&said.blocks));
    let ring = ring.filter(|ring| ring.mailbox == mailbox.id);
    Ok(had(mailbox, ring.iter().map(|ring| &ring.secrets)))
}

pub async fn read<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    mailbox: MailboxId,
) -> Result<Stands, Error> {
    let asked = email_contract::ask::Mailbox { mailbox };
    let row = host.query(asked).await?.and_then(|row| row.read());
    let Some(row) = row.filter(|row| row.readers.contains(&me)) else {
        return Ok(Stands::default());
    };
    let held = ready(host, slot, me).await?;
    let at = place(mailbox);
    let group = conversations_sealed::group::<Mailboxes<S>>(host, &at).await?;
    let readers = Readers {
        accounts: Some(row.readers.clone()),
        direct: false,
        archived: false,
    };
    let standing =
        conversations_sealed::read::<Mailboxes<S>>(host, &held, &at, group.as_ref(), &readers)
            .await?;
    let carried = match group {
        Some(_) => carried(host, &held, mailbox).await?,
        None => Vec::new(),
    };
    let secrets = had(&row, carried.iter().map(|ring| &ring.secrets));
    let owed = next(me, &row, group.as_ref(), standing, &carried);
    let opens = (row.key.as_ref()).is_some_and(|key| self::opens(&secrets, key));
    Ok(Stands {
        group,
        standing,
        secrets,
        opens,
        owed,
    })
}

async fn post<S: Holder>(host: &S::Host, held: &Held<S>, ring: Keyring) -> Result<(), Error> {
    let drawn = host.random32().await?;
    let post = Post {
        at: Address::of(email_contract::resource(
            email_contract::PROGRAM,
            ring.mailbox,
        )),
        message_id: format!("key-{}", abi::hex(&drawn[..NAMED])),
        blocks: ring.blocks(),
        in_timeline: false,
        files: Vec::new(),
    };
    let place = place(ring.mailbox);
    match conversations_sealed::post::<Mailboxes<S>>(host, held, &place, false, post).await? {
        Posted::Sent(sent) => sent.taken(),
        Posted::Unseated => Err(Error::new("wrong_state", Mailboxes::<S>::words().waits)),
    }
}

pub async fn pay<S: Mailer>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    mailbox: MailboxId,
    stands: Stands,
    act: Act,
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let at = place(mailbox);
    let mut secrets = stands.secrets;
    match act {
        Act::Seal => conversations_sealed::seal_room::<Mailboxes<S>>(host, &held, &at).await,
        Act::StartAgain { .. } => match stands.group {
            Some(ended) => {
                conversations_sealed::restart::<Mailboxes<S>>(host, &held, &at, &ended).await
            }
            None => Ok(()),
        },
        Act::Commit { .. } => {
            let committed = conversations_sealed::commit::<Mailboxes<S>>(host, &held, &at).await;
            committed.map(|_| ())
        }
        Act::Make { n, .. } => {
            secrets.insert((n, host.random32().await?));
            post(host, &held, Keyring { mailbox, secrets }).await
        }
        Act::HandOn { .. } => post(host, &held, Keyring { mailbox, secrets }).await,
        Act::Name { post, public } => {
            let op = Op::SetKey {
                mailbox,
                public,
                post,
            };
            S::tell(host, op).await
        }
    }
}

/// Lends this device the keys mailboxes take mail under, `all` of those `me` reads, and takes back every other it
/// was lent. With them a new mail's notice (`Noted`) says who wrote while no client runs.
pub async fn lend<S: Holder>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    all: Vec<(MailboxId, (u32, [u8; mail::sealing::KEY]))>,
) -> Result<(), Error> {
    let held = ready(host, slot, me).await?;
    let rings = all.into_iter().map(|(mailbox, key)| Keyring {
        mailbox,
        secrets: Secrets::from([key]),
    });
    let rings: Vec<Keyring> = rings.collect();
    let keys = (!rings.is_empty()).then(|| abi::encode(&rings));
    let lent = held.keys(host).lend_keys(keys).await;
    lent.or_else(|refused| match mls_keys::is_unknown(&refused) {
        true => Ok(()),
        false => Err(refused),
    })
}

pub async fn settled<S: Mailer>(
    host: &S::Host,
    slot: &Slot<S>,
    me: u64,
    mailbox: MailboxId,
    pressed: bool,
) -> Result<Stands, Error> {
    let mut paid = None;
    loop {
        let stands = read(host, slot, me, mailbox).await?;
        let is_new = |act: &&Act| paid.as_ref() != Some(*act);
        let Some(act) = stands.due(pressed).filter(is_new).cloned() else {
            let held = ready(host, slot, me).await?;
            conversations_sealed::send_archives::<Mailboxes<S>>(host, &held).await;
            return Ok(stands);
        };
        if let Err(refusal) = pay(host, slot, me, mailbox, stands, act.clone()).await {
            host.log(&format!(
                "mailbox {mailbox}'s key was not kept: {}",
                refusal.message
            ));
        }
        paid = Some(act);
    }
}

#[cfg(test)]
#[path = "tests/keys.rs"]
mod tests;
