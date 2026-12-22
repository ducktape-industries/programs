//! Each place's pages as a reader holds them: the place read whole, in id order, then the pages a
//! block of pages wrote read alone and put in place, one read at a time. What was read stays until
//! a read replaces it. Which page sits under which is the workspace's (`filed.rs`).
use std::collections::BTreeSet;

use pages_contract::{Listed, PageId, Place};
use view::prelude::*;

pub(crate) struct Held {
    pub(crate) place: Place,
    listed: Option<Result<Vec<Listed>, Error>>,
    whole_owed: bool,
    owed: BTreeSet<PageId>,
    reading: bool,
}

/// What of a place is read: all of it, or the pages a block wrote.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    Whole,
    Pages(Vec<PageId>),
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
            whole_owed: false,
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

    pub(crate) fn every(&mut self) -> Option<Asked> {
        self.whole_owed = true;
        self.next()
    }

    pub(crate) fn heard(&mut self, pages: &BTreeSet<PageId>) -> Option<Asked> {
        self.owed.extend(pages);
        self.next()
    }

    /// `asked` as it was read: whether the place shows otherwise now, and what is read next. A
    /// refused read is owed again, for the next block or the next reopened feed to ask.
    pub(crate) fn landed(
        &mut self,
        asked: Asked,
        read: Result<Vec<Listed>, Error>,
    ) -> (bool, Option<Asked>) {
        self.reading = false;
        let held = self.listed.as_mut().and_then(|listed| listed.as_mut().ok());
        let moved = match (asked, read, held) {
            (Asked::Whole, Ok(mut read), held) => {
                read.sort_by_key(|listed| listed.page.id);
                let moved = held.is_none_or(|held| *held != read);
                self.listed = Some(Ok(read));
                moved
            }
            (Asked::Pages(asked), Ok(read), Some(held)) => put(held, &asked, read),
            (Asked::Pages(_), Ok(_), None) => false,
            (Asked::Whole, Err(refusal), held) => {
                self.whole_owed = true;
                let nothing_held = held.is_none();
                if nothing_held {
                    self.listed = Some(Err(refusal));
                }
                return (nothing_held, None);
            }
            (Asked::Pages(asked), Err(_), _) => {
                self.owed.extend(asked);
                return (false, None);
            }
        };
        (moved, self.next())
    }

    fn next(&mut self) -> Option<Asked> {
        if self.reading {
            return None;
        }
        let asked = if std::mem::take(&mut self.whole_owed) {
            self.owed.clear();
            Asked::Whole
        } else {
            let held = matches!(self.listed, Some(Ok(_)));
            let owed = Some(&mut self.owed).filter(|owed| held & !owed.is_empty())?;
            Asked::Pages(std::mem::take(owed).into_iter().collect())
        };
        self.reading = true;
        Some(asked)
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

pub(crate) async fn read(host: Host, place: Place, asked: Asked) -> Result<Vec<Listed>, Error> {
    let page = |after| pages_contract::PageRequest {
        after,
        ..pages_contract::PageRequest::every()
    };
    match asked {
        Asked::Whole => {
            host.query_all(|after| pages_contract::ask::Placed {
                place: place.clone(),
                list: page(after),
            })
            .await
        }
        Asked::Pages(asked) => {
            host.query_all(|after| pages_contract::ask::PagesOf {
                place: place.clone(),
                pages: asked.clone(),
                list: page(after),
            })
            .await
        }
    }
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

    fn held_of(pages: Vec<Listed>) -> Held {
        let mut held = Held::new(Place::Shared);
        assert_eq!(held.every(), Some(Asked::Whole));
        assert_eq!(held.landed(Asked::Whole, Ok(pages)), (true, None));
        held
    }

    fn refused() -> Result<Vec<Listed>, Error> {
        Err(Error::new(view::methods::refusal::NODE_FAILED, "no node"))
    }

    #[test]
    fn a_page_read_alone_stands_in_id_order_and_one_not_read_is_gone() {
        let mut held = held_of(vec![listed(3), listed(1)]);
        assert_eq!(ids(&held), [1, 3]);
        let asked = held.heard(&BTreeSet::from([4, 3])).unwrap();
        assert_eq!(asked, Asked::Pages(vec![3, 4]));
        assert_eq!(held.heard(&BTreeSet::from([1])), None, "one read at a time");
        let (moved, next) = held.landed(asked, Ok(vec![listed(4)]));
        assert!(moved);
        let meanwhile = Asked::Pages(vec![1]);
        assert_eq!(
            next,
            Some(meanwhile.clone()),
            "what a block wrote meanwhile"
        );
        assert_eq!(ids(&held), [1, 4], "3 was not read: it is gone");
        let (moved, _) = held.landed(meanwhile, Ok(vec![listed(1)]));
        assert!(!moved, "the same page moves nothing");
    }

    #[test]
    fn a_place_read_again_stands_until_the_read_lands_and_a_refusal_leaves_it() {
        let mut held = held_of(vec![listed(1)]);
        assert_eq!(held.every(), Some(Asked::Whole));
        assert_eq!(ids(&held), [1], "read again, it still stands");
        assert_eq!(held.landed(Asked::Whole, refused()), (false, None));
        assert_eq!(ids(&held), [1], "a refusal leaves what was read");
        let again = held.heard(&BTreeSet::from([2]));
        assert_eq!(again, Some(Asked::Whole), "the refused read is owed");
        let read = Ok(vec![listed(1), listed(2)]);
        assert_eq!(held.landed(Asked::Whole, read), (true, None));
        assert_eq!(ids(&held), [1, 2]);
    }

    #[test]
    fn a_place_never_read_shows_why() {
        let mut held = Held::new(Place::Shared);
        assert_eq!(held.every(), Some(Asked::Whole));
        assert_eq!(held.landed(Asked::Whole, refused()), (true, None));
        assert!(matches!(held.listed(), Some(Err(_))));
    }
}
