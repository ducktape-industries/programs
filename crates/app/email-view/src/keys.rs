//! One mailbox's key on this device: every secret of it this device opens, and the one thing its
//! readers' devices still owe the mailbox (its group sealed or committed, its next key made or
//! handed on), told from what the network holds and done by whichever device comes first.
use std::collections::BTreeSet;

use conversations_contract::{Address, Group, Principal, generation_of};
use conversations_sealed::{Opened, Post, Posted, Standing};
use email_contract::{Keyring, Mailbox, MailboxId, MailboxKey, Op, Taking};
use mls_view::ready;
use view::methods::HostRandom;
use view::prelude::*;

use crate::member::{Held, Mailboxes, Slot, place};
use crate::send;

pub(crate) type Secrets = BTreeSet<(u32, [u8; mail::sealing::KEY])>;

const ROWS: u32 = 200;
const NAMED: u32 = 16;

/// A message of the mailbox's conversation that this device opened, and the keyring in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Carried {
    pub(crate) post: u64,
    pub(crate) by: u64,
    pub(crate) generation: u64,
    pub(crate) epoch: u64,
    pub(crate) secrets: Secrets,
}

/// What a mailbox is owed, `at` the generation and epoch of its group it was told from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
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

/// What the network holds of a mailbox, as this device reads it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stands {
    group: Option<Group>,
    standing: Standing,
    pub(crate) secrets: Secrets,
    pub(crate) opens: bool,
    act: Option<Act>,
}

fn numbers(secrets: &Secrets, most: u32) -> BTreeSet<u32> {
    let numbers = secrets.iter().map(|(n, _)| *n);
    numbers.filter(|n| *n <= most).collect()
}

/// The secrets this mailbox has had, out of every keyring this device opens: up to the key that
/// stands, and of that number its own alone. Any other was posted and never named: whoever left
/// before it was may hold it, so no key is ever made of it.
fn had(mailbox: &Mailbox, carried: &[Carried]) -> Secrets {
    let Some(key) = &mailbox.key else {
        return Secrets::new();
    };
    let rings = carried.iter().flat_map(|ring| ring.secrets.iter().copied());
    let mut had: Secrets = rings.collect();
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
    if standing.lost {
        return Some(Act::StartAgain { at });
    }
    if !standing.joined {
        return None;
    }
    if standing.owed {
        return Some(Act::Commit { at });
    }
    let known = had(mailbox, carried);
    let mine_now = |ring: &&Carried| (ring.by == me) & ((ring.generation, ring.epoch) == at);
    match (mailbox.taking, &mailbox.key) {
        (Taking::Mail, Some(key)) => {
            let came_after = |leaf: &conversations_contract::Leaf| leaf.added > key.epoch;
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

async fn posts(host: &Host, mailbox: MailboxId) -> Result<Vec<SealedPost>, Error> {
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

async fn carried(host: &Host, held: &Held, mailbox: MailboxId) -> Result<Vec<Carried>, Error> {
    let posts = posts(host, mailbox).await?;
    let seqs: Vec<u64> = posts.iter().map(|post| post.seq).collect();
    let place = place(mailbox);
    let mut opened =
        conversations_sealed::open_posts::<Mailboxes>(host, held, &place, &seqs).await?;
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

async fn read(host: Host, slot: Slot, me: u64, mailbox: MailboxId) -> Result<Stands, Error> {
    let asked = email_contract::ask::Mailbox { mailbox };
    let row = host.query(asked).await?.and_then(|row| row.read());
    let Some(row) = row.filter(|row| row.readers.contains(&me)) else {
        return Ok(Stands {
            group: None,
            standing: Standing::default(),
            secrets: Secrets::new(),
            opens: false,
            act: None,
        });
    };
    let held = ready(&host, &slot, me).await?;
    let at = place(mailbox);
    let group = conversations_sealed::group::<Mailboxes>(&host, &at).await?;
    let readers = conversations_sealed::Readers {
        accounts: Some(row.readers.clone()),
        direct: false,
        archived: false,
    };
    let standing =
        conversations_sealed::read::<Mailboxes>(&host, &held, &at, group.as_ref(), &readers)
            .await?;
    let carried = match group {
        Some(_) => carried(&host, &held, mailbox).await?,
        None => Vec::new(),
    };
    let secrets = had(&row, &carried);
    let act = next(me, &row, group.as_ref(), standing, &carried);
    let opens = (row.key.as_ref()).is_some_and(|key| self::opens(&secrets, key));
    Ok(Stands {
        group,
        standing,
        secrets,
        opens,
        act,
    })
}

async fn post(host: &Host, held: &Held, ring: Keyring) -> Result<(), Error> {
    let drawn = host.ask::<HostRandom>(NAMED).await?;
    let post = Post {
        at: Address::of(email_contract::resource(
            email_contract::PROGRAM,
            ring.mailbox,
        )),
        message_id: format!("key-{}", abi::hex(&drawn)),
        blocks: ring.blocks(),
        in_timeline: false,
        files: Vec::new(),
    };
    let place = place(ring.mailbox);
    match conversations_sealed::post::<Mailboxes>(host, held, &place, false, post).await? {
        Posted::Sent(sent) => sent.taken(),
        Posted::Unseated => Err(Error::new(
            "wrong_state",
            say!(this_device_waits_for_another),
        )),
    }
}

async fn done(
    host: Host,
    slot: Slot,
    me: u64,
    mailbox: MailboxId,
    stands: Stands,
    act: Act,
) -> Result<(), Error> {
    let held = ready(&host, &slot, me).await?;
    let at = place(mailbox);
    let mut secrets = stands.secrets;
    match act {
        Act::Seal => conversations_sealed::seal_room::<Mailboxes>(&host, &held, &at).await,
        Act::StartAgain { .. } => match stands.group {
            Some(ended) => {
                conversations_sealed::restart::<Mailboxes>(&host, &held, &at, &ended).await
            }
            None => Ok(()),
        },
        Act::Commit { .. } => {
            let committed = conversations_sealed::commit::<Mailboxes>(&host, &held, &at).await;
            committed.map(|_| ())
        }
        Act::Make { n, .. } => {
            let drawn = host.ask::<HostRandom>(mail::sealing::KEY as u32).await?;
            let made = <[u8; mail::sealing::KEY]>::try_from(drawn.as_slice())
                .map_err(|_| Error::new("host_fault", say!(this_device_gave_too_few)))?;
            secrets.insert((n, made));
            post(&host, &held, Keyring { mailbox, secrets }).await
        }
        Act::HandOn { .. } => post(&host, &held, Keyring { mailbox, secrets }).await,
        Act::Name { post, public } => {
            let op = Op::SetKey {
                mailbox,
                public,
                post,
            };
            send::unasked(&host, op).await
        }
    }
}

/// Keeps one mailbox's key: what it owes is done once, and again only where the network moved on.
pub(crate) struct Keeper {
    mailbox: MailboxId,
    me: u64,
    slot: Slot,
    pub(crate) stands: Option<Stands>,
    pub(crate) unread: Option<Error>,
    pub(crate) refused: Option<Error>,
    did: Option<Act>,
    doing: bool,
    following: Option<Task<()>>,
}

impl Keeper {
    pub(crate) fn of(mailbox: MailboxId, me: u64, slot: Slot, cx: &mut Context<Self>) -> Self {
        let mut keeper = Self {
            mailbox,
            me,
            slot,
            stands: None,
            unread: None,
            refused: None,
            did: None,
            doing: false,
            following: None,
        };
        keeper.follow(cx);
        keeper
    }

    /// Reads it from the start: this device entered its account, or its person asks again. What it read
    /// before that opened nothing says nothing of now.
    pub(crate) fn follow(&mut self, cx: &mut Context<Self>) {
        self.stands = self.stands.take().filter(|stands| stands.opens);
        self.did = self.did.take().filter(|_| self.doing);
        self.refused = None;
        let (slot, me, mailbox) = (self.slot.clone(), self.me, self.mailbox);
        self.following = Some(cx.keep(
            move |_, reading| read(reading.host(), slot.clone(), me, mailbox),
            |keeper, read, cx| keeper.heard(read, cx),
        ));
        cx.notify();
    }

    fn heard(&mut self, read: Result<Stands, Error>, cx: &mut Context<Self>) {
        match read {
            Ok(stands) => {
                self.stands = Some(stands);
                self.unread = None;
            }
            Err(refusal) => {
                cx.host()
                    .log(format!("a mailbox's key did not read: {refusal}"));
                self.unread = Some(refusal);
            }
        }
        self.go_on(cx);
        cx.notify();
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        let Some(stands) = &self.stands else {
            return;
        };
        let is_new = |act: &&Act| self.did.as_ref() != Some(*act);
        let act = stands.act.as_ref().filter(is_new).cloned();
        let (Some(act), false) = (act, self.doing) else {
            return;
        };
        self.doing = true;
        self.did = Some(act.clone());
        self.refused = None;
        let (slot, me, mailbox) = (self.slot.clone(), self.me, self.mailbox);
        let work = done(cx.host(), slot, me, mailbox, stands.clone(), act);
        cx.land(work, |keeper, done, cx| {
            keeper.doing = false;
            if let Err(refusal) = done {
                cx.host()
                    .log(format!("a mailbox's key was not kept: {refusal}"));
                keeper.refused = Some(refusal);
            }
            keeper.go_on(cx);
            cx.notify();
        })
        .detach();
    }

    /// Whether something is being done for the mailbox's key now.
    pub(crate) fn is_at_it(&self) -> bool {
        self.doing
    }
}

#[cfg(test)]
#[path = "tests/keys.rs"]
mod tests;
