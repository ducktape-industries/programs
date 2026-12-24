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
pub(crate) struct Drafts(BTreeMap<String, Entity<Draft>>);

impl Serialize for Drafts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let open = self.0.iter().filter(|(_, draft)| draft.get().open_to_all);
        serializer.collect_map(open)
    }
}

impl Drafts {
    pub(crate) fn follow(&self, cx: &mut Context<Conversation>) {
        for (key, draft) in &self.0 {
            follow(key, draft, cx);
        }
    }

    pub(crate) fn entity(&self, key: &str) -> Option<&Entity<Draft>> {
        self.0.get(key)
    }

    pub(crate) fn entities(&self) -> impl Iterator<Item = (&String, &Entity<Draft>)> {
        self.0.iter()
    }

    pub(crate) fn get(&self, key: &str) -> Option<Ref<'_, Draft>> {
        self.0.get(key).map(Entity::get)
    }

    pub(crate) fn get_mut(&self, key: &str) -> Option<EntityMut<'_, Draft>> {
        self.0.get(key).map(Entity::as_mut)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, Ref<'_, Draft>)> {
        self.0.iter().map(|(key, draft)| (key, draft.get()))
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = Ref<'_, Draft>> {
        self.0.values().map(Entity::get)
    }

    pub(crate) fn values_mut(&self) -> impl Iterator<Item = EntityMut<'_, Draft>> {
        self.0.values().map(Entity::as_mut)
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub(crate) fn entry(
        &mut self,
        key: &str,
        cx: &mut Context<Conversation>,
    ) -> EntityMut<'_, Draft> {
        let draft = self.0.entry(key.to_owned()).or_insert_with(|| {
            let draft = cx.new(|_| Draft::default());
            follow(key, &draft, cx);
            draft
        });
        draft.as_mut()
    }

    /// Whether one was let go.
    pub(crate) fn retain(&mut self, keeps: impl Fn(&str, &Draft) -> bool) -> bool {
        let held = self.0.len();
        self.0.retain(|key, draft| keeps(key, &draft.get()));
        self.0.len() < held
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

fn follow(key: &str, draft: &Entity<Draft>, cx: &mut Context<Conversation>) {
    let key = key.to_owned();
    draft.update(cx, |_, cx| {
        cx.observe_self(move |draft, _, cx| {
            draft.box_focus.get_or_insert_with(|| cx.focus_handle());
            draft.drawn_as = Some(draft.drawn(&key));
        })
        .detach();
    });
    cx.observe(draft, |chat, _, cx| chat.settle_drafts(cx))
        .detach();
}
