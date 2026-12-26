//! A link to a message drawn as the view SDK's link card, or under a notice with no subject as a
//! remark: its place as the place's program names it (conversations `PlaceLabel`) with the message
//! as it reads now (`Quotes`), opened at the place's own link where its program gives one.
use std::borrow::Cow;

use conversations_contract::MsgRow;

use crate::{Conversation, links};

/// What a message link's card shows and where it opens.
#[derive(Clone, PartialEq)]
pub(crate) struct MessageCard {
    /// The place's name, else what the link itself is called where the place has none; none while
    /// the name or the message is on its way, so that the card's two lines come at once.
    pub(crate) title: Option<String>,
    /// The message's author and text, once read.
    pub(crate) caption: Option<String>,
    /// The place's own link, for a part its program links.
    pub(crate) opens: Option<String>,
}

pub(crate) struct Remark<'a> {
    pub(crate) place: Option<&'a str>,
    pub(crate) said: Option<&'a MsgRow>,
    pub(crate) opens: String,
}

impl Conversation {
    pub(crate) fn message_card(&self, link: &str) -> Option<MessageCard> {
        let chain = &self.session.chain_id;
        let source = links::link_target(chain, &self.stored, link).filter(|(_, seq)| *seq != 0)?;
        let named = self.place_name(&source.0);
        let is_coming = self.room_seal_is_coming()
            || self.reads_place_name(&source.0)
            || self.quotes.is_coming(&source);
        let title = (named.map(|named| Cow::Borrowed(named.title.as_str())))
            .or_else(|| self.link_title(link))
            .filter(|_| !is_coming);
        let caption = self.quotes.row(&source).flatten().map(|row| {
            let (author, words) = self.words_quoted(row, &self.rooms_shown);
            format!("{author}: {words}")
        });
        Some(MessageCard {
            title: title.map(Cow::into_owned),
            caption,
            opens: named.and_then(|named| named.link.clone()),
        })
    }

    pub(crate) fn remark(&self, link: &str) -> Option<Remark<'_>> {
        let chain = &self.session.chain_id;
        let source = links::link_target(chain, &self.stored, link).filter(|(_, seq)| *seq != 0)?;
        let named = self.place_name(&source.0);
        let opens = named.and_then(|named| named.link.clone());
        Some(Remark {
            place: named.map(|named| named.title.as_str()),
            said: self.quotes.row(&source).flatten(),
            opens: opens.unwrap_or_else(|| link.to_owned()),
        })
    }
}
