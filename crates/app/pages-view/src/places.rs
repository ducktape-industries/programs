//! Each place's pages as a reader holds them: the place read whole once, in id order, then the pages
//! a block of pages wrote read alone and put in place, one read at a time. Which page sits under
//! which is the workspace's (`filed.rs`).
use std::collections::BTreeSet;

use pages::{Listed, PageId, Place};
use view::prelude::*;

pub(crate) struct Held {
    pub(crate) place: Place,
    listed: Option<Result<Vec<Listed>, Error>>,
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
            listed: None,
            owed: BTreeSet::new(),
            reading: false,
        }
    }

    pub(crate) fn listed(&self) -> Option<Result<&[Listed], Error>> {
        Some(match self.listed.as_ref()? {
            Ok(listed) => Ok(listed.as_slice()),
            Err(refusal) => Err(refusal.clone()),
        })
    }

    pub(crate) fn whole(&mut self, read: Result<Vec<Listed>, Error>) -> Option<Vec<PageId>> {
        self.listed = Some(read.map(|mut listed| {
            listed.sort_by_key(|listed| listed.page.id);
            listed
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
        read: Result<Vec<Listed>, Error>,
    ) -> (bool, Option<Vec<PageId>>) {
        self.reading = false;
        let moved = match (read, self.listed.as_mut()) {
            (Ok(read), Some(Ok(listed))) => put(listed, &asked, read),
            (Ok(_), _) => false,
            (Err(_), _) => {
                self.owed.extend(asked);
                return (false, None);
            }
        };
        (moved, self.next())
    }

    fn next(&mut self) -> Option<Vec<PageId>> {
        let held = matches!(self.listed, Some(Ok(_)));
        let nothing_to_read_now = !held || self.reading || self.owed.is_empty();
        if nothing_to_read_now {
            return None;
        }
        self.reading = true;
        Some(std::mem::take(&mut self.owed).into_iter().collect())
    }
}

// The pages `asked` as `read` has them: each read one in its place by id, each asked one not read
// gone.
fn put(listed: &mut Vec<Listed>, asked: &[PageId], read: Vec<Listed>) -> bool {
    let before = listed.clone();
    listed.retain(|held| !asked.contains(&held.page.id));
    for page in read {
        let at = listed.partition_point(|held| held.page.id < page.page.id);
        listed.insert(at, page);
    }
    *listed != before
}

pub(crate) async fn whole(host: Host, place: Place) -> Result<Vec<Listed>, Error> {
    host.query_all(|after| pages::ask::Placed {
        place: place.clone(),
        list: pages::PageRequest {
            after,
            ..pages::PageRequest::every()
        },
    })
    .await
}

pub(crate) async fn listed_of(
    host: Host,
    place: Place,
    asked: Vec<PageId>,
) -> Result<Vec<Listed>, Error> {
    host.query_all(|after| pages::ask::PagesOf {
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
    use pages::Page;

    use super::*;

    fn listed(page: PageId) -> Listed {
        let page = Page {
            id: page,
            place: Place::Shared,
            parent: None,
            by: 15,
            made: 3,
            seq: 0,
        };
        Listed {
            page,
            title: String::new(),
        }
    }

    fn ids(held: &Held) -> Vec<PageId> {
        let listed = held.listed().unwrap().unwrap();
        listed.iter().map(|listed| listed.page.id).collect()
    }

    #[test]
    fn a_page_read_alone_stands_in_id_order_and_one_not_read_is_gone() {
        let mut held = Held::new(Place::Shared);
        assert_eq!(held.whole(Ok(vec![listed(3), listed(1)])), None);
        assert_eq!(ids(&held), [1, 3]);
        let asked = held.heard(&BTreeSet::from([4, 3]));
        assert_eq!(asked, Some(vec![3, 4]));
        assert_eq!(held.heard(&BTreeSet::from([1])), None, "one read at a time");
        let (moved, next) = held.landed(vec![3, 4], Ok(vec![listed(4)]));
        assert!(moved);
        assert_eq!(
            next,
            Some(vec![1]),
            "what a block wrote meanwhile is read next"
        );
        assert_eq!(ids(&held), [1, 4], "3 was not read: it is gone");
        let (moved, _) = held.landed(vec![1], Ok(vec![listed(1)]));
        assert!(!moved, "the same page moves nothing");
    }
}
