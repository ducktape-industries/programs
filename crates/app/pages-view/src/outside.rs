//! The page shown as somebody with no account may be let at it by a link (shareable-view): only one that
//! everyone here reads, since pages shows no other outside.
use files_sealed::settings::{Seat, Shared, Sharing};
use identity_contract::ResourceAddress;
use pages_contract::{PROGRAM, PageId, discussed};
use resource_trait::{Posting, Readers};
use shareable_view::{OpenLinks, Shares, Thing, ui};
use view::prelude::*;

use crate::{Cx, Kit, Pages};

/// Under whose name the links' passwords stand among the account's own settings.
const PAGES: &str = "pages";

/// The links that open the page shown, and the settings of the reader's own devices that keep their
/// passwords, opened with the links' sheet: a page only read needs none.
#[derive(Default)]
pub(crate) struct Outside {
    links: OpenLinks,
    shared: Shared,
    seat: Option<Seat>,
    has_opened_settings: bool,
}

impl Sharing for Pages {
    fn shared(&mut self) -> &mut Shared {
        &mut self.outside.shared
    }

    fn shared_changed(&mut self, _: Vec<String>, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl Shares for Pages {
    fn links(&mut self) -> &mut OpenLinks {
        &mut self.outside.links
    }

    fn reader(&self) -> Option<u64> {
        self.me.filter(|_| !self.only_reads())
    }

    fn chain(&self) -> &str {
        &self.chain
    }

    fn keeps_passwords(&mut self, cx: &mut Context<Self>) {
        if !self.outside.has_opened_settings {
            self.open_settings(cx);
        }
    }
}

fn address(page: PageId) -> ResourceAddress {
    ResourceAddress {
        program: PROGRAM.to_owned(),
        kind: discussed::PAGE.to_owned(),
        id: page.to_string(),
    }
}

impl Pages {
    fn open_settings(&mut self, cx: Cx) {
        self.outside.has_opened_settings = true;
        let (fields, seat) = (vec![shareable_view::kept()], self.outside.seat.clone());
        if let Err(refused) = Shared::open(self, PAGES, fields, seat, cx) {
            cx.log_refused("opening the shared pages settings", &refused);
        }
    }

    pub(crate) fn seat_changed(&mut self, session: &Session, cx: Cx) {
        let seat = Seat::of(session);
        if self.outside.seat == seat {
            return;
        }
        self.outside.seat = seat;
        if self.outside.has_opened_settings {
            self.open_settings(cx);
        }
    }

    pub(crate) fn settle_outside(&mut self, cx: Cx) {
        let thing = self.shown_to_everyone();
        shareable_view::settle(self, thing, cx);
    }

    /// The page shown, where everyone here is known to read it.
    fn shown_to_everyone(&self) -> Option<Thing> {
        let doc = self.doc.as_ref()?;
        let access = self.open_page.access.ready()?.as_ref()?;
        let is_everyones = access.readers == Readers::Anyone;
        let is_live = access.posting != Posting::Closed;
        (is_everyones & is_live).then(|| Thing {
            place: address(doc.page.id),
            name: doc.called(),
        })
    }

    pub(crate) fn opens_outside(&self) -> bool {
        self.outside.links.has_a_thing()
    }

    pub(crate) fn shows_its_links(&self) -> bool {
        self.outside.links.is_shown()
    }

    pub(crate) fn show_its_links(&mut self, cx: Cx) {
        shareable_view::open(self, cx);
    }

    pub(crate) fn leads_to_its_links(&mut self, page: PageId, cx: Cx) {
        shareable_view::leads_to(self, address(page), cx);
    }

    fn shown<'a>(&'a self, k: &'a Kit) -> ui::Shown<'a> {
        ui::Shown {
            chain: &self.chain,
            reader: self.reader(),
            ladder: &k.ladder,
            theme: &k.theme,
        }
    }

    pub(crate) fn outside_line(&self, cx: Cx, k: &Kit) -> Option<AnyElement> {
        ui::line(&self.outside.links, self.shown(k), cx)
    }

    pub(crate) fn outside_sheet(&self, cx: Cx, k: &Kit) -> Option<AnyElement> {
        let drawn = ui::Drawn {
            links: &self.outside.links,
            shared: &self.outside.shared,
            faces: self.faces(),
            shown: self.shown(k),
        };
        ui::sheet(drawn, cx)
    }
}
