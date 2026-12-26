//! What the view reads is kept a subject an entity: made as the view attaches, told by `settle` what
//! the open screen needs of it, and drawing again only the parts that read it.
use std::cell::Ref;

use view::prelude::*;
use working_view::Waits;

use crate::detail::Detailed;
use crate::front::Front;
use crate::offers::Offers;
use crate::read::Transcript;
use crate::roll::Roll;
use crate::talk::Talk;
use crate::{Agents, day, record, stats, usage, walked, work};

pub(crate) type Told<T> = Option<Entity<T>>;

const ATTACHED: &str = "every subject is made as the view attaches";

pub(crate) fn tell<V: 'static, T: 'static, R>(
    told: &Told<T>,
    cx: &mut Context<V>,
    act: impl FnOnce(&mut T, &mut Context<T>) -> R,
) -> R {
    subject(told).update(cx, act)
}

pub(crate) fn read_of<T>(told: &Told<T>) -> Ref<'_, T> {
    subject(told).get()
}

pub(crate) fn subject<T>(told: &Told<T>) -> &Entity<T> {
    told.as_ref().expect(ATTACHED)
}

impl Agents {
    pub(crate) fn roll(&self) -> Ref<'_, Roll> {
        read_of(&self.roll)
    }

    pub(crate) fn everyones_work(&self) -> Ref<'_, work::State> {
        read_of(&self.work)
    }

    pub(crate) fn work_shown(&self) -> &Told<work::State> {
        match self.work_page() {
            Some(work::Page::Agents(_)) if self.one_agents_work.is_some() => &self.one_agents_work,
            _ => &self.work,
        }
    }

    pub(crate) fn work(&self) -> Ref<'_, work::State> {
        read_of(self.work_shown())
    }

    pub(crate) fn front(&self) -> Ref<'_, Front> {
        read_of(&self.front)
    }

    pub(crate) fn day(&self) -> Ref<'_, day::State> {
        read_of(&self.day)
    }

    pub(crate) fn record(&self) -> Ref<'_, record::State> {
        read_of(&self.record)
    }

    pub(crate) fn waits(&self) -> Ref<'_, Waits> {
        read_of(&self.waits)
    }

    pub(crate) fn detail(&self) -> Ref<'_, Detailed> {
        read_of(&self.detail)
    }

    pub(crate) fn usage(&self) -> Ref<'_, usage::State> {
        read_of(&self.usage)
    }

    pub(crate) fn stats(&self) -> Ref<'_, stats::State> {
        read_of(&self.stats)
    }

    pub(crate) fn walked(&self) -> Ref<'_, walked::Walked> {
        read_of(&self.walked)
    }

    pub(crate) fn offers(&self) -> Ref<'_, Offers> {
        read_of(&self.offers)
    }

    pub(crate) fn talk(&self) -> Option<Ref<'_, Talk>> {
        self.talk.as_ref().map(Entity::get)
    }

    /// The conversation open, as far as it is read.
    pub(crate) fn transcript(&self) -> Option<Ref<'_, Transcript>> {
        Ref::filter_map(self.talk()?, Talk::shown).ok()
    }
}
