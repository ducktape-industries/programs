//! What a view reads of a conversation beside its queries: a channel's roots into one page, and the
//! ids its rows keep. Each takes the asker (`|ask| host.query(ask)` in a view), so this crate links
//! no view runtime. What a resource is [`called`] is display text, not identity.
use crate::{Address, MsgRow, Name, PageRequest, PageResponse, Principal, Resource, ask};
use ::program::Error;
use std::collections::BTreeMap;
use std::future::Future;

const FIRST_NUMBER_NOBODY_COUNTED: u64 = 1_000_000_000;

/// What a person calls a resource: its kind, and its id unless a clock or a device made it up.
pub fn called(resource: &Resource) -> String {
    let number = resource.id.parse::<u64>();
    let made_up = number.is_ok_and(|number| number >= FIRST_NUMBER_NOBODY_COUNTED);
    match made_up {
        true => resource.kind.clone(),
        false => format!("{} {}", resource.kind, resource.id),
    }
}

pub use design::names::{Names, unnamed};

pub async fn roots<F: Future<Output = Result<PageResponse<MsgRow>, Error>>>(
    ask: impl Fn(ask::Roots) -> F,
    at: Address,
    viewer: Vec<Principal>,
    mut below: Option<Vec<u8>>,
    want: usize,
    per_page: u64,
) -> Result<(Vec<MsgRow>, bool), Error> {
    let mut rows = Vec::new();
    loop {
        let page = ask(ask::Roots {
            at: at.clone(),
            viewer: viewer.clone(),
            page: PageRequest {
                after: below,
                limit: Some(per_page),
            },
        })
        .await?;
        rows.extend(page.items);
        below = page.next;
        if below.is_none() || rows.len() >= want {
            break;
        }
    }
    rows.sort_by_key(|row| row.seq);
    Ok((rows, below.is_some()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    kept: BTreeMap<String, String>,
    now: BTreeMap<String, String>,
}

impl Stored {
    pub fn of(names: Vec<(String, Name)>) -> Stored {
        let mut stored = Stored::default();
        for (name, other) in names {
            match other {
                Name::StoredAs(kept) => stored.kept.insert(name, kept),
                Name::Now(now) => stored.now.insert(name, now),
            };
        }
        stored
    }

    pub fn resource(&self, resource: &Resource) -> Resource {
        let program = self
            .kept
            .get(&resource.program)
            .unwrap_or(&resource.program);
        Resource::new(program, &resource.kind, &resource.id)
    }

    pub fn address(&self, at: &Address) -> Address {
        Address::at(self.resource(&at.resource), at.anchor.clone())
    }

    pub fn program<'a>(&'a self, program: &'a str) -> &'a str {
        self.kept.get(program).map_or(program, String::as_str)
    }

    /// Every id `program` has had, its first one first.
    pub fn every_program<'a>(&'a self, program: &'a str) -> impl Iterator<Item = &'a str> {
        let first = self.program(program);
        let later = self.kept.iter().filter(move |(_, kept)| *kept == first);
        std::iter::once(first).chain(later.map(|(name, _)| name.as_str()))
    }

    pub fn current_program<'a>(&'a self, program: &'a str) -> &'a str {
        self.now.get(program).map_or(program, String::as_str)
    }
}

pub async fn stored<F: Future<Output = Result<PageResponse<(String, Name)>, Error>>>(
    ask: impl Fn(ask::Renamed) -> F,
) -> Result<Stored, Error> {
    let mut names = Vec::new();
    let mut after = None;
    loop {
        let page = ask(ask::Renamed {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
        names.extend(page.items);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    Ok(Stored::of(names))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_a_program_has_had_is_named_from_any_of_them() {
        let kept_as_rooms = || Name::StoredAs("rooms".into());
        let stored = Stored::of(vec![
            ("o/rooms".into(), kept_as_rooms()),
            ("p/rooms".into(), kept_as_rooms()),
            ("rooms".into(), Name::Now("p/rooms".into())),
            ("o/files".into(), Name::StoredAs("files".into())),
        ]);
        let had = |program: &str| {
            let every = stored.every_program(program).map(str::to_owned);
            every.collect::<Vec<_>>()
        };
        for program in ["rooms", "o/rooms", "p/rooms"] {
            assert_eq!(had(program), ["rooms", "o/rooms", "p/rooms"]);
        }
        assert_eq!(had("never/renamed"), ["never/renamed"]);
    }

    #[test]
    fn a_resource_is_called_by_its_kind_and_a_number_or_name_a_person_would_say() {
        let said = |kind: &str, id: &str| called(&Resource::new("garage/tools", kind, id));
        assert_eq!(said("task", "1952"), "task 1952");
        assert_eq!(said("change", "web:12"), "change web:12");
        assert_eq!(said("page", "1796724416"), "page");
        assert_eq!(said("page", "5284720193740219384"), "page");
    }
}
