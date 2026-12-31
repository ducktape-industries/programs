//! What a person and an agent say to each other, encrypted: in their direct room of Chat, and in the
//! quickchats this person has with it. Each opens by a key of its own, which only the person's devices have,
//! kept by the role `encryption` under the name of whichever program keeps the conversation.
use std::collections::BTreeMap;

use chat_sealed::{Awaits, Sent, Shown, talk};
use conversations_contract::{Address, Block, Resource};
use conversations_sealed::talk::{self as agent_talk, With};
use encryption_role::device::Error as Closed;
use futures::{StreamExt as _, TryStreamExt as _, stream};
use mls_view::{Device as _, Store as _};
use program::code;
use quickchat_contract::{Op, PageRequest, QuickchatRow, ask as quickchat};
use sealed_talk_trait::act::{AskAgain, ClearNotes};

use crate::hand::{ByHand, InRooms};
use crate::net::Net;
use crate::person::Person;
use crate::rooms::{AT_ONCE, Attaching, Listed, PAGE, named_by, written};
use crate::stop::Stop;

/// How a quickchat is named here, before its number.
const QUICKCHAT: &str = "quickchat/";

/// A conversation a person names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A room of Chat, by its id.
    Room(String),
    Quickchat {
        number: u64,
        agent: u64,
    },
}

impl Place {
    fn of(row: &QuickchatRow) -> Self {
        Place::Quickchat {
            number: row.id,
            agent: row.agent,
        }
    }

    pub(crate) fn at(&self) -> Resource {
        match self {
            Place::Room(channel) => chat_contract::address_of_place(channel).resource,
            Place::Quickchat { number, .. } => {
                quickchat_contract::resource(quickchat_contract::PROGRAM, *number)
            }
        }
    }

    /// Whom `me` talks with there, where it is a conversation of two.
    pub(crate) fn with(&self, me: u64) -> Option<With> {
        match self {
            Place::Room(channel) => talk::with(channel, me),
            Place::Quickchat { agent, .. } => Some(With {
                at: self.at(),
                agent: *agent,
            }),
        }
    }

    /// The program that keeps it, whose code asks for its key.
    fn program(&self) -> &'static str {
        match self {
            Place::Room(_) => chat_contract::PROGRAM,
            Place::Quickchat { .. } => quickchat_contract::PROGRAM,
        }
    }
}

impl<N: Net> Person<N> {
    /// The quickchat a person names, where they name one: one of their own.
    pub(crate) async fn quickchat(&self, named: &str) -> Result<Option<Place>, Stop> {
        let Some(number) = named.strip_prefix(QUICKCHAT) else {
            return Ok(None);
        };
        let there_is_none = || Stop::NoSuchConversation(named.to_owned());
        let quickchat = number.parse().map_err(|_| there_is_none())?;
        let row = self.hand.query(quickchat::Quickchat { quickchat }).await?;
        let row = row.filter(|row| row.opener == self.account);
        Ok(Some(Place::of(&row.ok_or_else(there_is_none)?)))
    }

    async fn tells_quickchat(&self, op: &Op) -> Result<Vec<u8>, Stop> {
        let sent = (self.hand.net).send(quickchat_contract::PROGRAM, abi::encode(op));
        Ok(sent.await.applied()?)
    }

    /// This person's quickchats, the newest first; none on a network that keeps none.
    async fn has_quickchats(&self) -> Result<Vec<QuickchatRow>, Stop> {
        let mut rows = Vec::new();
        let mut after = None;
        loop {
            let asked = quickchat::Mine {
                account: self.account,
                page: PageRequest::resume(after, PAGE),
            };
            let page = match self.hand.query(asked).await {
                Err(refused) if refused.code == code::UNKNOWN_PROGRAM => return Ok(rows),
                answered => answered?,
            };
            rows.extend(page.items);
            match page.next {
                Some(next) => after = Some(next),
                None => return Ok(rows),
            }
        }
    }

    async fn if_encrypted(&self, row: QuickchatRow) -> Result<Option<QuickchatRow>, Stop> {
        let is_encrypted = agent_talk::is_encrypted(&self.hand, &Place::of(&row).at()).await?;
        Ok(is_encrypted.then_some(row))
    }

    /// The quickchats of this person's in which something is encrypted, each called as they find it by.
    pub(crate) async fn encrypted_quickchats(&self) -> Result<Vec<Listed>, Stop> {
        let rows = self.has_quickchats().await?.into_iter();
        let asked = rows.map(|row| self.if_encrypted(row));
        let rows: Vec<_> = stream::iter(asked).buffered(AT_ONCE).try_collect().await?;
        let rows: Vec<QuickchatRow> = rows.into_iter().flatten().collect();
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        self.enters_for_its_things().await?;
        let agents = rows.iter().map(|row| row.agent);
        let agents = self.names(agents.collect()).await?;
        let mut listed = Vec::new();
        for rows in rows.chunks(PAGE as usize) {
            let quickchats = rows.iter().map(|row| row.id).collect();
            let page = PageRequest::first(rows.len() as u64);
            let names = self
                .hand
                .query(quickchat::Names { quickchats, page })
                .await?;
            let mut names: BTreeMap<_, _> = names.items.into_iter().collect();
            for row in rows {
                let Some(name) = names.remove(&row.id) else {
                    continue;
                };
                let called = self.called(row, name.as_deref()).await?;
                listed.push(Listed {
                    id: format!("{QUICKCHAT}{}", row.id),
                    name: called.unwrap_or_else(|| named_by(&agents, row.agent)),
                    is_sealed: true,
                });
            }
        }
        Ok(listed)
    }

    async fn called(&self, row: &QuickchatRow, name: Option<&str>) -> Result<Option<String>, Stop> {
        if let (None, Some(title)) = (name, &row.title) {
            return Ok(Some(title.text.clone()));
        }
        let (place, keys) = (Place::of(row), self.keys_of(quickchat_contract::PROGRAM));
        Ok(agent_talk::called(
            &self.hand,
            &keys,
            &place.at(),
            name,
            quickchat_contract::first_line,
        )
        .await?
        .name())
    }

    /// Puts a question to an agent, in the quickchat this person has going with it or, `apart`, in one of
    /// its own, and answers which it went to.
    pub async fn ask(
        &self,
        agent: u64,
        words: &str,
        attaching: &[Attaching],
        apart: bool,
    ) -> Result<String, Stop> {
        let blocks = written(words, attaching)?;
        if !agent_talk::answers_encrypted(&self.hand, agent).await? {
            return Err(Stop::AnswersNothingEncrypted(agent));
        }
        let message_id = self.fresh_id().await?;
        let opens = match apart {
            true => Op::OpenFor {
                agent,
                message_id: message_id.clone(),
                is_aside: false,
            },
            false => Op::GoOn { agent },
        };
        let opened = self.tells_quickchat(&opens).await?;
        let number: u64 = abi::decode(&opened).map_err(program::kernel::error_from)?;
        let (named, place) = (
            format!("{QUICKCHAT}{number}"),
            Place::Quickchat { number, agent },
        );
        let with = With {
            at: place.at(),
            agent,
        };
        let said = (message_id, blocks, attaching);
        self.tells_an_agent(&named, &place, &with, said).await?;
        Ok(named)
    }

    /// Names a quickchat, for this person's devices alone to read.
    pub async fn names_quickchat(&self, named: &str, name: &str) -> Result<(), Stop> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Stop::NothingToSay);
        }
        let place = self.quickchat(named).await?;
        let Some(place @ Place::Quickchat { number, .. }) = place else {
            return Err(Stop::NoQuickchat(named.to_owned()));
        };
        let at = place.at();
        if !agent_talk::is_encrypted(&self.hand, &at).await? {
            return Err(Stop::NotEncrypted(named.to_owned()));
        }
        self.enters_for_its_things().await?;
        let (keys, item) = (self.keys_of(place.program()), self.fresh_id().await?);
        let words = agent_talk::named(&self.hand, &keys, (&at, self.account), (&item, name)).await;
        let words = words.map_err(|why| Stop::Failed(why.into()))?;
        let names = Op::Name {
            quickchat: number,
            words,
        };
        self.tells_quickchat(&names).await.map(drop)
    }

    /// Writes to the agent of a conversation, which answers there what is encrypted.
    pub(crate) async fn tells_an_agent(
        &self,
        named: &str,
        place: &Place,
        with: &With,
        (message_id, blocks, attaching): (String, Vec<Block>, &[Attaching]),
    ) -> Result<(), Stop> {
        let at = Address::of(with.at.clone());
        let post = self.post_of(at, message_id, blocks, attaching).await?;
        self.enters_for_its_things().await?;
        let keys = self.keys_of(place.program());
        let sent = loop {
            let post = post.clone();
            let sent =
                talk::send::<ByHand<N, InRooms>, _>(&self.hand, &keys, (with, self.account), post)
                    .await;
            let Sent::Held(Awaits::Key { after, is_made }) = sent else {
                break sent;
            };
            if !is_made {
                self.has_a_key_made(place, with.agent).await?;
                if !agent_talk::key_requested(&self.hand, &with.at).await? {
                    break Sent::Held(Awaits::Key { after, is_made });
                }
            }
            match keys.wait_for_next(&with.at, after).await {
                Ok(_) => {}
                Err(Closed::NoKey | Closed::KeyBehind) => {
                    break Sent::Held(Awaits::Key { after, is_made });
                }
                Err(why) => return Err(Stop::Failed(why.into())),
            }
        };
        self.is_there(sent, post.message_id, named).await?;
        self.hand.log(
            "keep the app open on one of your devices until it delivers the question; the agent can then finish answering without it",
        );
        Ok(())
    }

    /// Has the program that keeps a conversation ask for its key, where nobody made one yet: this
    /// computer then does.
    async fn has_a_key_made(&self, place: &Place, agent: u64) -> Result<(), Stop> {
        match place {
            Place::Room(channel) => self.opens_direct(agent, channel).await,
            Place::Quickchat { number, .. } => {
                let quickchat = *number;
                self.tells_quickchat(&Op::MakeKey { quickchat })
                    .await
                    .map(drop)
            }
        }
    }

    /// What was said there, of what opens on this computer.
    pub(crate) async fn opened_by_its_key(
        &self,
        place: &Place,
        seqs: &[u64],
    ) -> Result<Vec<Shown>, Stop> {
        let (hand, keys, at) = (&self.hand, self.keys_of(place.program()), place.at());
        let mut read = agent_talk::shown(hand, &keys, &at, seqs).await?;
        if read.as_ref().is_some_and(|(_, lacked)| !lacked.is_empty()) {
            self.looks_after_its_keys().await?;
            read = agent_talk::shown(hand, &keys, &at, seqs).await?;
        }
        Ok(read.map(|(said, _)| said).unwrap_or_default())
    }

    pub(crate) async fn agent_stands(
        &self,
        place: &Place,
    ) -> Result<Option<agent_talk::Talk>, Stop> {
        let Some(with) = place.with(self.account) else {
            return Ok(None);
        };
        let keys = self.keys_of(place.program());
        Ok(agent_talk::read(&self.hand, &keys, &with).await?)
    }

    /// The conversation with an agent that a person names, and how the agent stands there.
    async fn with_an_agent(&self, named: &str) -> Result<(Resource, agent_talk::Talk), Stop> {
        let place = self.conversation(named).await?;
        let answers = match place.with(self.account) {
            Some(with) => agent_talk::answers(&self.hand, &with).await?,
            None => false,
        };
        let no_agent = || Stop::NoAgentIn(named.to_owned());
        if !answers {
            return Err(no_agent());
        }
        self.enters_for_its_things().await?;
        let talk = self.agent_stands(&place).await?.ok_or_else(no_agent)?;
        Ok((place.at(), talk))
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
        let (resource, _) = self.with_an_agent(named).await?;
        Ok(self.hand.act(ClearNotes { resource }).await?)
    }

    pub async fn asks_again(&self, named: &str) -> Result<(), Stop> {
        let (resource, _) = self.with_an_agent(named).await?;
        Ok(self.hand.act(AskAgain { resource }).await?)
    }
}
