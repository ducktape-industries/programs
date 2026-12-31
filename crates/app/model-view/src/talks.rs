//! The words of a round in a talk nobody on the network reads (`model_contract::talk`), as an app of the
//! person's tells them: what stands encrypted in what the round asks is opened by the program it was said
//! in, and brought to the computer that answers, which answers this round and the talk's later ones by it.
//! What the person says while a round is under way is brought at once as well, for the next. Every app of
//! theirs that is open does the same, and one of them is enough: whoever comes first is taken.
//! One that lacks a key which another of theirs has tells nothing until it came, and one that never can tell
//! the round ends it. While the computer is away the round waits for it.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::BlobId;
use encryption_role::device::Error as Shut;
use encryption_role::{Resource, Sealed, decrypt, encrypt, in_thing};
use futures::StreamExt as _;
use futures::future::{FutureExt as _, try_join_all};
use model_contract::feed::Hearing;
use model_contract::sign_in::{SEALING, to_node};
use model_contract::talk::{self, Asks, Check, OwnRound, Talk, Text, Told};
use sealed_words::{Part, parts};
use view::host::unanswered;
use view::prelude::*;
use view::{AskAgain, as_is};

const UNREAD: &str = "unread_talk";
const AWAY: &str = "computer_away";
/// What a text of no words is encrypted as, to see that the conversation's key is here.
const IS_THE_KEY_HERE: &str = "is-the-key-here";

/// What this app opened of each talk, by the check that stands beside it, as the talk's last round asked it:
/// the next one that is told asks most of it again.
pub(crate) type Opened = Rc<RefCell<BTreeMap<Resource, BTreeMap<Check, Text>>>>;

/// One attempt at a round, by the name model runs as.
pub(crate) struct Telling {
    pub(crate) host: Host,
    pub(crate) program: String,
    pub(crate) round: OwnRound,
    pub(crate) node: Vec<u8>,
    pub(crate) at: Hearing,
    pub(crate) opened: Opened,
}

fn held_as(part: &BlobId) -> String {
    match part {
        BlobId::Sha256(digest) => format!("sha256:{}", abi::hex(digest)),
        BlobId::Sha1(digest) => format!("sha1:{}", abi::hex(digest)),
    }
}

fn unread(why: &str) -> Shut {
    Shut::Failed(Error::new(UNREAD, why))
}

/// Whether the same may go through once a node answers or the next block is here: nobody answered, or the
/// way to the computer broke, whose round the chain gives to another once it is gone.
fn may_pass(why: &Shut) -> bool {
    match why {
        Shut::NoKey | Shut::KeyBehind => true,
        Shut::Failed(why) => unanswered(why) | (why.code == refusal::LANE_BROKEN),
        Shut::NotAllowed | Shut::Damaged | Shut::AppTooOld => false,
    }
}

/// Whether the computer can't be reached now: it is off, or its halo starts.
fn is_refused_as_away(why: &Error) -> bool {
    why.code == abi::reason::WRONG_STATE
}

/// Why the lane to the computer was refused.
fn refused(why: Error) -> Shut {
    Shut::Failed(match is_refused_as_away(&why) {
        true => Error::new(AWAY, why.message),
        false => why,
    })
}

fn is_away(why: &Shut) -> bool {
    matches!(why, Shut::Failed(why) if why.code == AWAY)
}

impl Telling {
    /// Which words of the attempt these are: its own, or up to how many of those said since.
    pub(crate) fn upto(round: &OwnRound) -> Option<u64> {
        match round.asks {
            Asks::Said { upto, .. } => Some(upto),
            Asks::Model(_) | Asks::LooksUp(_) => None,
        }
    }

    /// Tells the round's words, or ends the round where this app never can: nobody would hear of it
    /// otherwise. What was said since is left to the next round there. Whoever holds this lets go of it once
    /// the chain says that the round is told, or over.
    pub(crate) async fn tells(self) -> Result<(), Shut> {
        let brought = self.until(async || self.brings().await).await;
        if brought.is_err() & Telling::upto(&self.round).is_none() {
            let cannot = async || self.says(Talk::CannotTell { at: self.at }).await;
            self.until(cannot).await?;
        }
        brought
    }

    /// Does `act` at each block, as long as nobody lets go of this, or until what it met can't pass. No
    /// clock asks again.
    async fn until(&self, act: impl AsyncFn() -> Result<(), Shut>) -> Result<(), Shut> {
        let mut again = AskAgain::new(self.host.clone());
        loop {
            let done = act().await;
            let goes_on = match &done {
                Err(why) if is_away(why) => self.is_back(&mut again).await,
                Err(why) if !may_pass(why) => false,
                Ok(()) | Err(_) => again.due().await,
            };
            if !goes_on {
                return done;
            }
        }
    }

    /// Waits until the computer can be reached again: a person's own may be off for days, and no other
    /// answers in its place. It is asked for the attempt's feed and not brought the whole talk each time.
    async fn is_back(&self, again: &mut AskAgain) -> bool {
        while again.due().await {
            let lane = model_contract::feed::lane(&self.program);
            let heard = self.follow(lane, encode(&self.at)).next().await;
            if !matches!(heard, Some(Err(why)) if is_refused_as_away(&why)) {
                return true;
            }
        }
        false
    }

    async fn brings(&self) -> Result<(), Shut> {
        let told = encode(&self.told().await?);
        let drawn = self.host.ask::<HostRandom>(SEALING as u32).await?;
        let told = to_node(&self.program, &self.node, told, &drawn);
        let told = told.map_err(|why| Shut::Failed(Error::new(UNREAD, why)))?;
        let brings = Talk::Brings {
            at: self.at,
            told,
            upto: Telling::upto(&self.round),
        };
        self.says(brings).await
    }

    async fn asks(&self) -> Result<String, Shut> {
        let body = match &self.round.asks {
            Asks::Model(body) => body,
            Asks::LooksUp(lookup) => return Ok(lookup.input.clone()),
            Asks::Said { words, .. } => return Ok(words.concat()),
        };
        let read = body
            .iter()
            .map(|part| self.host.ask::<BlobGet>(held_as(part)));
        let mut bytes = Vec::new();
        for part in try_join_all(read).await? {
            bytes.extend(part.ok_or_else(|| unread(as_is!("the request is not held here")))?);
        }
        String::from_utf8(bytes).map_err(|_| unread(as_is!("the request does not read here")))
    }

    /// The words of the round that its agent and the person said. What somebody else said and a copied
    /// part holds is no part of what is told, and what either of the two said in another talk is gone here.
    async fn told(&self) -> Result<Told, Shut> {
        let own = &self.round.own;
        let asked = parts(&self.asks().await?).into_iter();
        let asked = asked.filter(|part| own.is_told(&part.item));
        let asked: BTreeMap<Check, Part> = asked.map(|part| (part.check, part)).collect();
        let before = self.opened.borrow().get(&own.of).cloned();
        let mut texts = before.unwrap_or_default();
        let lacking = asked
            .values()
            .filter(|part| !texts.contains_key(&part.check));
        let opened = self.decrypted(lacking.collect()).await?;
        texts.extend(opened);
        if matches!(self.round.asks, Asks::Model(_)) {
            texts.retain(|check, _| asked.contains_key(check));
            self.opened
                .borrow_mut()
                .insert(own.of.clone(), texts.clone());
        }
        texts.retain(|check, _| asked.contains_key(check));
        let gone = asked.into_keys().filter(|check| !texts.contains_key(check));
        Ok(Told {
            gone: gone.collect(),
            texts: texts.into_values().collect(),
        })
    }

    /// The texts of `asked` that open here. One that opens with none of the keys this device was handed is
    /// left out, and the agent reads there that it could not be decrypted.
    async fn decrypted(&self, asked: Vec<&Part>) -> Result<Vec<(Check, Text)>, Shut> {
        let has_the_keys = self.has_the_keys().shared();
        let opened = asked.iter().filter_map(|part| {
            let (sealed, has_the_keys) = (part.sealed.clone()?, has_the_keys.clone());
            let item = part.item.clone();
            Some(async move {
                let bytes = self.opened(&item, sealed, has_the_keys).await?;
                Ok::<_, Shut>(bytes.map(|bytes| (part.check, Text { item, bytes })))
            })
        });
        Ok(try_join_all(opened).await?.into_iter().flatten().collect())
    }

    /// Waits for nothing: refused with `NoKey` while the conversation's newest key is not here. The device that
    /// hands it on hands on every older one it has, so what does not open after this waits for one that is lost
    /// or off, and no answer waits for that.
    async fn has_the_keys(&self) -> Result<(), Shut> {
        let named = in_thing(&self.round.own.of, IS_THE_KEY_HERE);
        let sealed = encrypt(&self.host, named.clone(), Vec::new()).await?;
        decrypt(&self.host, named, sealed).await.map(drop)
    }

    /// What `sealed` says by the name `item`. None where it opens with none of the keys this device was handed,
    /// or where it is not the text it is said to be.
    async fn opened(
        &self,
        item: &str,
        sealed: Sealed,
        has_the_keys: impl Future<Output = Result<(), Shut>>,
    ) -> Result<Option<Vec<u8>>, Shut> {
        let named = in_thing(&self.round.own.of, item);
        let opens = || decrypt(&self.host, named.clone(), sealed.clone());
        let opened = match opens().await {
            Err(Shut::NoKey) => {
                has_the_keys.await?;
                opens().await
            }
            opened => opened,
        };
        match opened {
            Err(Shut::NoKey | Shut::Damaged) => Ok(None),
            opened => opened.map(Some),
        }
    }

    fn follow(
        &self,
        lane: String,
        ask: Vec<u8>,
    ) -> impl futures::Stream<Item = Result<LaneHeard, Error>> + Unpin {
        let node = self.node.clone();
        self.host
            .subscribe::<FollowLane>(LaneFollow { lane, node, ask })
    }

    /// Says `talk` to the computer, which ends the stream once it took that.
    async fn says(&self, talk: Talk) -> Result<(), Shut> {
        let mut heard = self.follow(talk::lane(&self.program), encode(&talk));
        while let Some(said) = heard.next().await {
            if matches!(said.map_err(refused)?, LaneHeard::Finished) {
                break;
            }
        }
        Ok(())
    }
}
