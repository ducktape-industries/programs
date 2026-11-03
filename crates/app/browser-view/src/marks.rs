//! What the reader keeps of the web beside the tabs: bookmarks, newest first, each stamped so two
//! copies of them merge, and the zoom of each site zoomed.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

const ZOOMS: [u16; 17] = [
    25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500,
];

/// A bookmark: a page, its title, its stamp, and whether it is kept; a removed one stays so its
/// removal merges.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub(crate) struct Bookmark {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) stamp: u64,
    pub(crate) kept: bool,
}

/// One site's zoom, in percent of the page's own size.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub(crate) struct SiteZoom {
    pub(crate) site: String,
    pub(crate) percent: u16,
}

/// A step of a site's zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZoomStep {
    In,
    Out,
    Reset,
}

/// The bookmarks, newest first, the zoomed sites, and the newest stamp given or seen.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub(crate) struct Marks {
    pub(crate) bookmarks: Vec<Bookmark>,
    pub(crate) zooms: Vec<SiteZoom>,
    pub(crate) stamp: u64,
}

impl Marks {
    pub(crate) fn marked(&self, url: &str) -> bool {
        self.bookmarks
            .iter()
            .any(|bookmark| bookmark.kept && bookmark.url == url)
    }

    pub(crate) fn pinned(&self) -> impl Iterator<Item = &Bookmark> {
        self.bookmarks.iter().filter(|bookmark| bookmark.kept)
    }

    pub(crate) fn toggle(&mut self, url: &str, title: &str) {
        let kept = !self.marked(url);
        self.stamp += 1;
        self.bookmarks.retain(|bookmark| bookmark.url != url);
        self.bookmarks.insert(
            0,
            Bookmark {
                url: url.to_owned(),
                title: title.to_owned(),
                stamp: self.stamp,
                kept,
            },
        );
    }

    pub(crate) fn merge(&mut self, theirs: &[Bookmark], their_stamp: u64) {
        self.stamp = self.stamp.max(their_stamp);
        for bookmark in theirs {
            let ours = self
                .bookmarks
                .iter()
                .position(|ours| ours.url == bookmark.url);
            match ours {
                Some(at) => {
                    let ours = &self.bookmarks[at];
                    let newer = (bookmark.stamp, !bookmark.kept) > (ours.stamp, !ours.kept);
                    if newer {
                        self.bookmarks[at] = bookmark.clone();
                    }
                }
                None => self.bookmarks.push(bookmark.clone()),
            }
        }
        (self.bookmarks).sort_by_key(|bookmark| std::cmp::Reverse(bookmark.stamp));
    }

    pub(crate) fn zoom(&self, site: &str) -> u16 {
        self.zooms
            .iter()
            .find(|zoom| zoom.site == site)
            .map_or(100, |zoom| zoom.percent)
    }

    pub(crate) fn step_zoom(&mut self, site: &str, step: ZoomStep) -> u16 {
        let now = self.zoom(site);
        let percent = match step {
            ZoomStep::Reset => 100,
            ZoomStep::In => ZOOMS
                .iter()
                .copied()
                .find(|step| *step > now)
                .unwrap_or(now),
            ZoomStep::Out => (ZOOMS.iter().copied().rev())
                .find(|step| *step < now)
                .unwrap_or(now),
        };
        self.zooms.retain(|zoom| zoom.site != site);
        if percent != 100 {
            self.zooms.push(SiteZoom {
                site: site.to_owned(),
                percent,
            });
        }
        percent
    }
}
