//! A person's encrypted conversations: which there are, what was said in one, a message sent, a file
//! that came with one, a room of several people encrypted, and what an agent keeps of one.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat_contract::{ChannelRow, PROGRAM, PageRequest, Principal, ask as chat};
use chat_sealed::{
    Awaits, Ended, Read, RoomSeal, Rooms, Route, Sent, Shown, Through, settled, shown, talk,
};
use conversations_contract::message::Attachment;
use conversations_contract::{
    Address, Block, KeptFile, MsgRow, Resource, SealedFile, Unsealed, ask, every_block,
    parse_message, typed_text,
};
use conversations_sealed::Post;
use encryption_role::device::Error as Closed;
use error::Error;
use files_contract::BlobId;
use files_sealed::{Plain, put_sealed, segments};
use futures::{StreamExt as _, TryStreamExt as _, stream};
use identity_role::{Kind, Known, Reference};
use mls_view::{Device as _, Store as _, ready};
use sealed_talk_trait::NotAnswered;
use sealed_talk_trait::act::{AskAgain, ClearNotes};

use crate::hand::{ByHand, Hand, InRooms, Source};
use crate::net::Net;
use crate::person::{Person, face_of};
use crate::stop::Stop;

pub const PAGE: u64 = 200;

/// The type a file goes with, which leaves it to whoever shows the file to tell it by its name.
const BYTES: &str = "application/octet-stream";

/// How many conversations the node is asked about at once.
const AT_ONCE: usize = 16;

/// Which messages of a conversation: the newest `limit` before `before`, of its own or a thread's.
pub struct Asked {
    pub limit: u64,
    pub before: Option<u64>,
    pub thread: Option<u64>,
}

pub struct Line {
    pub seq: u64,
    pub time: u64,
    pub who: String,
    pub said: Said,
    /// The files it brings, which only a message that opened tells.
    pub files: Vec<Attachment>,
    pub replies: u64,
}

/// A stretch of a conversation and, where it is one with an agent, why its newest message has no answer.
pub struct Heard {
    pub lines: Vec<Line>,
    pub stopped: Option<NotAnswered>,
}

/// How a conversation opens here.
enum Opens<N: Net> {
    /// By a key of its own, which only this person's devices have: one with an agent.
    ByItsKey,
    AsItsGroupStands(Box<Read<ByHand<N, InRooms>>>),
}

/// A file of this computer that goes with a message.
pub struct Attaching {
    pub name: String,
    pub plain: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Words(String),
    Unopened,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub is_sealed: bool,
}

fn resource(channel: &str) -> Resource {
    chat_contract::address_of_place(channel).resource
}

fn brought(said: &Unsealed) -> impl Iterator<Item = &Attachment> {
    every_block(&said.blocks).filter_map(|block| match block {
        Block::Attachment(file) => SealedFile::named_by(file).map(|_| file),
        _ => None,
    })
}

impl<N: Net> Person<N> {
    /// The room a person names: by its id, or a direct one by the other's account number.
    async fn conversation(&self, named: &str) -> Result<String, Stop> {
        let Ok(other) = named.parse::<u64>() else {
            return Ok(named.to_owned());
        };
        let face = face_of(&*self.hand.net, other).await?;
        match face.kind().ok_or(Stop::Newer)? {
            Kind::System(_) => Err(Stop::NotEncrypted(named.to_owned())),
            Kind::Program { .. } | Kind::Foreign { .. } | Kind::User => {
                Ok(chat_contract::direct_room(self.account, &face))
            }
        }
    }

    /// Opens the direct room with `named`'s account where the two have none yet.
    async fn begun(&self, named: &str, channel: &str) -> Result<(), Stop> {
        if self.holds(channel).await? {
            return Ok(());
        }
        let is_of_two_here = self.peer(channel).is_some();
        if is_of_two_here && !self.seals_with_its_first_message(channel).await? {
            return Err(Stop::NotEncrypted(named.to_owned()));
        }
        let counterpart = named.parse::<u64>();
        let counterpart = counterpart.map_err(|_| Stop::NoSuchConversation(named.to_owned()))?;
        self.opens_direct(counterpart, channel).await
    }

    /// Opens a direct room. Of one that stands it changes nothing, but has chat make the key that what is
    /// said there with an agent goes under, where nobody did yet.
    async fn opens_direct(&self, counterpart: u64, channel: &str) -> Result<(), Stop> {
        let names = self.names(BTreeSet::from([counterpart])).await?;
        let name = named_by(&names, counterpart);
        let op = match chat_contract::foreign_dm_peers(channel) {
            Some(_) => chat_contract::Op::CreateForeignDm { counterpart, name },
            None => chat_contract::Op::CreateDmChannel { counterpart, name },
        };
        let opened = (self.hand.net).send(chat_contract::PROGRAM, abi::encode(&op));
        opened.await.applied()?;
        Ok(())
    }

    /// This device among the account's. `writes` when the person sends something now: a device its
    /// siblings have not let in yet then starts the account's next group itself, and one that only
    /// reads waits for them.
    pub async fn enters_its_rooms(&self, writes: bool) -> Result<(), Stop> {
        let (hand, me) = (&self.hand, self.account);
        let held = ready(hand, &self.rooms, me).await?;
        self.takes_its_place(hand, &held).await?;
        match chat_sealed::enter(hand, &self.rooms, me, &hand.key, writes).await? {
            Ended::Within => {}
            Ended::Waits => hand.log(
                "this computer is not among your devices in your encrypted conversations yet. Open \
                 the app on another device of yours, or run `ducktape-sealed read` there, and what \
                 was said opens here. Where none is left, send a message from here: what is said \
                 from then on opens",
            ),
            Ended::Taken => hand.log(
                "your encrypted conversations were last opened by another app on this computer's \
                 key, as where this computer was copied or restored from a backup, so they open \
                 there alone. Send a message from here, and they open here instead",
            ),
        }
        Ok(())
    }

    async fn holds(&self, channel: &str) -> Result<bool, Stop> {
        let channel_id = channel.to_owned();
        Ok(self
            .hand
            .query(chat::Channel { channel_id })
            .await?
            .is_some())
    }

    /// An identity from before its role had this question reads none of it, and is asked its own.
    pub async fn names(&self, accounts: BTreeSet<u64>) -> Result<BTreeMap<u64, String>, Stop> {
        let accounts: Vec<u64> = accounts.into_iter().collect();
        let are = accounts.iter().copied().map(Reference::Account).collect();
        let known: Vec<Known> = match self.hand.query(identity_role::ask::Who { are }).await {
            Err(refused) if refused.code == program::code::INVALID_INPUT => {
                let asked = identity_contract::ask::Faces { accounts };
                let faces = self.hand.query(asked).await?.into_iter().flatten();
                let read = faces.filter_map(|face| face.read());
                read.map(Known::from).collect()
            }
            answered => {
                let known = answered?.into_iter().flatten();
                known.filter_map(|known| known.read()).collect()
            }
        };
        let called = known.iter().map(|known| (known.number, known.called()));
        Ok(called.collect())
    }

    /// The direct rooms and the members' rooms this person sits in that are encrypted, and the
    /// direct ones that will be with their first message.
    pub async fn conversations(&self) -> Result<Vec<Listed>, Stop> {
        let mut seated = Vec::new();
        let mut after = None;
        loop {
            let asked = chat::Rooms {
                reader: Some(Principal::Account(self.account)),
                page: PageRequest::resume(after, PAGE),
                heads: false,
            };
            let page = self.hand.query(asked).await?;
            let here = page.items.into_iter().filter(|room| room.seated);
            seated.extend(here.map(|room| room.info.channel));
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        let mut before_groups = BTreeSet::new();
        for rooms in seated.chunks(PAGE as usize) {
            let resources = rooms.iter().map(|room| resource(&room.id)).collect();
            let sealing = self.hand.query(ask::Sealing { resources }).await?;
            before_groups.extend(sealing.into_iter().map(|(room, _)| room.id));
        }
        let asked = seated.into_iter().map(|room| {
            let is_sealed = before_groups.contains(&resource(&room.id).id);
            self.stands(room, is_sealed)
        });
        let stands: Vec<_> = stream::iter(asked).buffered(AT_ONCE).try_collect().await?;
        let found: Vec<_> = stands.into_iter().flatten().collect();
        let peers = found.iter().filter_map(|(room, _)| self.peer(&room.id));
        let peers = self.names(peers.collect()).await?;
        let listed = found.into_iter().map(|(room, is_sealed)| {
            let peer = self.peer(&room.id).map(|peer| named_by(&peers, peer));
            Listed {
                id: room.id,
                name: peer.unwrap_or(room.name),
                is_sealed,
            }
        });
        Ok(listed.collect())
    }

    /// A room that is encrypted or will be with its first message, and which of the two it is.
    async fn stands(
        &self,
        room: ChannelRow,
        before_groups: bool,
    ) -> Result<Option<(ChannelRow, bool)>, Stop> {
        let is_sealed = before_groups
            || conversations_sealed::group::<Rooms<ByHand<N, InRooms>>>(&self.hand, &room.id)
                .await?
                .is_some()
            || talk::is_encrypted(&self.hand, &room.id).await?;
        let listed = is_sealed || self.seals_with_its_first_message(&room.id).await?;
        Ok(listed.then_some((room, is_sealed)))
    }

    /// Whom this person talks with in a direct room of this network, whose name each reads as theirs.
    fn peer(&self, channel: &str) -> Option<u64> {
        let (one, other) = chat_contract::dm_peers(channel)?;
        Some(if one == self.account { other } else { one })
    }

    async fn seals_with_its_first_message(&self, channel: &str) -> Result<bool, Stop> {
        if !chat_contract::is_direct(channel) {
            return Ok(false);
        }
        let Resource { kind, id, .. } = resource(channel);
        let between_two_people = self.hand.query(chat::SealedOnly { kind, id }).await?;
        Ok(between_two_people || talk::answers(&self.hand, channel, self.account).await?)
    }

    /// The conversation a person names, and how it stands, for one who only looks.
    async fn looked_at(&self, named: &str) -> Result<(String, Opens<N>), Stop> {
        let channel = self.conversation(named).await?;
        if talk::is_encrypted(&self.hand, &channel).await? {
            self.enters_for_its_things().await?;
            return Ok((channel, Opens::ByItsKey));
        }
        self.enters_its_rooms(false).await?;
        if !self.holds(&channel).await? {
            return Err(Stop::NoSuchConversation(named.to_owned()));
        }
        let read = settled(&self.hand, &self.rooms, &channel, self.account).await?;
        Ok((channel, Opens::AsItsGroupStands(Box::new(read))))
    }

    pub async fn read(&self, named: &str, asked: &Asked) -> Result<Heard, Stop> {
        let (channel, opens) = self.looked_at(named).await?;
        let stopped = match &opens {
            Opens::ByItsKey => self
                .agent_stands(&channel)
                .await?
                .and_then(|talk| talk.stopped),
            Opens::AsItsGroupStands(_) => None,
        };
        let rows = self.rows(&channel, asked).await?;
        let sealed = rows.iter().filter(|row| row.is_sealed());
        let sealed: Vec<u64> = sealed.map(|row| row.seq).collect();
        let opened = self.opened(&channel, opens, &sealed).await?;
        let authors = rows.iter().filter_map(|row| row.author.account());
        let names = self.names(authors.collect()).await?;
        let line = |row: MsgRow| Line {
            seq: row.seq,
            time: row.time,
            who: match row.author.account() {
                Some(account) => named_by(&names, account),
                None => "the network".to_owned(),
            },
            said: match (row.deleted, row.is_sealed()) {
                (true, _) => Said::Deleted,
                (false, false) => Said::Words(typed_text(&row.blocks)),
                (false, true) => match opened.get(&row.seq) {
                    Some(said) => Said::Words(typed_text(&said.blocks)),
                    None => Said::Unopened,
                },
            },
            files: opened
                .get(&row.seq)
                .map_or_else(Vec::new, |said| brought(said).cloned().collect()),
            replies: row.reply_count,
        };
        Ok(Heard {
            lines: rows.into_iter().map(line).collect(),
            stopped,
        })
    }

    async fn rows(&self, channel: &str, asked: &Asked) -> Result<Vec<MsgRow>, Stop> {
        let (resource, viewer) = (resource(channel), Vec::new());
        let (from, before, limit) = (0, asked.before, asked.limit);
        let mut newest_first = match asked.thread {
            None => {
                let at = Address::of(resource);
                let asked = ask::RootsBetween {
                    at,
                    viewer,
                    from,
                    before,
                    limit,
                };
                self.hand.query(asked).await?.items
            }
            Some(root_seq) => {
                let asked = ask::RepliesBetween {
                    resource,
                    root_seq,
                    viewer,
                    from,
                    before,
                    page: PageRequest::first(limit),
                };
                let (root, replies) = self.hand.query(asked).await?;
                replies.items.into_iter().chain(root).collect()
            }
        };
        newest_first.reverse();
        Ok(newest_first)
    }

    /// What each of these messages says, of those that open on this computer.
    async fn opened(
        &self,
        channel: &str,
        opens: Opens<N>,
        seqs: &[u64],
    ) -> Result<BTreeMap<u64, Unsealed>, Stop> {
        let said = match opens {
            Opens::ByItsKey => self.opened_by_its_key(channel, seqs).await?,
            Opens::AsItsGroupStands(read) => {
                let said = match *read {
                    Read::Sealed(seal) if !seqs.is_empty() => self.opened_by(seal, seqs).await?,
                    _ => Vec::new(),
                };
                chat_sealed::send_archives(&self.hand, &self.rooms, self.account).await?;
                said
            }
        };
        let said = said.into_iter();
        Ok(said.filter_map(|(seq, said)| Some((seq, said?))).collect())
    }

    async fn opened_by_its_key(&self, channel: &str, seqs: &[u64]) -> Result<Vec<Shown>, Stop> {
        let (hand, keys) = (&self.hand, self.keys_of(PROGRAM));
        let mut read = talk::shown(hand, &keys, channel, seqs).await?;
        if read.as_ref().is_some_and(|(_, lacked)| !lacked.is_empty()) {
            self.looks_after_its_keys().await?;
            read = talk::shown(hand, &keys, channel, seqs).await?;
        }
        Ok(read.map(|(said, _)| said).unwrap_or_default())
    }

    async fn opened_by(
        &self,
        seal: RoomSeal<ByHand<N, InRooms>>,
        seqs: &[u64],
    ) -> Result<Vec<Shown>, Stop> {
        let (hand, channel) = (&self.hand, seal.channel.clone());
        let (mut opened, is_behind) = shown(hand, &Rc::new(RefCell::new(seal)), seqs).await?;
        if is_behind {
            let shut = opened.extract_if(.., |(_, said)| said.is_none());
            let shut: Vec<u64> = shut.map(|(seq, _)| seq).collect();
            let read = chat_sealed::read_room(hand, &self.rooms, &channel, self.account).await?;
            if let Read::Sealed(seal) = read {
                opened.extend(shown(hand, &Rc::new(RefCell::new(seal)), &shut).await?.0);
            }
        }
        Ok(opened)
    }

    /// The bytes of a file message `seq` brings, `number` counted from 1 in the order `read` shows.
    pub async fn fetch(&self, named: &str, seq: u64, number: u64) -> Result<Vec<u8>, Stop> {
        let (channel, opens) = self.looked_at(named).await?;
        let opened = self.opened(&channel, opens, &[seq]).await?;
        let file = opened.get(&seq).and_then(|said| {
            let named = brought(said).nth(number.checked_sub(1)? as usize)?;
            let named = SealedFile::named_by(named);
            said.files.iter().find(|file| named == Some(file.id()))
        });
        let no_file = Stop::NoFile {
            message: seq,
            file: number,
        };
        self.bytes_of(file.ok_or(no_file)?).await
    }

    async fn bytes_of(&self, file: &SealedFile) -> Result<Vec<u8>, Stop> {
        let count = file.chunks.len() as u64;
        let mut bytes = Vec::new();
        for (index, chunk) in (0..).zip(&file.chunks) {
            let sealed = self.hand.net.get(BlobId::Sha256(*chunk)).await?;
            let opened = segments::open(&file.key, index, index + 1 == count, &sealed);
            let altered = |_| Error::new("unopenable", "the file is not the one that was sent");
            bytes.extend(opened.map_err(altered)?);
        }
        Ok(bytes)
    }

    async fn put_with_message(&self, file: &Attaching) -> Result<(Attachment, SealedFile), Stop> {
        let hand = &self.hand;
        let key = hand.random32().await?;
        let digest = |id| match id {
            BlobId::Sha256(digest) => Ok(digest),
            BlobId::Sha1(_) => Err(Stop::Newer),
        };
        let chunks = put_sealed(hand, &key, &file.plain).await?;
        let sealed = SealedFile {
            key,
            chunks: chunks.into_iter().map(digest).collect::<Result<_, _>>()?,
            meta: BTreeMap::new(),
        };
        let size = Plain::<Hand<N>>::size(&file.plain);
        let attached = sealed.attached(file.name.clone(), size, BYTES.to_owned());
        Ok((attached, sealed))
    }

    pub async fn post(
        &self,
        named: &str,
        words: &str,
        attaching: &[Attaching],
        thread: Option<u64>,
    ) -> Result<(), Stop> {
        let blocks = parse_message(words);
        if blocks.is_empty() && attaching.is_empty() {
            return Err(Stop::NothingToSay);
        }
        let channel = self.conversation(named).await?;
        if !attaching.is_empty() && chat_contract::foreign_dm_peers(&channel).is_some() {
            return Err(Stop::NoFilesAcross);
        }
        if talk::answers(&self.hand, &channel, self.account).await? {
            self.begun(named, &channel).await?;
            let at = Address::in_thread(resource(&channel), thread);
            let post = self.post_of(at, blocks, attaching).await?;
            let message_id = post.message_id.clone();
            let sent = self.tells_an_agent(&channel, post).await?;
            self.is_there(sent, message_id, named).await?;
            self.hand.log(
                "the agent hears it from your app, so it answers once the app is open on a device of \
                 yours",
            );
            return Ok(());
        }
        self.enters_its_rooms(true).await?;
        self.begun(named, &channel).await?;
        let (hand, me) = (&self.hand, self.account);
        let through = match settled(hand, &self.rooms, &channel, me).await? {
            Read::Sealed(seal) => Through::Seal(Rc::new(RefCell::new(seal))),
            Read::Open {
                direct: Some(direct),
                ..
            } if direct.sealed_only => Through::Direct {
                sealed_only: Some(true),
            },
            Read::Open { .. } => return Err(Stop::NotEncrypted(channel)),
        };
        let route = Route {
            slot: self.rooms.clone(),
            channel,
            me,
            pressed: true,
            through,
        };
        if !attaching.is_empty() {
            let seal = chat_sealed::seal_for(hand, &route).await;
            seal.map_err(|sent| unsent(sent, named))?;
        }
        let at = Address::in_thread(resource(&route.channel), thread);
        let post = self.post_of(at, blocks, attaching).await?;
        let message_id = post.message_id.clone();
        let sent = chat_sealed::send(hand, &route, post, async || Ok(())).await;
        chat_sealed::send_archives(hand, &self.rooms, me).await?;
        self.is_there(sent, message_id, named).await
    }

    async fn post_of(
        &self,
        at: Address,
        mut blocks: Vec<Block>,
        attaching: &[Attaching],
    ) -> Result<Post, Stop> {
        let mut files = Vec::new();
        for file in attaching {
            let (attached, sealed) = self.put_with_message(file).await?;
            blocks.push(Block::Attachment(attached));
            files.push(KeptFile::from(sealed));
        }
        Ok(Post {
            at,
            message_id: abi::hex(&self.hand.random32().await?),
            blocks,
            in_timeline: false,
            files,
        })
    }

    /// Sends a post to an agent, once the room has a key: where nobody made it yet, this computer does.
    async fn tells_an_agent(&self, channel: &str, post: Post) -> Result<Sent, Stop> {
        self.enters_for_its_things().await?;
        let (hand, keys) = (&self.hand, self.keys_of(PROGRAM));
        loop {
            let at = (channel, self.account);
            let sent = talk::send::<ByHand<N, InRooms>, _>(hand, &keys, at, post.clone()).await;
            let Sent::Held(Awaits::Key { after, is_made }) = sent else {
                return Ok(sent);
            };
            let agent = self.peer(channel).filter(|_| !is_made);
            if let Some(agent) = agent {
                self.opens_direct(agent, channel).await?;
            }
            match keys.wait_for_next(&resource(channel), after).await {
                Ok(_) => {}
                Err(Closed::NoKey | Closed::KeyBehind) => {
                    return Ok(Sent::Held(Awaits::Key { after, is_made }));
                }
                Err(why) => return Err(Stop::Failed(why.into())),
            }
        }
    }

    async fn is_there(&self, sent: Sent, message_id: String, named: &str) -> Result<(), Stop> {
        let is_there = match &sent {
            Sent::Landed => true,
            Sent::Unknown(_) => self.was_posted(message_id).await,
            _ => false,
        };
        if !is_there {
            return Err(unsent(sent, named));
        }
        self.hand.leaves_what_it_put().await;
        Ok(())
    }

    async fn agent_stands(&self, channel: &str) -> Result<Option<talk::Talk>, Stop> {
        let keys = self.keys_of(PROGRAM);
        Ok(talk::read(&self.hand, &keys, channel, self.account).await?)
    }

    /// The room with an agent that a person names, and how the agent stands there.
    async fn with_an_agent(&self, named: &str) -> Result<(String, talk::Talk), Stop> {
        let channel = self.conversation(named).await?;
        let no_agent = || Stop::NoAgentIn(named.to_owned());
        if !talk::answers(&self.hand, &channel, self.account).await? {
            return Err(no_agent());
        }
        self.enters_for_its_things().await?;
        let talk = self.agent_stands(&channel).await?.ok_or_else(no_agent)?;
        Ok((channel, talk))
    }

    /// What the agent of a conversation keeps of it. None says that it keeps nothing, so it is refused
    /// where a key that the notes may be under is not here.
    pub async fn notes(&self, named: &str) -> Result<Option<String>, Stop> {
        let (_, talk) = self.with_an_agent(named).await?;
        match (talk.notes, talk.missing.is_empty()) {
            (None, false) => Err(Stop::LacksAKey(named.to_owned())),
            (notes, _) => Ok(notes),
        }
    }

    pub async fn clears_notes(&self, named: &str) -> Result<(), Stop> {
        let resource = resource(&self.with_an_agent(named).await?.0);
        Ok(self.hand.act(ClearNotes { resource }).await?)
    }

    pub async fn asks_again(&self, named: &str) -> Result<(), Stop> {
        let resource = resource(&self.with_an_agent(named).await?.0);
        Ok(self.hand.act(AskAgain { resource }).await?)
    }

    /// Whether a block carried the message, as far as the network answers.
    async fn was_posted(&self, message_id: String) -> bool {
        let shown = self.hand.query(ask::MessageById { message_id }).await;
        matches!(shown, Ok(Some(_)))
    }

    pub async fn encrypt(&self, channel: &str) -> Result<(), Stop> {
        let (hand, slot, me) = (&self.hand, &self.rooms, self.account);
        if chat_contract::is_direct(channel) {
            return Err(Stop::EncryptsItself);
        }
        if !self.holds(channel).await? {
            return Err(Stop::NoSuchConversation(channel.to_owned()));
        }
        self.enters_its_rooms(true).await?;
        if chat_sealed::is_sealed::<ByHand<N, InRooms>>(hand, channel).await? {
            return Err(Stop::EncryptedAlready(channel.to_owned()));
        }
        if !chat_sealed::seals_as_a_group(hand, slot, channel, me).await? {
            return Err(Stop::NotAllPeople(channel.to_owned()));
        }
        chat_sealed::seal_room(hand, slot, channel, me).await?;
        settled(hand, slot, channel, me).await?;
        chat_sealed::send_archives(hand, slot, me).await?;
        Ok(())
    }
}

/// Why a message is not known to be in the conversation.
fn unsent(sent: Sent, named: &str) -> Stop {
    match sent {
        Sent::Landed | Sent::Unknown(_) => Stop::MayHaveGone(named.to_owned()),
        Sent::Held(awaits) => Stop::Waits(awaits),
        Sent::Unsent(unsent) => Stop::Unsent(unsent),
        Sent::Unsealed(_) => Stop::NotEncrypted(named.to_owned()),
    }
}

pub fn named_by(names: &BTreeMap<u64, String>, account: u64) -> String {
    let name = names.get(&account).cloned();
    name.unwrap_or_else(|| format!("account {account}"))
}
