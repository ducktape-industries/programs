//! The threads open in a room by their root, each an entity: what one thread hears moves that
//! thread's pane alone, and the conversation follows each for the links its messages write.
use std::cell::Ref;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::{Entity, EntityMut};

use crate::{Conversation, Thread};

#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Threads(BTreeMap<u64, Entity<Thread>>);

impl Threads {
    pub(crate) fn follow(&self, cx: &mut Context<Conversation>) {
        for thread in self.0.values() {
            follow(thread, cx);
        }
    }

    pub(crate) fn entity(&self, root: u64) -> Option<&Entity<Thread>> {
        self.0.get(&root)
    }

    pub(crate) fn entities(&self) -> impl Iterator<Item = &Entity<Thread>> {
        self.0.values()
    }

    pub(crate) fn hold(&self, thread: &Entity<Thread>) -> bool {
        self.entities().any(|held| held == thread)
    }

    pub(crate) fn get(&self, root: u64) -> Option<Ref<'_, Thread>> {
        self.0.get(&root).map(Entity::get)
    }

    pub(crate) fn get_mut(&self, root: u64) -> Option<EntityMut<'_, Thread>> {
        self.0.get(&root).map(Entity::as_mut)
    }

    pub(crate) fn contains(&self, root: u64) -> bool {
        self.0.contains_key(&root)
    }

    pub(crate) fn roots(&self) -> impl DoubleEndedIterator<Item = u64> + '_ {
        self.0.keys().copied()
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = Ref<'_, Thread>> {
        self.0.values().map(Entity::get)
    }

    pub(crate) fn values_mut(&self) -> impl Iterator<Item = EntityMut<'_, Thread>> {
        self.0.values().map(Entity::as_mut)
    }

    pub(crate) fn insert(
        &mut self,
        thread: Thread,
        cx: &mut Context<Conversation>,
    ) -> Entity<Thread> {
        let root = thread.root;
        let thread = cx.new(|_| thread);
        follow(&thread, cx);
        self.0.insert(root, thread.clone());
        thread
    }

    pub(crate) fn take(&mut self, root: u64) -> Option<Thread> {
        let thread = self.0.remove(&root)?;
        let taken = std::mem::take(&mut *thread.as_mut());
        Some(taken)
    }

    pub(crate) fn retain(&mut self, keeps: impl Fn(u64) -> bool) {
        self.0.retain(|root, _| keeps(*root));
    }
}

fn follow(thread: &Entity<Thread>, cx: &mut Context<Conversation>) {
    cx.observe(thread, |chat, thread, cx| chat.thread_moved(&thread, cx))
        .detach();
}
