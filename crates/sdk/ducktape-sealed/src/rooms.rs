//! A person's encrypted conversations: which there are, what was said in one, a message sent, a file
//! that came with one, and a room of several people encrypted.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat_contract::{ChannelRow, PageRequest, Principal, ask as chat};
use chat_sealed::{Read, RoomSeal, Rooms, Route, Sent, Through, settled, shown};
use conversations_contract::message::Attachment;
use conversations_contract::{
    Address, Block, KeptFile, MsgRow, Resource, SealedFile, Unsealed, ask, every_block,
    parse_message, typed_text,
};
use conversations_sealed::Post;
use error::Error;
use files_contract::BlobId;
use files_sealed::{Plain, put_sealed, segments};
use futures::{StreamExt as _, TryStreamExt as _, stream};
use identity_contract::Kind;
use mls_view::{Device as _, Store as _, ready};

use crate::hand::{ByHand, Hand, Source};
use crate::net::Net;
use crate::person::{Person, face_of};
use crate::stop::Stop;

const PAGE: u64 = 200;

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
        Block::Attachment(file) => file.sealed().map(|_| file),
        _ => None,
    })
}

impl<N: Net> Person<N> {
    /// The room a person names: by its id, or a direct one by the other's account number.
    async fn conversation(&self, named: &str) -> Result<String, Stop> {
        let Ok(other) = named.parse::<u64>() else {
            return Ok(named.to_owned());
        };
        let face = face_of(&self.hand.net, other).await?.ok_or(Stop::Newer)?;
        match face.kind {
            Kind::Program { .. } | Kind::System(_) => Err(Stop::NotEncrypted(named.to_owned())),
            Kind::Foreign { .. } | Kind::User => {
                Ok(chat_contract::direct_room(self.account, &face))
            }
        }
    }

    /// Opens the direct room with `named`'s account where the two have none yet.
    async fn begun(&self, named: &str, channel: &str) -> Result<(), Stop> {
        if self.holds(channel).await? {
            return Ok(());
        }
        let counterpart = named.parse::<u64>();
        let counterpart = counterpart.map_err(|_| Stop::NoSuchConversation(named.to_owned()))?;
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
    async fn enters_its_rooms(&self, writes: bool) -> Result<(), Stop> {
        let (hand, me) = (&self.hand, self.account);
        let held = ready(hand, &self.rooms, me).await?;
        self.takes_its_place(&held).await?;
        if !chat_sealed::enter(hand, &self.rooms, me, &hand.key, writes).await? {
            hand.log(
                "this computer is not among your devices in your encrypted conversations yet. Open \
                 the app on another device of yours, or run `ducktape-sealed read` there, and what \
                 was said opens here. Where none is left, send a message from here: what is said \
                 from then on opens",
            );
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

    async fn names(&self, accounts: BTreeSet<u64>) -> Result<BTreeMap<u64, String>, Stop> {
        let asked = identity_contract::ask::Faces {
            accounts: accounts.into_iter().collect(),
        };
        let faces = self.hand.query(asked).await?.into_iter().flatten();
        let named = faces.filter_map(|face| face.read().map(|face| (face.number, face.called())));
        Ok(named.collect())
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
            || conversations_sealed::group::<Rooms<ByHand<N>>>(&self.hand, &room.id)
                .await?
                .is_some();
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
        Ok(self.hand.query(chat::SealedOnly { kind, id }).await?)
    }

    /// The conversation a person names, and how it stands, for one who only looks.
    async fn looked_at(&self, named: &str) -> Result<(String, Read<ByHand<N>>), Stop> {
        let channel = self.conversation(named).await?;
        self.enters_its_rooms(false).await?;
        if !self.holds(&channel).await? {
            return Err(Stop::NoSuchConversation(named.to_owned()));
        }
        let read = settled(&self.hand, &self.rooms, &channel, self.account).await?;
        Ok((channel, read))
    }

    pub async fn read(&self, named: &str, asked: &Asked) -> Result<Vec<Line>, Stop> {
        let (channel, read) = self.looked_at(named).await?;
        let (hand, me) = (&self.hand, self.account);
        let rows = self.rows(&channel, asked).await?;
        let sealed = rows.iter().filter(|row| row.is_sealed());
        let sealed: Vec<u64> = sealed.map(|row| row.seq).collect();
        let opened = match read {
            Read::Sealed(seal) if !sealed.is_empty() => self.opened(seal, &sealed).await?,
            _ => BTreeMap::new(),
        };
        chat_sealed::send_archives(hand, &self.rooms, me).await?;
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
        Ok(rows.into_iter().map(line).collect())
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
        seal: RoomSeal<ByHand<N>>,
        seqs: &[u64],
    ) -> Result<BTreeMap<u64, Unsealed>, Stop> {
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
        let said = opened.into_iter();
        Ok(said.filter_map(|(seq, said)| Some((seq, said?))).collect())
    }

    /// The bytes of a file message `seq` brings, `number` counted from 1 in the order `read` shows.
    pub async fn fetch(&self, named: &str, seq: u64, number: u64) -> Result<Vec<u8>, Stop> {
        let (_, read) = self.looked_at(named).await?;
        let opened = match read {
            Read::Sealed(seal) => self.opened(seal, &[seq]).await?,
            Read::Open { .. } => BTreeMap::new(),
        };
        chat_sealed::send_archives(&self.hand, &self.rooms, self.account).await?;
        let file = opened.get(&seq).and_then(|said| {
            let named = brought(said).nth(number.checked_sub(1)? as usize)?.sealed();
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
        let mut blocks = parse_message(words);
        if blocks.is_empty() && attaching.is_empty() {
            return Err(Stop::NothingToSay);
        }
        let channel = self.conversation(named).await?;
        if !attaching.is_empty() && chat_contract::foreign_dm_peers(&channel).is_some() {
            return Err(Stop::NoFilesAcross);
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
        let mut files = Vec::new();
        if !attaching.is_empty() {
            let seal = chat_sealed::seal_for(hand, &route).await;
            seal.map_err(|sent| unsent(sent, named))?;
        }
        for file in attaching {
            let (attached, sealed) = self.put_with_message(file).await?;
            blocks.push(Block::Attachment(attached));
            files.push(KeptFile::from(sealed));
        }
        let message_id = abi::hex(&hand.random32().await?);
        let post = Post {
            at: Address::in_thread(resource(&route.channel), thread),
            message_id: message_id.clone(),
            blocks,
            in_timeline: false,
            files,
        };
        let sent = chat_sealed::send(hand, &route, post, async || Ok(())).await;
        chat_sealed::send_archives(hand, &self.rooms, me).await?;
        let is_there = match &sent {
            Sent::Landed => true,
            Sent::Unknown(_) => self.was_posted(message_id).await,
            _ => false,
        };
        if !is_there {
            return Err(unsent(sent, named));
        }
        hand.leaves_what_it_put().await;
        Ok(())
    }

    /// Whether a block carried the message, as far as the network answers.
    async fn was_posted(&self, message_id: String) -> bool {
        let shown = self.hand.query(ask::MessageById { message_id }).await;
        matches!(shown, Ok(Some(_)))
    }

    /// Opens what the account's devices sealed to its recovery words, for a person none of whose
    /// devices are left to let this one in.
    pub async fn recovers(&self, words: &[u8; 32]) -> Result<(), Stop> {
        let key = keystore::kind::Kind::MlDsa65.signer(words).public_key();
        let mut seals = Vec::new();
        let mut after = None;
        loop {
            let asked = identity_contract::ask::RecoverySeals {
                key: key.clone(),
                page: identity_contract::PageRequest::resume(after, PAGE),
            };
            let page = self.hand.query(asked).await?;
            seals.extend(page.items);
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        let words = mls_view::recovery::Words::of(words);
        let mut opened = words.open(self.hand.shelf.chain(), self.account, &seals);
        let program = chat_contract::PROGRAM.into();
        let kept_as = self.hand.query(ask::KeptAs { program }).await?;
        let opened = opened.remove(&kept_as).unwrap_or_default();
        if opened.is_empty() {
            return Err(Stop::WordsOpenNothing);
        }
        self.hand.keep_recovered(&opened)?;
        self.enters_its_rooms(true).await?;
        chat_sealed::send_archives(&self.hand, &self.rooms, self.account).await?;
        Ok(())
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
        if chat_sealed::is_sealed::<ByHand<N>>(hand, channel).await? {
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

fn named_by(names: &BTreeMap<u64, String>, account: u64) -> String {
    let name = names.get(&account).cloned();
    name.unwrap_or_else(|| format!("account {account}"))
}
