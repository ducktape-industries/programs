//! The pages down the side, read a level at a time as it unfolds: a place's pages that sit under no
//! page, the newest first, and under an unfolded page the ones the workspace files there, in its
//! order.
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use hierarchy_contract::{Parent, Placed};
use pages_contract::{PageId, PageRequest, Place};
use view::Paged;
use view::host::Page;
use view::prelude::*;

use crate::filed::{address, page_of};
use crate::{Cx, Pages};

const ROWS: u64 = 100;

/// One page of a level: its title, and whether the workspace files anything under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) page: PageId,
    pub(crate) title: String,
    pub(crate) holds: bool,
}

pub(crate) type Level = Paged<Listed, Pages>;

/// Which level: a place's top, or the one under a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LevelAt {
    Shared,
    Mine,
    Under(PageId),
}

impl LevelAt {
    pub(crate) fn of(mine: bool, under: Option<PageId>) -> LevelAt {
        match (under, mine) {
            (Some(page), _) => LevelAt::Under(page),
            (None, true) => LevelAt::Mine,
            (None, false) => LevelAt::Shared,
        }
    }
}

/// The levels read: each place's top, and the one under each unfolded page.
#[derive(Default)]
pub(crate) struct Places {
    pub(crate) shared: Option<Level>,
    pub(crate) home: Option<Level>,
    pub(crate) under: BTreeMap<PageId, Level>,
}

impl Places {
    pub(crate) fn level(&self, at: LevelAt) -> Option<&Level> {
        match at {
            LevelAt::Shared => self.shared.as_ref(),
            LevelAt::Mine => self.home.as_ref(),
            LevelAt::Under(page) => self.under.get(&page),
        }
    }

    pub(crate) fn level_mut(&mut self, at: LevelAt) -> Option<&mut Level> {
        match at {
            LevelAt::Shared => self.shared.as_mut(),
            LevelAt::Mine => self.home.as_mut(),
            LevelAt::Under(page) => self.under.get_mut(&page),
        }
    }

    pub(crate) fn lists_pages(&self) -> bool {
        let mut tops = self.shared.iter().chain(&self.home);
        tops.any(|level| !level.rows().is_empty())
    }

    pub(crate) fn title_of(&self, page: PageId) -> Option<&str> {
        let tops = self.shared.iter().chain(&self.home);
        let mut rows = tops.chain(self.under.values()).flat_map(Level::rows);
        let row = rows.find(|row| row.page == page)?;
        Some(&row.title)
    }

    fn levels_mut(&mut self) -> impl Iterator<Item = &mut Level> {
        let tops = self.shared.iter_mut().chain(&mut self.home);
        tops.chain(self.under.values_mut())
    }
}

async fn filed<T: Default>(asked: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    match asked.await {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Ok(T::default()),
        answer => answer,
    }
}

pub(crate) async fn titles(
    host: &Host,
    pages: &[PageId],
) -> Result<BTreeMap<PageId, String>, Error> {
    if pages.is_empty() {
        return Ok(BTreeMap::new());
    }
    let asked = store::labels::LinkPreviews {
        paths: pages.iter().map(|page| vec![page.to_string()]).collect(),
        page: PageRequest::first(pages.len() as u64),
    };
    let labels = host.query(pages_contract::ask::LinkPreviews(asked)).await?;
    let titled = labels.items.into_iter().filter_map(|(path, title)| {
        let page = path.first()?.parse().ok()?;
        Some((page, title?))
    });
    Ok(titled.collect())
}

async fn listed(host: &Host, titled: Vec<(PageId, String)>) -> Result<Vec<Listed>, Error> {
    let addresses: Vec<String> = (titled.iter())
        .filter_map(|(page, _)| address(*page))
        .collect();
    let holding: BTreeSet<PageId> = match addresses.is_empty() {
        true => BTreeSet::new(),
        false => {
            let asked = hierarchy_contract::ask::Holds { addresses };
            let holds = filed(host.query(asked)).await?.into_iter();
            let holding = holds.filter(|(_, holds)| *holds);
            holding
                .filter_map(|(address, _)| page_of(&address))
                .collect()
        }
    };
    let row = |(page, title)| Listed {
        page,
        title,
        holds: holding.contains(&page),
    };
    Ok(titled.into_iter().map(row).collect())
}

async fn top(host: Host, place: Place, after: Option<Vec<u8>>) -> Result<Page<Listed>, Error> {
    let asked = pages_contract::ask::Titles {
        place,
        list: PageRequest::resume(after, ROWS),
    };
    let titled = host.query(asked).await?;
    let addresses: Vec<String> = (titled.items.iter())
        .filter_map(|titled| address(titled.page))
        .collect();
    let placings = match addresses.is_empty() {
        true => Vec::new(),
        false => {
            let asked = hierarchy_contract::ask::Where { addresses };
            filed(host.query(asked)).await?
        }
    };
    let under_a_page: BTreeSet<PageId> = (placings.iter())
        .filter(|(_, parent)| match parent {
            Some(Parent::Entry(above)) => page_of(above).is_some(),
            _ => false,
        })
        .filter_map(|(address, _)| page_of(address))
        .collect();
    let rows = (titled.items.into_iter())
        .filter(|titled| !under_a_page.contains(&titled.page))
        .map(|titled| (titled.page, titled.title));
    Ok((listed(&host, rows.collect()).await?, titled.next))
}

async fn under(host: Host, above: PageId, after: Option<Vec<u8>>) -> Result<Page<Listed>, Error> {
    let Some(above) = address(above) else {
        return Ok((Vec::new(), None));
    };
    let asked = hierarchy_contract::ask::Level {
        parent: Parent::Entry(above),
        page: PageRequest::resume(after, ROWS),
    };
    let level = host.query(asked).await?;
    let pages: Vec<PageId> = (level.items.iter())
        .filter_map(|placed| match placed {
            Placed::Entry(entry) => page_of(&entry.address),
            Placed::Folder(_) => None,
        })
        .collect();
    let mut titles = titles(&host, &pages).await?;
    let rows = (pages.into_iter()).map(|page| (page, titles.remove(&page).unwrap_or_default()));
    Ok((listed(&host, rows.collect()).await?, level.next))
}

impl Pages {
    pub(crate) fn settle_side(&mut self, cx: Cx) {
        let shows = self.doc.is_none() & self.opening.is_none();
        if !shows {
            return;
        }
        self.unfold_pending(cx);
        if self.places.shared.is_none() {
            let shared = Paged::new(
                |reading, after| top(reading.host(), Place::Shared, after),
                |view: &mut Pages| view.places.shared.as_mut(),
                cx,
            );
            self.places.shared = Some(shared);
        }
        let home = self.home().filter(|_| self.places.home.is_none());
        if let Some(home) = home {
            let mine = Paged::new(
                move |reading, after| top(reading.host(), home.clone(), after),
                |view: &mut Pages| view.places.home.as_mut(),
                cx,
            );
            self.places.home = Some(mine);
        }
        self.settle_removed(cx);
        let open = self.open_pages();
        self.places.under.retain(|page, _| open.contains(page));
        self.moves_read();
        for page in open {
            if self.places.under.contains_key(&page) {
                continue;
            }
            let level = Paged::new(
                move |reading, after| under(reading.host(), page, after),
                move |view: &mut Pages| view.places.under.get_mut(&page),
                cx,
            );
            self.places.under.insert(page, level);
        }
        let shows_none = |level: &&mut Level| level.rows().is_empty() & level.goes_on();
        for level in self.places.levels_mut().filter(shows_none) {
            level.show(0..1);
        }
    }
}
