//! A person's encrypted conversations: which there are, what was said in one, a message sent, and a
//! room of several people encrypted.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat_contract::{ChannelRow, PageRequest, Principal, ask as chat};
use chat_sealed::{Read, RoomSeal, Rooms, Route, Sent, Shown, Through, settled, shown};
use conversations_contract::{Address, MsgRow, Resource, ask, parse_message, typed_text};
use conversations_sealed::Post;
use futures::{StreamExt as _, TryStreamExt as _, stream};
use identity_contract::Kind;
use mls_view::{Device as _, Store as _, ready};

use crate::hand::ByHand;
use crate::net::Net;
use crate::person::{Person, face_of};
use crate::stop::Stop;

const PAGE: u64 = 200;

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
    pub replies: u64,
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

    pub async fn read(&self, named: &str, asked: &Asked) -> Result<Vec<Line>, Stop> {
        let channel = self.conversation(named).await?;
        self.enters_its_rooms(false).await?;
        if !self.holds(&channel).await? {
            return Err(Stop::NoSuchConversation(named.to_owned()));
        }
        let (hand, me) = (&self.hand, self.account);
        let read = settled(hand, &self.rooms, &channel, me).await?;
        let rows = self.rows(&channel, asked).await?;
        let sealed = rows.iter().filter(|row| row.is_sealed());
        let sealed: Vec<u64> = sealed.map(|row| row.seq).collect();
        let mut opened = match read {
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
                (false, true) => opened.remove(&row.seq).unwrap_or(Said::Unopened),
            },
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

    async fn opened(
        &self,
        seal: RoomSeal<ByHand<N>>,
        seqs: &[u64],
    ) -> Result<BTreeMap<u64, Said>, Stop> {
        let (hand, channel) = (&self.hand, seal.channel.clone());
        let (mut opened, is_behind) = shown(hand, &Rc::new(RefCell::new(seal)), seqs).await?;
        if is_behind {
            let shut = opened.extract_if(.., |(_, blocks)| blocks.is_none());
            let shut: Vec<u64> = shut.map(|(seq, _)| seq).collect();
            let read = chat_sealed::read_room(hand, &self.rooms, &channel, self.account).await?;
            if let Read::Sealed(seal) = read {
                opened.extend(shown(hand, &Rc::new(RefCell::new(seal)), &shut).await?.0);
            }
        }
        let said = |(seq, blocks): Shown| match blocks {
            Some(blocks) => (seq, Said::Words(typed_text(&blocks))),
            None => (seq, Said::Unopened),
        };
        Ok(opened.into_iter().map(said).collect())
    }

    pub async fn post(&self, named: &str, words: &str, thread: Option<u64>) -> Result<(), Stop> {
        let blocks = parse_message(words);
        if blocks.is_empty() {
            return Err(Stop::NothingToSay);
        }
        let channel = self.conversation(named).await?;
        self.enters_its_rooms(true).await?;
        self.begun(named, &channel).await?;
        let (hand, me) = (&self.hand, self.account);
        let through = match settled(hand, &self.rooms, &channel, me).await? {
            Read::Sealed(seal) => Through::Seal(Rc::new(RefCell::new(seal))),
            Read::Open {
                direct: Some(direct),
                ..
            } => Through::Direct {
                sealed_only: Some(direct.sealed_only),
            },
            Read::Open { direct: None, .. } => return Err(Stop::NotEncrypted(channel)),
        };
        let message_id = abi::hex(&hand.random32().await?);
        let post = Post {
            at: Address::in_thread(resource(&channel), thread),
            message_id: message_id.clone(),
            blocks,
            in_timeline: false,
        };
        let route = Route {
            slot: self.rooms.clone(),
            channel,
            me,
            pressed: true,
            through,
        };
        let sent = chat_sealed::send(hand, &route, post, async || Ok(())).await;
        chat_sealed::send_archives(hand, &self.rooms, me).await?;
        match sent {
            Sent::Landed => Ok(()),
            Sent::Unknown(_) => match self.was_posted(message_id).await {
                true => Ok(()),
                false => Err(Stop::MayHaveGone(named.to_owned())),
            },
            Sent::Held(awaits) => Err(Stop::Waits(awaits)),
            Sent::Unsent(unsent) => Err(Stop::Unsent(unsent)),
            Sent::Unsealed(_) => Err(Stop::NotEncrypted(route.channel)),
        }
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

fn named_by(names: &BTreeMap<u64, String>, account: u64) -> String {
    let name = names.get(&account).cloned();
    name.unwrap_or_else(|| format!("account {account}"))
}
