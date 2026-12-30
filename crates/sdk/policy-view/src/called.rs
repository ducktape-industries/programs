//! What the items a policy governs are called, as the programs that keep them say it: the name of an
//! account or a room, a message's first line and who wrote it where that is not the policy's owner,
//! and for the rest the key's own words.
use std::collections::BTreeMap;

use futures::future::try_join_all;
use identity_contract::AccountNumber;
use messaging_trait::{Message as Written, first_line, mentioned, with_names};
use ownership_contract::{Linked, Party};
use program::code::UNAUTHORIZED;
use resource_trait::What;
use store::KeyCodec;
use view::accounts::{Names, Principal};
use view::host::Error;
use view::methods::Session;
use view::prelude::*;
use view::talk;

use crate::kinds::{self, Kind, Said};
use crate::page::hex;
use crate::reads::named;

const ROOM: &str = "room";
pub(crate) const NO_ROOM: Words = crate::sentences::room_that_is_gone;
pub(crate) const NO_MESSAGE: Words = crate::sentences::message_that_is_gone;
pub(crate) const KEPT_MESSAGE: Words = crate::sentences::message_you_cant_read;

/// A message as the program that keeps it answers it to the reader.
pub(crate) enum Message {
    Read(Box<Written>),
    /// Kept to the readers of its room, whom the reader is not among
    Kept,
}

/// What was answered of the items one page lists; what is not in it, its program has no longer.
#[derive(Default)]
pub(crate) struct Called {
    pub(crate) session: Session,
    pub(crate) owner: Option<Party>,
    pub(crate) names: Names,
    pub(crate) rooms: BTreeMap<String, String>,
    pub(crate) messages: BTreeMap<String, Message>,
}

pub(crate) async fn called(
    host: &Host,
    (session, owner): (Session, Option<Party>),
    items: &[Linked],
) -> Result<Called, Error> {
    let (mut accounts, mut rooms, mut messages) = (Vec::new(), Vec::new(), Vec::new());
    for linked in items {
        match kinds::item(&session, linked).map(|(_, said)| said) {
            Some(Said::Account(number)) => accounts.push(number),
            Some(Said::Room(id)) => rooms.push((linked.program.clone(), id)),
            Some(Said::Message(id)) => messages.push(id),
            Some(Said::Words(..)) | None => {}
        }
    }
    let (rooms, messages) = futures::try_join!(rooms_of(host, rooms), messages_of(host, messages))?;
    let written = messages.values().flat_map(accounts_in);
    let accounts = accounts.into_iter().chain(written).map(Party::Account);
    let names = named(host, accounts).await?;
    Ok(Called {
        session,
        owner,
        names,
        rooms,
        messages,
    })
}

/// What each room is called, by its id where its program tells the reader no name of it.
async fn rooms_of(
    host: &Host,
    rooms: Vec<(String, String)>,
) -> Result<BTreeMap<String, String>, Error> {
    let asked = rooms.into_iter().map(async |(program, id)| {
        let what = What::Object {
            kind: ROOM.to_owned(),
            id: id.clone(),
            part: Vec::new(),
        };
        let room = talk::described(host, &program, what).await?;
        Ok::<_, Error>(room.map(|room| {
            let title = room.label.map(|label| label.title);
            (id.clone(), title.unwrap_or(id))
        }))
    });
    Ok(try_join_all(asked).await?.into_iter().flatten().collect())
}

async fn messages_of(host: &Host, ids: Vec<String>) -> Result<BTreeMap<String, Message>, Error> {
    let asked = ids.into_iter().map(|id| {
        let asked = host.query(messaging_trait::ask::Message {
            message_id: id.clone(),
            reader: None,
        });
        async move {
            match asked.await {
                Ok(row) => Ok(row.map(|row| (id, Message::Read(Box::new(row))))),
                Err(refusal) if refusal.code == UNAUTHORIZED => Ok(Some((id, Message::Kept))),
                Err(refusal) => Err(refusal),
            }
        }
    });
    Ok(try_join_all(asked).await?.into_iter().flatten().collect())
}

fn accounts_in(message: &Message) -> Vec<AccountNumber> {
    match message {
        Message::Read(row) => (row.author.account().into_iter())
            .chain(mentioned(&row.blocks))
            .collect(),
        Message::Kept => Vec::new(),
    }
}

impl Called {
    pub(crate) fn kind(&self, linked: &Linked) -> Option<&'static Kind> {
        kinds::item(&self.session, linked).map(|(kind, _)| kind)
    }

    fn said(&self, linked: &Linked) -> Option<Said> {
        kinds::item(&self.session, linked).map(|(_, said)| said)
    }

    pub(crate) fn label(&self, linked: &Linked) -> String {
        match self.said(linked) {
            Some(Said::Words(words, _)) => words,
            Some(Said::Account(number)) => self.names.member(&Principal::Account(number)),
            Some(Said::Room(id)) => match self.rooms.get(&id) {
                Some(name) => name.clone(),
                None => NO_ROOM.to_owned(),
            },
            Some(Said::Message(id)) => match self.messages.get(&id) {
                Some(Message::Read(row)) => self.written(row),
                Some(Message::Kept) => KEPT_MESSAGE.to_owned(),
                None => NO_MESSAGE.to_owned(),
            },
            None => text_of(&linked.key),
        }
    }

    pub(crate) fn way(&self, linked: &Linked) -> Option<Vec<String>> {
        match self.said(linked)? {
            Said::Words(_, way) => way,
            Said::Account(number) => Some(vec![number.to_string()]),
            Said::Room(id) => self.rooms.contains_key(&id).then(|| vec![id]),
            Said::Message(id) => match self.messages.get(&id)? {
                Message::Read(row) => Some(messaging_trait::link::path(&row.at, Some(row.seq))),
                Message::Kept => None,
            },
        }
    }

    fn is_the_owners(&self, row: &Written) -> bool {
        let author = row.author.account().map(Party::Account);
        self.owner.is_some() & (self.owner == author)
    }

    fn written(&self, row: &Written) -> String {
        let author = self.names.author(&row.author);
        let called = mentioned(&row.blocks)
            .map(|number| (number, self.names.member(&Principal::Account(number))))
            .collect();
        match first_line(&with_names(&row.blocks, &called)) {
            line if line.is_empty() => say!(message_by_author, author),
            line if self.is_the_owners(row) => line,
            line => format!("{author}: {line}"),
        }
    }
}

fn text_of(key: &[u8]) -> String {
    let mut rest = key;
    let text = String::decode_key(&mut rest).filter(|_| rest.is_empty());
    text.unwrap_or_else(|| hex(key))
}
