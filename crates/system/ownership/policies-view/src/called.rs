//! What the items a policy governs are called, as the programs that keep them say it by the `resource` trait: their own
//! label for each, or the message it is, by its first line and who wrote it where that is not the policy's owner.
use futures::future::try_join_all;
use messaging_trait::{Message, first_line, mentioned, with_names};
use ownership_contract::{Linked, Party};
use policy_view::named;
use program::code::{UNAUTHORIZED, UNKNOWN_PROGRAM, UNSUPPORTED};
use resource_trait::{Label, What, ask};
use store::KeyCodec;
use view::accounts::{Names, Principal};
use view::host::Error;
use view::prelude::*;
use view::talk;

use crate::kinds::{Kind, Kinds, kinds};

const GONE: Words = crate::sentences::no_longer_there;
const KEPT: Words = crate::sentences::one_you_cant_read;

/// What the program that keeps an item says of it to the reader.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Said {
    Label(Label),
    Message(Box<Message>),
    Gone,
    /// Kept to readers the reader is not among
    Kept,
    /// Its program names none of its items, or no longer runs
    Nothing,
}

/// What was answered of the items one page lists, in their order.
#[derive(Default)]
pub(crate) struct Called {
    pub(crate) owner: Option<Party>,
    pub(crate) names: Names,
    pub(crate) kinds: Kinds,
    pub(crate) said: Vec<Said>,
}

pub(crate) async fn called(
    host: &Host,
    owner: Option<Party>,
    items: &[Linked],
) -> Result<Called, Error> {
    let said = try_join_all(items.iter().map(|linked| said(host, linked)));
    let (kinds, said) = futures::try_join!(kinds(host), said)?;
    let written = said.iter().flat_map(accounts_in).map(Party::Account);
    let names = named(host, written).await?;
    Ok(Called {
        owner,
        names,
        kinds,
        said,
    })
}

async fn said(host: &Host, linked: &Linked) -> Result<Said, Error> {
    let what = What::Item {
        key: linked.key.clone(),
    };
    let described = match host.query_of(&linked.program, ask::Describe { what }).await {
        Ok(Some(described)) => described,
        Ok(None) => return Ok(Said::Gone),
        Err(refusal) if refusal.code == UNAUTHORIZED => return Ok(Said::Kept),
        Err(refusal) if [UNSUPPORTED, UNKNOWN_PROGRAM].contains(&refusal.code.as_str()) => {
            return Ok(Said::Nothing);
        }
        Err(refusal) => return Err(refusal),
    };
    if let Some(seq) = described.seq {
        let message = talk::message(host, described.at, seq).await?;
        return Ok(message.map_or(Said::Gone, |message| Said::Message(Box::new(message))));
    }
    Ok(described.label.map_or(Said::Nothing, Said::Label))
}

fn accounts_in(said: &Said) -> Vec<u64> {
    match said {
        Said::Message(row) => (row.author.account().into_iter())
            .chain(mentioned(&row.blocks))
            .collect(),
        Said::Label(_) | Said::Gone | Said::Kept | Said::Nothing => Vec::new(),
    }
}

impl Called {
    pub(crate) fn kind(&self, linked: &Linked) -> Option<Kind> {
        self.kinds.of(linked).cloned()
    }

    pub(crate) fn label(&self, linked: &Linked, said: &Said) -> String {
        match said {
            Said::Label(label) => label.title.clone(),
            Said::Message(row) => self.written(row),
            Said::Gone => GONE.to_owned(),
            Said::Kept => KEPT.to_owned(),
            Said::Nothing => self.unnamed(linked),
        }
    }

    /// An item its program names no way: by what its key reads as, or as one of its kind.
    fn unnamed(&self, linked: &Linked) -> String {
        let Some(kind) = self.kinds.of(linked) else {
            return text_of(&linked.key).unwrap_or_else(|| hex(&linked.key));
        };
        let its_own = kind.rest(linked).and_then(text_of);
        its_own.unwrap_or_else(|| kind.called().to_owned())
    }

    fn is_the_owners(&self, row: &Message) -> bool {
        let author = row.author.account().map(Party::Account);
        self.owner.is_some() & (self.owner == author)
    }

    fn written(&self, row: &Message) -> String {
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

/// The way under its program that opens an item, where one does.
pub(crate) fn way(said: &Said) -> Option<Vec<String>> {
    match said {
        Said::Label(label) => Some(label.path.clone()).filter(|path| !path.is_empty()),
        Said::Message(row) => Some(messaging_trait::link::path(&row.at, Some(row.seq))),
        Said::Gone | Said::Kept | Said::Nothing => None,
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn text_of(key: &[u8]) -> Option<String> {
    let mut rest = key;
    String::decode_key(&mut rest).filter(|_| rest.is_empty())
}
