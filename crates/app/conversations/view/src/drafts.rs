//! The drafts by their composer's key, each an entity: what one composer hears moves that composer
//! alone, and the conversation follows each for what a draft asks of it.
use std::cell::Ref;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, Serializer};
use view::prelude::*;
use view::{Entity, EntityMut};

use crate::Conversation;
use crate::composer::Draft;

#[derive(Default, Deserialize)]
#[serde(transparent)]
pub(crate) struct Drafts {
    held: BTreeMap<String, Entity<Draft>>,
    #[serde(skip)]
    boxes_code: bool,
}

impl Serialize for Drafts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let open = self
            .held
            .iter()
            .filter(|(_, draft)| draft.get().open_to_all);
        serializer.collect_map(open)
    }
}

impl Drafts {
    pub(crate) fn follow(&self, cx: &mut Context<Conversation>) {
        for (key, draft) in &self.held {
            follow(key, draft, self.boxes_code, cx);
        }
    }

    pub(crate) fn box_code(&mut self, boxes_code: bool) {
        self.boxes_code = boxes_code;
        for mut draft in self.values_mut() {
            draft.field.boxes_code(boxes_code);
        }
    }

    pub(crate) fn entity(&self, key: &str) -> Option<&Entity<Draft>> {
        self.held.get(key)
    }

    pub(crate) fn entities(&self) -> impl Iterator<Item = (&String, &Entity<Draft>)> {
        self.held.iter()
    }

    pub(crate) fn get(&self, key: &str) -> Option<Ref<'_, Draft>> {
        self.held.get(key).map(Entity::get)
    }

    pub(crate) fn get_mut(&self, key: &str) -> Option<EntityMut<'_, Draft>> {
        self.held.get(key).map(Entity::as_mut)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, Ref<'_, Draft>)> {
        self.held.iter().map(|(key, draft)| (key, draft.get()))
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = Ref<'_, Draft>> {
        self.held.values().map(Entity::get)
    }

    pub(crate) fn values_mut(&self) -> impl Iterator<Item = EntityMut<'_, Draft>> {
        self.held.values().map(Entity::as_mut)
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.held.contains_key(key)
    }

    pub(crate) fn entry(
        &mut self,
        key: &str,
        cx: &mut Context<Conversation>,
    ) -> EntityMut<'_, Draft> {
        let boxes_code = self.boxes_code;
        let draft = self.held.entry(key.to_owned()).or_insert_with(|| {
            let draft = cx.new(|_| Draft::default());
            follow(key, &draft, boxes_code, cx);
            draft
        });
        draft.as_mut()
    }

    /// Whether one was let go.
    pub(crate) fn retain(&mut self, keeps: impl Fn(&str, &Draft) -> bool) -> bool {
        let held = self.held.len();
        self.held.retain(|key, draft| keeps(key, &draft.get()));
        self.held.len() < held
    }

    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }
}

fn follow(key: &str, draft: &Entity<Draft>, boxes_code: bool, cx: &mut Context<Conversation>) {
    let key = key.to_owned();
    draft.update(cx, |draft, cx| {
        draft.field.begins(boxes_code);
        cx.observe_self(move |draft, _, cx| {
            draft.box_focus.get_or_insert_with(|| cx.focus_handle());
            draft.drawn_as = Some(draft.drawn(&key));
        })
        .detach();
    });
    cx.observe(draft, |chat, _, cx| chat.settle_drafts(cx))
        .detach();
}
