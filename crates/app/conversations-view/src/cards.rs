//! A link to a message drawn as the view SDK's link card: titled by its place as the place's
//! program names it (conversations `PlaceLabel`), captioned by the message as it reads now
//! (`Quotes`), and opened at the place's own link where its program gives one.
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

impl Conversation {
    pub(crate) fn embedded_messages(&self) -> Vec<(String, u64)> {
        let chain = &self.session.chain_id;
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        if sealed {
            return Vec::new();
        }
        let mut found: Vec<(String, u64)> = (self.panes().into_iter())
            .flat_map(|pane| self.shown(pane))
            .flat_map(|row| crate::markup::embedded_in(self, &row.blocks, Some(&row.author)))
            .filter_map(|link| links::link_target(chain, &link))
            .filter(|(_, seq)| *seq != 0)
            .collect();
        found.sort();
        found.dedup();
        found
    }

    pub(crate) fn message_card(&self, link: &str) -> Option<MessageCard> {
        let source =
            links::link_target(&self.session.chain_id, link).filter(|(_, seq)| *seq != 0)?;
        let named = self.place_name(&source.0);
        let caption = (self.quotes.row(&source).flatten())
            .zip(self.names.ready())
            .map(|(row, names)| {
                format!(
                    "{}: {}",
                    names.author(&row.author),
                    crate::message::message_body(&row.blocks, names)
                )
            });
        Some(MessageCard {
            title: named.map(|named| named.title.clone()),
            caption,
            opens: named.and_then(|named| named.link.clone()),
        })
    }
}
