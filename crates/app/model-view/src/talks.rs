//! One round of a talk nobody on the network reads (`model_contract::talk`), as an app of the person's tells
//! it: the words that stand encrypted in what the round asks are opened by the program they were said in,
//! brought to the computer that answers, and what comes back is encrypted there again for that computer to
//! land. Every app of theirs that is open does the same, and the round needs one of them: whichever is
//! first is answered, the others hear it too, and any of them may have it landed. One that lacks a key
//! which is on its way here tells nothing until it came, and one that never can tell the round ends it.
//! While the computer is away the round waits for it.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::BlobId;
use encryption_role::device::Error as Shut;
use encryption_role::{Resource, Sealed, comes, decrypt, encrypt, in_thing};
use futures::StreamExt as _;
use futures::future::{FutureExt as _, try_join_all};
use model_contract::feed::Hearing;
use model_contract::sign_in::{SEALING, to_node};
use model_contract::talk::{self, Answered, Asks, Landed, OwnRound, Signed, Talk, Text, Told};
use sealed_words::feed::{self, Begun, Frames, Key, Said};
use sealed_words::{Check, Part, parts};
use view::host::{self, unanswered};
use view::prelude::*;
use view::{AskAgain, as_is};

const UNREAD: &str = "unread_talk";
const AWAY: &str = "computer_away";

/// What this app opened of each talk, by the check that stands beside it, as the talk's last round asked it:
/// the next one asks most of it again.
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

/// How the feed of an attempt ended for this app.
#[derive(Debug)]
enum Ended {
    Whole(Answered),
    /// It said nothing: the attempt is over.
    Unsaid,
    /// Short of the answer, which was not to what this app told now, so telling it may bring one.
    Another,
    /// The computer broke off: short of the answer to what this app told, or before it began one.
    Short,
}

/// What is heard of a feed since its stream opened.
#[derive(Default)]
struct Feed {
    frames: Frames,
    begun: Option<Begun>,
    hearing: Option<feed::Hearing>,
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

fn read<T: borsh::BorshDeserialize>(bytes: &[u8]) -> Result<T, Shut> {
    borsh::from_slice(bytes)
        .map_err(|_| unread(as_is!("what the computer said does not read here")))
}

/// Whether the same may go through once a node answers or the next block is here: nobody answered, the
/// thing's next key is still to be made, or the way to the computer broke, whose round the chain gives to
/// another once it is gone.
fn may_pass(why: &Shut) -> bool {
    match why {
        Shut::NoKey | Shut::KeyBehind => true,
        Shut::Failed(why) => unanswered(why) | (why.code == refusal::LANE_BROKEN),
        Shut::NotAllowed | Shut::Damaged | Shut::AppTooOld => false,
    }
}

/// Why the lane to the computer was refused.
fn refused(why: Error) -> Shut {
    Shut::Failed(match host::is_away(&why) {
        true => Error::new(AWAY, why.message),
        false => why,
    })
}

fn is_away(why: &Shut) -> bool {
    matches!(why, Shut::Failed(why) if why.code == AWAY)
}

impl Telling {
    /// Tells the round's words until its answer stands on chain, or ends the round where this app never
    /// can: nobody would hear of it otherwise. Whoever holds this lets go of it once the chain names the
    /// attempt no more.
    pub(crate) async fn tells(self) -> Result<(), Shut> {
        let told = self.until(async || self.told().await).await;
        if told.is_err() {
            self.breaks_off().await?;
        }
        told
    }

    async fn breaks_off(&self) -> Result<(), Shut> {
        let broke = async || {
            let said = self.said(Talk::Broke { at: self.at });
            said.await.map(|_| Some(()))
        };
        self.until(broke).await
    }

    /// Does `act` until it comes to something, and again where what it met may pass. No clock asks again.
    async fn until<T>(&self, act: impl AsyncFn() -> Result<Option<T>, Shut>) -> Result<T, Shut> {
        let mut again = None;
        loop {
            let why = match act().await {
                Ok(Some(done)) => return Ok(done),
                Ok(None) => continue,
                Err(why) => why,
            };
            let again = again.get_or_insert_with(|| AskAgain::new(self.host.clone()));
            let is_due = match is_away(&why) {
                true => self.is_back(again).await,
                false => may_pass(&why) && again.due().await,
            };
            if !is_due {
                return Err(why);
            }
        }
    }

    /// Waits until the computer can be reached again: a person's own may be off for days, and no other
    /// answers in its place. It is asked for the attempt's feed and not brought the whole talk each time.
    async fn is_back(&self, again: &mut AskAgain) -> bool {
        while again.due().await {
            let lane = model_contract::feed::lane(&self.program);
            let heard = self.follow(lane, encode(&self.at)).next().await;
            if !matches!(heard, Some(Err(why)) if host::is_away(&why)) {
                return true;
            }
        }
        false
    }

    /// None where the words are to be told again.
    async fn told(&self) -> Result<Option<()>, Shut> {
        let key = self.random().await?;
        let item = talk::feed_item(&self.round.own);
        let told = Told {
            key,
            for_devices: self.encrypted(&item, key.to_vec()).await?,
            texts: self.texts().await?,
        };
        match self.heard(told).await? {
            Ended::Whole(answered) => self.lands(answered).await.map(Some),
            Ended::Unsaid => Ok(Some(())),
            Ended::Another => Ok(None),
            Ended::Short => self.breaks_off().await.map(Some),
        }
    }

    async fn random(&self) -> Result<Key, Shut> {
        let drawn = self.host.ask::<HostRandom>(32).await?;
        drawn
            .try_into()
            .map_err(|_| unread(as_is!("the host drew no key")))
    }

    async fn encrypted(&self, item: &str, bytes: Vec<u8>) -> Result<Sealed, Shut> {
        encrypt(&self.host, in_thing(&self.round.own.of, item), bytes).await
    }

    async fn asks(&self) -> Result<String, Shut> {
        let body = match &self.round.asks {
            Asks::Model(body) => body,
            Asks::LooksUp(lookup) => return Ok(lookup.input.clone()),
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

    /// The words of the round that were said to its agent, or by it. What a copied part of another talk
    /// holds is no part of what is told.
    async fn texts(&self) -> Result<Vec<Text>, Shut> {
        let own = &self.round.own;
        let asked = parts(&self.asks().await?).into_iter();
        let asked = asked.filter(|part| own.is_told(&part.item));
        let asked: BTreeMap<Check, Part> = asked.map(|part| (part.check, part)).collect();
        let mut texts = self
            .opened
            .borrow()
            .get(&own.of)
            .cloned()
            .unwrap_or_default();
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
        Ok(texts.into_values().collect())
    }

    /// The texts of `asked`, once each opens here. One whose key the person's devices went on without is
    /// left out, and the agent reads there that it could not be decrypted.
    async fn decrypted(&self, asked: Vec<&Part>) -> Result<Vec<(Check, Text)>, Shut> {
        let sealed = asked.iter().filter_map(|part| part.sealed.as_ref());
        let versions: BTreeSet<u32> = sealed.map(|sealed| sealed.version).collect();
        let key_comes = |version| comes(&self.host, self.round.own.of.clone(), version);
        let keys: BTreeMap<u32, _> = versions
            .into_iter()
            .map(|version| (version, key_comes(version).shared()))
            .collect();
        let opened = asked.iter().filter_map(|part| {
            let sealed = part.sealed.clone()?;
            let key = keys.get(&sealed.version)?.clone();
            let item = part.item.clone();
            Some(async move {
                let bytes = self.opened(&item, sealed, key).await?;
                Ok::<_, Shut>(bytes.map(|bytes| (part.check, Text { item, bytes })))
            })
        });
        Ok(try_join_all(opened).await?.into_iter().flatten().collect())
    }

    /// What `sealed` says by the name `item`, once its `key` came here. None where that never comes, or
    /// where it is not the text it is said to be.
    async fn opened(
        &self,
        item: &str,
        sealed: Sealed,
        key: impl Future<Output = Result<bool, Shut>>,
    ) -> Result<Option<Vec<u8>>, Shut> {
        let named = in_thing(&self.round.own.of, item);
        let opens = || decrypt(&self.host, named.clone(), sealed.clone());
        let mut opened = opens().await;
        if opened == Err(Shut::NoKey) {
            if !key.await? {
                return Ok(None);
            }
            opened = opens().await;
        }
        match opened {
            Err(Shut::Damaged) => Ok(None),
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

    fn asks_it(
        &self,
        talk: &Talk,
    ) -> impl futures::Stream<Item = Result<LaneHeard, Error>> + Unpin {
        self.follow(talk::lane(&self.program), encode(talk))
    }

    async fn brings(&self, told: &Told) -> Result<Talk, Shut> {
        let drawn = self.host.ask::<HostRandom>(SEALING as u32).await?;
        let sealed = to_node(&self.program, &self.node, encode(told), &drawn);
        let told = sealed.map_err(|why| Shut::Failed(Error::new(UNREAD, why)))?;
        Ok(Talk::Brings { at: self.at, told })
    }

    async fn heard(&self, told: Told) -> Result<Ended, Shut> {
        let talk = self.brings(&told).await?;
        let mut said = self.asks_it(&talk);
        let mut feed = Feed::default();
        let mut opened = 0;
        while let Some(said) = said.next().await {
            match said {
                Ok(LaneHeard::Opened) => {
                    feed = Feed::default();
                    opened += 1;
                }
                Ok(LaneHeard::Bytes(bytes)) => {
                    if let Some(answered) = self.goes_on(&mut feed, &bytes, &told).await? {
                        return Ok(Ended::Whole(answered));
                    }
                }
                Ok(LaneHeard::Finished) => break,
                Err(why) if (why.code == refusal::LANE_BROKEN) & feed.begun.is_none() => {
                    return Ok(Ended::Short);
                }
                Err(why) => return Err(refused(why)),
            }
        }
        Ok(match feed.begun {
            None => Ended::Unsaid,
            Some(begun) if (begun.key == told.for_devices) & (opened == 1) => Ended::Short,
            Some(_) => Ended::Another,
        })
    }

    async fn goes_on(
        &self,
        feed: &mut Feed,
        bytes: &[u8],
        told: &Told,
    ) -> Result<Option<Answered>, Shut> {
        for frame in feed.frames.read(bytes) {
            if feed.begun.is_none() {
                let begun = Begun::read(&frame)
                    .ok_or_else(|| unread(as_is!("how the answer begins does not read here")))?;
                let key = self.key_of(&begun, told).await?;
                feed.hearing = key.map(|key| begun.hears(&key));
                feed.begun = Some(begun);
                continue;
            }
            let heard = feed.hearing.as_mut().and_then(|feed| feed.read(&frame));
            match heard {
                Some(Said::Words(_)) => {}
                Some(Said::Answer(answer)) => return read(&answer).map(Some),
                None => feed.hearing = None,
            }
        }
        Ok(None)
    }

    /// The key of a feed, which another app of the person's told where it is not this one's. None where
    /// it opens to that app alone.
    async fn key_of(&self, begun: &Begun, told: &Told) -> Result<Option<Key>, Shut> {
        if begun.key == told.for_devices {
            return Ok(Some(told.key));
        }
        let sealed = begun.key.clone();
        let comes = comes(&self.host, self.round.own.of.clone(), sealed.version);
        let Some(key) = self.opened(&begun.item, sealed, comes).await? else {
            return Ok(None);
        };
        key.try_into()
            .map(Some)
            .map_err(|_| unread(as_is!("the key of the answer does not read here")))
    }

    /// What the computer says to `talk`, whole.
    async fn said(&self, talk: Talk) -> Result<Vec<u8>, Shut> {
        let mut heard = self.asks_it(&talk);
        let mut whole = Vec::new();
        while let Some(said) = heard.next().await {
            match said.map_err(refused)? {
                LaneHeard::Opened => whole.clear(),
                LaneHeard::Bytes(bytes) => whole.extend(bytes),
                LaneHeard::Finished => break,
            }
        }
        Ok(whole)
    }

    async fn landed(&self, signed: &Signed, texts: &[Text]) -> Result<Option<()>, Shut> {
        let sealed = texts
            .iter()
            .map(|text| self.encrypted(&text.item, text.bytes.clone()));
        let lands = Talk::Lands {
            at: self.at,
            signed: signed.clone(),
            sealed: try_join_all(sealed).await?,
        };
        let said = self.said(lands).await?;
        if said.is_empty() {
            return Ok(Some(()));
        }
        match read(&said)? {
            Landed::Over => Ok(Some(())),
            Landed::KeyBehind => Err(Shut::KeyBehind),
            Landed::Refused(why) => Err(unread(&why)),
        }
    }

    /// Has the answer landed, encrypted anew for as long as the thing's key goes on under it. The model is
    /// not asked again.
    async fn lands(&self, Answered { signed, texts }: Answered) -> Result<(), Shut> {
        self.until(async || self.landed(&signed, &texts).await)
            .await?;
        let texts = texts
            .into_iter()
            .filter_map(|text| Some((text.check()?, text)));
        let mut opened = self.opened.borrow_mut();
        opened
            .entry(self.round.own.of.clone())
            .or_default()
            .extend(texts);
        Ok(())
    }
}
