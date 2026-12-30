//! The pages down the side, read a level at a time as it unfolds: a place's pages that sit under no
//! page, the newest first, and under an unfolded page every entry the workspace files there, in its
//! order.
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use hierarchy_trait::{Child, Level as Asked, Listed as Filed, Stands, Step};
use pages_contract::{PageId, PageRequest, Place};
use view::Paged;
use view::host::Page;
use view::prelude::*;

use crate::filed::{address, page_of};
use crate::{Cx, Pages};

const ROWS: u64 = 100;

/// One page of a level: its title, whether the workspace files anything under it, and whether it keeps
/// the page for the reader alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) page: PageId,
    pub(crate) title: String,
    pub(crate) holds: bool,
    pub(crate) is_kept: bool,
}

/// One entry in workspace order: a page or the address of another resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Page(Listed),
    Link(String),
}

impl Entry {
    pub(crate) fn page(&self) -> Option<PageId> {
        match self {
            Self::Page(row) => Some(row.page),
            Self::Link(_) => None,
        }
    }
}

pub(crate) type Level = Paged<Entry, Pages>;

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
        rows.find_map(|entry| match entry {
            Entry::Page(row) if row.page == page => Some(row.title.as_str()),
            _ => None,
        })
    }

    pub(crate) fn links<'a>(&'a self, chain: &'a str) -> impl Iterator<Item = String> + 'a {
        let entries = self.under.values().flat_map(Level::rows);
        entries.filter_map(move |entry| match entry {
            Entry::Page(_) => None,
            Entry::Link(address) => ducklink::on_chain(chain, address),
        })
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

fn addressed(pages: impl Iterator<Item = PageId>) -> (Vec<PageId>, Vec<String>) {
    pages
        .filter_map(|page| Some((page, address(page)?)))
        .unzip()
}

fn those(pages: Vec<PageId>, are: impl IntoIterator<Item = bool>) -> BTreeSet<PageId> {
    let told = pages.into_iter().zip(are);
    told.filter_map(|(page, is)| is.then_some(page)).collect()
}

async fn holding(host: &Host, pages: &[PageId]) -> Result<BTreeSet<PageId>, Error> {
    let (pages, addresses) = addressed(pages.iter().copied());
    if addresses.is_empty() {
        return Ok(BTreeSet::new());
    }
    let under = addresses.into_iter().map(Child::Resource);
    let asked = hierarchy_trait::ask::Beneath {
        levels: under.map(Asked::Under).collect(),
        page: PageRequest::first(1),
    };
    let levels = filed(host.query(asked)).await?;
    Ok(those(
        pages,
        levels.iter().map(|level| !level.items.is_empty()),
    ))
}

pub(crate) async fn kept(host: &Host, pages: &[PageId]) -> Result<BTreeSet<PageId>, Error> {
    let (pages, addresses) = addressed(pages.iter().copied());
    if addresses.is_empty() {
        return Ok(BTreeSet::new());
    }
    let asked = hierarchy_trait::ask::Kept { addresses };
    let keepers = filed(host.query(asked)).await?;
    Ok(those(pages, keepers.iter().map(Option::is_some)))
}

async fn page_rows(
    host: &Host,
    pages: &[PageId],
) -> Result<impl Fn(PageId, String) -> Entry + use<>, Error> {
    let (holding, kept) = futures::try_join!(holding(host, pages), kept(host, pages))?;
    Ok(move |page, title| {
        Entry::Page(Listed {
            page,
            title,
            holds: holding.contains(&page),
            is_kept: kept.contains(&page),
        })
    })
}

async fn top(host: Host, place: Place, after: Option<Vec<u8>>) -> Result<Page<Entry>, Error> {
    let asked = pages_contract::ask::Titles {
        place,
        list: PageRequest::resume(after, ROWS),
    };
    let titled = host.query(asked).await?;
    let (pages, addresses) = addressed(titled.items.iter().map(|titled| titled.page));
    let stands = match addresses.is_empty() {
        true => Vec::new(),
        false => {
            let children = addresses.into_iter().map(Child::Resource).collect();
            let asked = hierarchy_trait::ask::Located { children };
            filed(host.query(asked)).await?
        }
    };
    let is_under_a_page = |stands: &Stands| match stands {
        Stands::At(sits) => match sits.within.last() {
            Some(Step::Resource(above)) => page_of(above).is_some(),
            _ => false,
        },
        Stands::Loose | Stands::Nowhere => false,
    };
    let under_a_page: BTreeSet<PageId> = (pages.into_iter().zip(stands))
        .filter(|(_, stands)| is_under_a_page(stands))
        .map(|(page, _)| page)
        .collect();
    let mut top = titled.items;
    top.retain(|row| !under_a_page.contains(&row.page));
    let pages: Vec<_> = top.iter().map(|row| row.page).collect();
    let page = page_rows(&host, &pages).await?;
    let rows = top.into_iter().map(|row| page(row.page, row.title));
    Ok((rows.collect(), titled.next))
}

async fn under(host: Host, above: PageId, after: Option<Vec<u8>>) -> Result<Page<Entry>, Error> {
    let Some(above) = address(above) else {
        return Ok((Vec::new(), None));
    };
    let asked = hierarchy_trait::ask::Beneath {
        levels: vec![Asked::Under(Child::Resource(above))],
        page: PageRequest::resume(after, ROWS),
    };
    let Some(level) = host.query(asked).await?.into_iter().next() else {
        return Ok((Vec::new(), None));
    };
    let filed = level.items.into_iter().filter_map(|filed| match filed {
        Filed::Resource(address) => Some(address),
        Filed::Folder(_) => None,
    });
    let filed: Vec<String> = filed.collect();
    let pages: Vec<PageId> = filed
        .iter()
        .filter_map(|address| page_of(address))
        .collect();
    let (mut titles, page) = futures::try_join!(titles(&host, &pages), page_rows(&host, &pages))?;
    let rows = filed.into_iter().map(|address| match page_of(&address) {
        Some(id) => page(id, titles.remove(&id).unwrap_or_default()),
        None => Entry::Link(address),
    });
    Ok((rows.collect(), level.next))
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
        self.settle_labels(cx);
    }
}
