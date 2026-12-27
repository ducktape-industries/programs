//! What a feed's first look brought, for a person to say that each part is right: which field of a
//! real thing each part is read from, how often the feed is read, and which room is told.
use chat_contract::RoomName;
use feeds_contract::{Feed, Op, Part, Parts, Sample, Sampled, Source, recipe};
use view::prelude::*;

use crate::{Feeds, act, words};

/// The parts a person says yes to. The number a thing is known by is the recipe's own to know.
const ASKED: [Part; 8] = [
    Part::Title,
    Part::At,
    Part::Words,
    Part::Who,
    Part::State,
    Part::Created,
    Part::Changed,
    Part::Link,
];

pub(crate) struct Draft {
    pub(crate) sample: Sample,
    /// Where the recipe the sample was read by finds each part.
    read_by: Parts,
    pub(crate) parts: Parts,
    pub(crate) name: TextField,
    pub(crate) every: u32,
    pub(crate) tells: Option<RoomName>,
    shown: usize,
}

/// A field a part may be read from: the path to it, and what it says in the thing shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct From {
    pub(crate) path: String,
    pub(crate) said: String,
}

pub(crate) fn is_a_moment(part: Part) -> bool {
    matches!(part, Part::At | Part::Created | Part::Changed)
}

impl Draft {
    pub(crate) fn of(feed: &Feed, sample: &Sample) -> Option<Self> {
        let Source::Read(address) = &feed.source else {
            return None;
        };
        let read_by = address.recipe.as_ref()?.parts.clone();
        let mut name = TextField::default();
        name.reset(match address.confirmed {
            Some(_) => feed.name.clone(),
            None => words::named_after(address),
        });
        Some(Self {
            sample: sample.clone(),
            parts: read_by.clone(),
            read_by,
            name,
            every: address.every,
            tells: None,
            shown: 0,
        })
    }

    /// The parts asked about. When a thing was made says which of a service's list is new, so whether
    /// that is read at all is the recipe's to say.
    pub(crate) fn asked(&self) -> impl Iterator<Item = Part> + '_ {
        let is_read = |part: &Part| *part != Part::Created || !self.read_by.created.is_empty();
        ASKED.into_iter().filter(is_read)
    }

    fn item(&self) -> Option<&Sampled> {
        self.sample.things.get(self.shown)
    }

    pub(crate) fn place(&self) -> String {
        words::place(self.shown, self.sample.came)
    }

    pub(crate) fn has_before(&self) -> bool {
        self.shown > 0
    }

    pub(crate) fn has_after(&self) -> bool {
        self.shown + 1 < self.sample.things.len()
    }

    /// What the thing shown says of a part as it is read now, none where the part is read from
    /// nowhere.
    pub(crate) fn says(&self, part: Part, year: u16) -> Option<String> {
        let path = self.parts.at(part);
        if path.is_empty() {
            return None;
        }
        let item = self.item()?;
        let is_the_recipes = path == self.read_by.at(part);
        let field = || item.fields.iter().find(|field| field.at == path);
        Some(match is_the_recipes {
            true => words::part(&item.thing, part, year),
            false => field().map_or_else(String::new, |field| words::field(field, year)),
        })
    }

    /// Each field a part may be read from. The recipe's own way leads where it is no single field,
    /// and an empty path is none.
    pub(crate) fn read_from(&self, part: Part, year: u16) -> Vec<From> {
        let Some(item) = self.item() else {
            return Vec::new();
        };
        let fits = |field: &&feeds_contract::Field| !is_a_moment(part) || field.when.is_some();
        let fields = item.fields.iter().filter(fits).map(|field| From {
            path: field.at.clone(),
            said: words::field(field, year),
        });
        let mut from: Vec<From> = fields.collect();
        let own = self.read_by.at(part);
        let is_among = from.iter().any(|one| one.path == own);
        if !own.is_empty() && !is_among {
            let said = words::part(&item.thing, part, year);
            let own = own.to_owned();
            from.insert(0, From { path: own, said });
        }
        if part != Part::Title {
            from.push(From {
                path: String::new(),
                said: words::IT_HAS_NONE.to_owned(),
            });
        }
        from
    }
}

impl Feeds {
    pub(crate) fn show_sampled(&mut self, further: bool, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.open.draft {
            let last = draft.sample.things.len().saturating_sub(1);
            draft.shown = match further {
                true => (draft.shown + 1).min(last),
                false => draft.shown.saturating_sub(1),
            };
        }
        cx.notify();
    }

    /// Says that each part is right, so the feed is followed, and has the room picked told of it.
    pub(crate) fn follow(&mut self, cx: &mut Context<Self>) {
        let Some((feed, draft)) = self.route.feed().zip(self.open.draft.as_ref()) else {
            return;
        };
        let op = Op::Confirm {
            feed,
            name: draft.name.text().trim().to_owned(),
            parts: draft.parts.clone(),
            every: draft.every,
        };
        let room = draft.tells.clone();
        let told = room.as_ref().map(|room| room.id.clone());
        let work = act::follow(cx.host(), feed, op, told);
        self.act(
            work,
            move |view, untold, _| {
                let untold = untold.zip(room);
                view.refused = untold.map(|(why, room)| words::not_told(&room.name, &why));
            },
            cx,
        );
    }

    /// What stands for the address in the recipe that takes it, as a person reads it.
    pub(crate) fn known_as(&self) -> Option<&recipe::Recipe> {
        self.open.address()?.recipe.as_ref()
    }
}
