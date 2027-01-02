//! Editing a channel's human description and canonical agent instructions through metadata: each goes
//! once, over the text it was written over. What someone else changed in it since is chat's to put
//! beside it, and the field shows what then stands.
use view::methods::Submit;
use view::prelude::*;

use crate::{Chat, words};

pub(crate) const TEXTS: [Text; 2] = [Text::Description, Text::Instructions];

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
    pub(crate) fn label(self) -> view::Words {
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

/// A text as the channel's meta holds it, `None` where it holds none.
pub(crate) type MetaText = Option<String>;

fn shown(meta: &MetaText) -> &str {
    meta.as_deref().unwrap_or_default().trim()
}

struct Save {
    channel_id: String,
    name: String,
    text: Text,
    draft: String,
    began: MetaText,
    value: MetaText,
}

impl Chat {
    pub(crate) fn room_description(&self) -> Option<&str> {
        self.room_text(Text::Description)
    }
    pub(crate) fn room_text(&self, text: Text) -> Option<&str> {
        let value = self.room_info()?.meta.get(text.key())?.trim();
        (!value.is_empty()).then_some(value)
    }
    pub(crate) fn meta_text(&self, text: Text) -> MetaText {
        self.room_info()?.meta.get(text.key()).cloned()
    }
    /// Whether the field says something else than what it was written over, which is what its last
    /// save wrote before the room's row says it.
    pub(crate) fn is_text_edited(&self, text: Text) -> bool {
        let written_over = self.unsaved.over(&self.unsaved_name(text)).cloned();
        let stands = written_over.unwrap_or_else(|| self.meta_text(text));
        (self.details.as_ref())
            .is_some_and(|details| text.draft(details).text().trim() != shown(&stands))
    }
    pub(crate) fn save_channel_text(&mut self, text: Text, cx: &mut Context<Self>) {
        let Some(details) = &self.details else { return };
        let draft = text.draft(details).text();
        let ready = self.is_text_edited(text) & !details.metadata_pending;
        if !ready {
            return;
        }
        let value = draft.trim().to_owned();
        let clear = value.is_empty();
        let name = self.unsaved_name(text);
        let written_over = self.unsaved.over(&name).cloned();
        let save = Save {
            channel_id: self.room_id(),
            name,
            text,
            draft,
            began: written_over.unwrap_or_else(|| self.meta_text(text)),
            value: (!clear).then_some(value),
        };
        let op = chat_contract::Op::SetChannelMetaOver {
            channel_id: save.channel_id.clone(),
            key: text.key().to_owned(),
            value: save.value.clone(),
            over: save.began.clone(),
        };
        if let Some(details) = &mut self.details {
            details.metadata_pending = true;
        }
        self.notice.clear();
        let done = words::text_saved(&text.label(), clear);
        let submit = cx.host().ask::<Submit<chat_contract::Contract>>(op);
        cx.land(submit, move |chat, result, cx| {
            cx.notify();
            if let Some(details) = chat.details_of(&save.channel_id) {
                details.metadata_pending = false;
            }
            match design::failure(&result) {
                None => {
                    chat.text_landed(save);
                    chat.telling.results.say(done);
                }
                Some(said) => chat.notice = said,
            }
        })
        .detach();
    }

    fn text_landed(&mut self, save: Save) {
        self.unsaved.saved(&save.name, &save.draft);
        let is_moved = self.meta_text(save.text) != save.began;
        if let Some(details) = self.details_of(&save.channel_id) {
            let field = save.text.draft_mut(details);
            if field.text() == save.draft {
                *field = TextField::new(shown(&save.value));
            }
            if is_moved {
                details.seen.remove(save.text.key());
            }
        }
        self.unsaved.goes_over(save.name, save.value);
    }

    pub(crate) fn follow_room_text(&mut self, text: Text) -> bool {
        if self.room_info().is_none() {
            return false;
        }
        let stands = self.meta_text(text);
        let name = self.unsaved_name(text);
        let Some(details) = &mut self.details else {
            return false;
        };
        let seen = details.seen.insert(text.key().to_owned(), stands.clone());
        if seen.as_ref() == Some(&stands) {
            return false;
        }
        let field = text.draft_mut(details);
        let written = field.text();
        let untouched = match self.unsaved.over(&name) {
            Some(over) => written.trim() == shown(over),
            None => self.unsaved.text(&name).is_none(),
        };
        let says_so_already = written.trim() == shown(&stands);
        if untouched & !says_so_already {
            *field = TextField::new(shown(&stands));
        }
        if untouched | says_so_already | self.unsaved.over(&name).is_none() {
            self.unsaved.goes_over(name, stands);
        }
        true
    }
}
