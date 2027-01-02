//! A link to a message drawn as the view SDK's link card, or under a notice with no subject as a
//! remark: its place as the place's program names it (conversations `PlaceLabel`) with the message
//! as it reads now (`Quotes`). Either opens the message it is of, by the link that names it.
use std::borrow::Cow;

use conversations_contract::{MsgRow, named_author, said_by};
use view::accounts::Read;

use crate::Conversation;

/// What a message link's card shows.
#[derive(Clone, PartialEq)]
pub(crate) struct MessageCard {
    /// The place's name, else what the link itself is called where the place has none; none while
    /// the name, the message or who wrote it is on its way, so that the card's two lines come at once.
    pub(crate) title: Option<String>,
    /// The message's author and text, once read; of a notice, what it says beside the title, under its
    /// author's name unless a program sent it.
    pub(crate) caption: Option<String>,
}

pub(crate) struct Remark<'a> {
    /// What stands over the message: the place's name, empty while that is on its way; none where the
    /// place has none, unless the message cannot be read either, when the link is all there is to show.
    pub(crate) place: Option<&'a str>,
    pub(crate) said: Option<&'a MsgRow>,
}

impl Conversation {
    /// The message `link` names, as it reads now, once it was read.
    pub(crate) fn message_at(&self, link: &str) -> Option<&MsgRow> {
        self.quotes.row(&self.message_linked(link)?).flatten()
    }

    pub(crate) fn message_card(&self, link: &str) -> Option<MessageCard> {
        let source = self.message_linked(link)?;
        let named = self.place_name(&source.0);
        let row = self.message_at(link);
        let is_coming = self.room_seal_is_coming()
            || self.reads_place_name(&source.0)
            || self.quotes.is_coming(&source)
            || row.is_some_and(|row| self.author_is_coming(row));
        let title = named
            .map(Cow::Borrowed)
            .or_else(|| self.link_title(link))
            .filter(|_| !is_coming);
        let caption = row.and_then(|row| self.said_under(title.as_deref(), row));
        Some(MessageCard {
            title: title.map(Cow::into_owned),
            caption,
        })
    }

    fn author_is_coming(&self, row: &MsgRow) -> bool {
        let account = row.author.account();
        let is_unread = account.is_some_and(|one| self.names().read(one) == Read::Coming);
        is_unread && self.accounts.refused().is_none()
    }

    fn said_under(&self, title: Option<&str>, row: &MsgRow) -> Option<String> {
        let names = self.names();
        let (author, said) = match row.notice() {
            Some(notice) => {
                let said = crate::message::notice_under(title, notice, names);
                (named_author(&row.author, &row.blocks, names), said)
            }
            None => {
                let (author, words) = self.words_quoted(row, &self.rooms_shown);
                (Some(author), Some(words))
            }
        };
        said_by(author, said.as_deref())
    }

    pub(crate) fn remark<'a>(&'a self, link: &'a str) -> Option<Remark<'a>> {
        let source = self.message_linked(link)?;
        let said = self.message_at(link);
        let is_coming = self.reads_place_name(&source.0) || self.quotes.is_coming(&source);
        let place = match (self.place_name(&source.0), said) {
            (Some(named), _) => Some(named),
            (None, _) if is_coming => Some(""),
            (None, Some(_)) => None,
            (None, None) => Some(link),
        };
        Some(Remark { place, said })
    }
}
