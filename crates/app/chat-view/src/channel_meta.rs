//! Editing a channel's human description and canonical agent instructions through metadata.
use crate::{Chat, words};
use view::methods::Submit;
use view::prelude::*;

#[derive(Clone, Copy)]
pub(crate) enum Text {
    Description,
    Instructions,
}

impl Text {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Description => "description",
            Self::Instructions => chat_contract::RULES,
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Description => words::DESCRIPTION,
            Self::Instructions => words::RULES,
        }
    }
    pub(crate) fn draft(self, details: &crate::Details) -> &TextField {
        match self {
            Self::Description => &details.description_draft,
            Self::Instructions => &details.rules_draft,
        }
    }
    pub(crate) fn draft_mut(self, details: &mut crate::Details) -> &mut TextField {
        match self {
            Self::Description => &mut details.description_draft,
            Self::Instructions => &mut details.rules_draft,
        }
    }
}

impl Chat {
    pub(crate) fn room_description(&self) -> Option<&str> {
        self.room_text(Text::Description)
    }
    pub(crate) fn room_text(&self, text: Text) -> Option<&str> {
        let value = self.room_info()?.meta.get(text.key())?.trim();
        (!value.is_empty()).then_some(value)
    }
    pub(crate) fn save_channel_text(&mut self, text: Text, clear: bool, cx: &mut Context<Self>) {
        let Some(details) = &self.details else { return };
        if details.metadata_pending {
            return;
        }
        let draft = text.draft(details).text().to_owned();
        let value = draft.trim().to_owned();
        let unchanged =
            !clear && (value.is_empty() || self.room_text(text) == Some(value.as_str()));
        if unchanged {
            return;
        }
        let channel_id = self.room_id();
        let name = self.unsaved_name(text);
        let key = text.key().to_owned();
        let op = match clear {
            true => chat_contract::Op::RemoveChannelMeta {
                channel_id: channel_id.clone(),
                key,
            },
            false => chat_contract::Op::SetChannelMeta {
                channel_id: channel_id.clone(),
                key,
                value,
            },
        };
        let Some(details) = &mut self.details else {
            return;
        };
        details.metadata_pending = true;
        self.notice.clear();
        let done = words::text_saved(text.label(), clear);
        let submit = cx.host().ask::<Submit<chat_contract::Contract>>(op);
        cx.land(submit, move |chat, result, cx| {
            if design::failure(&result).is_none() {
                chat.unsaved.saved(&name, &draft);
            }
            let same_room = chat.room_id() == channel_id;
            if let Some(details) = chat.details.as_mut().filter(|_| same_room) {
                details.metadata_pending = false;
                let is_as_sent = text.draft(details).text() == draft;
                if is_as_sent & design::failure(&result).is_none() {
                    let stands = if clear { String::new() } else { draft };
                    *text.draft_mut(details) = TextField::new(stands);
                }
            }
            match design::failure(&result) {
                None => chat.telling.results.say(done),
                Some(said) => chat.notice = said,
            }
            cx.notify();
        })
        .detach();
    }
}
