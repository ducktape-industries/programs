//! A link to a message drawn as the view SDK's link card, or under a notice with no subject as a
//! remark: its place as the place's program names it (conversations `PlaceLabel`) with the message
//! as it reads now (`Quotes`), opened at the place's own link where its program gives one.
use conversations_contract::MsgRow;

use crate::{Conversation, links};

/// What a message link's card shows and where it opens.
#[derive(PartialEq)]
pub(crate) struct MessageCard {
    /// The place's name, once its program answered one.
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
    pub(crate) fn embedded_messages(&self) -> Vec<(String, u64)> {
        let chain = &self.session.chain_id;
        if !self.room_unsealed() {
            return Vec::new();
        }
        let told = self.messages(crate::Pane::Timeline);
        let made = told
            .iter()
            .flat_map(|message| crate::ui::story::made(self, message))
            .cloned();
        let mut found: Vec<(String, u64)> = (self.on_screen().iter())
            .flat_map(|shown| shown.rows())
            .flat_map(|row| crate::markup::embedded_in(self, &row.blocks, Some(&row.author)))
            .chain(made)
            .filter_map(|link| links::link_target(chain, &self.stored, &link))
            .filter(|(_, seq)| *seq != 0)
            .collect();
        found.sort();
        found.dedup();
        found
    }

    pub(crate) fn message_card(&self, link: &str) -> Option<MessageCard> {
        let chain = &self.session.chain_id;
        let source = links::link_target(chain, &self.stored, link).filter(|(_, seq)| *seq != 0)?;
        let named = self.place_name(&source.0);
        let names = self.names();
        let caption = self.quotes.row(&source).flatten().map(|row| {
            let body = crate::message::message_body(&row.blocks, names);
            format!("{}: {body}", names.author(&row.author))
        });
        Some(MessageCard {
            title: named.map(|named| named.title.clone()),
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
