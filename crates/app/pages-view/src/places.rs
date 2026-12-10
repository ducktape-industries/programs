//! Each place's pages as a reader holds them: read whole once, each with its spot among its
//! siblings, then the pages a block of pages wrote read alone and put in place, one read at a time.
use std::collections::BTreeSet;

use pages::{PageId, Place, Spot};
use view::prelude::*;

use crate::store::{self, Found};

pub(crate) struct Held {
    pub(crate) place: Place,
    spots: Option<Result<Vec<Spot>, Error>>,
    owed: BTreeSet<PageId>,
    reading: bool,
}

impl Default for Held {
    fn default() -> Held {
        Held::new(Place::Shared)
    }
}

impl Held {
    pub(crate) fn new(place: Place) -> Held {
        Held {
            place,
            spots: None,
            owed: BTreeSet::new(),
            reading: false,
        }
    }

    pub(crate) fn found(&self) -> Option<Result<Vec<Found>, Error>> {
        Some(match self.spots.as_ref()? {
            Ok(spots) => {
                let listed = spots.iter().map(|spot| spot.listed.clone()).collect();
                Ok(store::in_reading_order(listed))
            }
            Err(refusal) => Err(refusal.clone()),
        })
    }

    pub(crate) fn whole(&mut self, read: Result<Vec<Spot>, Error>) -> Option<Vec<PageId>> {
        self.spots = Some(read.map(|mut spots| {
            spots.sort_by(|one, other| at(one).cmp(&at(other)));
            spots
        }));
        self.next()
    }

    pub(crate) fn heard(&mut self, pages: &BTreeSet<PageId>) -> Option<Vec<PageId>> {
        self.owed.extend(pages);
        self.next()
    }

    pub(crate) fn landed(
        &mut self,
        asked: Vec<PageId>,
        read: Result<Vec<Spot>, Error>,
    ) -> (bool, Option<Vec<PageId>>) {
        self.reading = false;
        let moved = match (read, self.spots.as_mut()) {
            (Ok(read), Some(Ok(spots))) => put(spots, &asked, read),
            (Ok(_), _) => false,
            (Err(_), _) => {
                self.owed.extend(asked);
                return (false, None);
            }
        };
        (moved, self.next())
    }

    fn next(&mut self) -> Option<Vec<PageId>> {
        let held = matches!(self.spots, Some(Ok(_)));
        let nothing_to_read_now = !held || self.reading || self.owed.is_empty();
        if nothing_to_read_now {
            return None;
        }
        self.reading = true;
        Some(std::mem::take(&mut self.owed).into_iter().collect())
    }
}

fn at(spot: &Spot) -> (Option<PageId>, &[u8]) {
    (spot.listed.page.parent, spot.pos.as_slice())
}

fn put(spots: &mut Vec<Spot>, asked: &[PageId], read: Vec<Spot>) -> bool {
    let before = spots.clone();
    let read_ids: BTreeSet<PageId> = read.iter().map(|spot| spot.listed.page.id).collect();
    let mut gone: BTreeSet<PageId> = (asked.iter().copied())
        .filter(|page| !read_ids.contains(page))
        .collect();
    loop {
        let under: Vec<PageId> = (spots.iter())
            .filter(|spot| (spot.listed.page.parent).is_some_and(|parent| gone.contains(&parent)))
            .map(|spot| spot.listed.page.id)
            .filter(|page| !gone.contains(page))
            .collect();
        if under.is_empty() {
            break;
        }
        gone.extend(under);
    }
    spots.retain(|spot| {
        let page = spot.listed.page.id;
        !gone.contains(&page) && !read_ids.contains(&page)
    });
    for spot in read {
        let place = spots.partition_point(|held| at(held) < at(&spot));
        spots.insert(place, spot);
    }
    *spots != before
}

pub(crate) async fn whole(host: Host, place: Place) -> Result<Vec<Spot>, Error> {
    host.query_all(|after| pages::ask::Spots {
        place: place.clone(),
        list: pages::PageRequest {
            after,
            ..pages::PageRequest::every()
        },
    })
    .await
}

pub(crate) async fn spots_of(
    host: Host,
    place: Place,
    asked: Vec<PageId>,
) -> Result<Vec<Spot>, Error> {
    host.query_all(|after| pages::ask::SpotsOf {
        place: place.clone(),
        pages: asked.clone(),
        list: pages::PageRequest {
            after,
            ..pages::PageRequest::every()
        },
    })
    .await
}

#[cfg(test)]
mod tests {
    use pages::{Listed, Page};

    use super::*;

    fn spot(page: PageId, parent: Option<PageId>, pos: u8) -> Spot {
        let page = Page {
            id: page,
            place: Place::Shared,
            parent,
            by: 15,
            made: 3,
            seq: 0,
        };
        Spot {
            listed: Listed {
                page,
                title: String::new(),
            },
            pos: vec![pos],
        }
    }

    fn ids(held: &Held) -> Vec<PageId> {
        let found = held.found().unwrap().unwrap();
        found.iter().map(|found| found.page).collect()
    }

    #[test]
    fn a_page_read_alone_stands_at_its_spot_and_one_gone_takes_the_pages_under_it() {
        let mut held = Held::new(Place::Shared);
        let whole = vec![spot(1, None, 1), spot(2, None, 2), spot(3, Some(1), 1)];
        assert_eq!(held.whole(Ok(whole)), None);
        assert_eq!(ids(&held), [1, 3, 2]);
        let asked = held.heard(&BTreeSet::from([4, 2]));
        assert_eq!(asked, Some(vec![2, 4]));
        assert_eq!(held.heard(&BTreeSet::from([1])), None, "one read at a time");
        let read = vec![spot(4, None, 0), spot(2, Some(1), 0)];
        let (moved, next) = held.landed(vec![2, 4], Ok(read));
        assert!(moved);
        assert_eq!(
            next,
            Some(vec![1]),
            "what a block wrote meanwhile is read next"
        );
        assert_eq!(ids(&held), [4, 1, 2, 3]);
        let (moved, next) = held.landed(vec![1], Ok(Vec::new()));
        assert!(moved && next.is_none());
        assert_eq!(ids(&held), [4], "a page gone takes the pages under it");
        assert_eq!(held.heard(&BTreeSet::from([4])), Some(vec![4]));
        let (moved, _) = held.landed(vec![4], Ok(vec![spot(4, None, 0)]));
        assert!(!moved, "the same page moves nothing");
    }
}
