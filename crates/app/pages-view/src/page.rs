//! The open page against the pages program: follows the session, links, the program and the
//! chain's heads; lists each place's pages, opens and makes them, sends what the page shows as one
//! edit at a time, and hears what lands on it.
use pages::{Event, PageId, Place, Since};
use view::Pushed;
use view::methods::{ChainHeads, Submitted};
use view::prelude::*;
use view::wire::{Mark, TextMark, TextRange};

use crate::block::Kind;
use crate::doc::Doc;
use crate::edit::{Landing, Target};
use crate::inline::Inline;
use crate::store::{self, Found};
use crate::sync::Sync;
use crate::{Making, Pages, Saving, words};

impl Pages {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.open_link(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(place, cx),
        );
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refusal) => cx.log_refused("the host's item asks", &refusal),
        })
        .detach();
        cx.follow::<view::methods::WatchCreateAsks>((), |view, ask, cx| match ask {
            Ok(ask) => view.create_asked(ask, cx),
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's create asks", &refused),
        })
        .detach();
        cx.follow::<view::methods::WatchActAsks>((), |view, ask, cx| match ask {
            Ok(ask) => view.act_asked(ask, cx),
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's act asks", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => {
                view.make_head(head.height, cx);
                view.head(head.height, cx)
            }
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<pages::Pages>>((), |view, change, cx| match change {
            Ok(Some(change)) => view.pages_written(&change, cx),
            Ok(None) => {
                view.read_tree(cx);
                view.read_editing(cx);
            }
            Err(refusal) => cx.log_refused("pages' changes", &refusal),
        })
        .detach();
        cx.follow::<Changes<conversations::Conversations>>((), |view, change, cx| match change {
            Ok(Some(change)) => {
                view.renames_written(&change, cx);
                view.parts_written(&change, cx)
            }
            Ok(None) => view.read_parts(cx),
            Err(refusal) => cx.log_refused("conversations' changes", &refusal),
        })
        .detach();
        cx.follow::<Changes<harness::Harness>>((), |view, change, cx| match change {
            Ok(Some(change)) => view.harness_written(&change, cx),
            Ok(None) => view.read_working(cx),
            Err(refusal) => cx.log_refused("harness' changes", &refusal),
        })
        .detach();
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        self.chain = session.chain_id;
        if session.account == self.me {
            return cx.notify();
        }
        self.me = session.account;
        self.my_name = None;
        if let Some(me) = self.me {
            let read = store::name(cx.host(), me);
            cx.land(read, |view, name, cx| {
                view.my_name = name.ok().flatten();
                cx.notify();
            })
            .detach();
        }
        self.read_tree(cx);
        self.read_discussion(cx);
        self.read_cursor(cx);
        cx.notify();
    }

    pub(crate) fn home(&self) -> Option<Place> {
        self.me.map(Place::Home)
    }

    pub(crate) fn read_tree(&mut self, cx: &mut Context<Self>) {
        self.read_place(Place::Shared, cx);
        self.places.1 = None;
        if let Some(home) = self.home() {
            self.read_place(home, cx);
        }
    }

    fn read_place(&mut self, place: Place, cx: &mut Context<Self>) {
        let held = crate::places::Held::new(place.clone());
        match place {
            Place::Shared => self.places.0 = held,
            Place::Home(_) => self.places.1 = Some(held),
        }
        let read = crate::places::whole(cx.host(), place.clone());
        cx.land(read, move |view, read, cx| {
            let Some(held) = view.place_mut(&place) else {
                return;
            };
            let next = held.whole(read);
            view.place_moved(&place, cx);
            if let Some(next) = next {
                view.read_spots(place, next, cx);
            }
        })
        .detach();
    }

    fn place_mut(&mut self, place: &Place) -> Option<&mut crate::places::Held> {
        let held = match place {
            Place::Shared => Some(&mut self.places.0),
            Place::Home(_) => self.places.1.as_mut(),
        };
        held.filter(|held| held.place == *place)
    }

    pub(crate) fn pages_written(&mut self, change: &view::methods::Change, cx: &mut Context<Self>) {
        let pages = pages::written::pages(&change.keys);
        if !pages.is_empty() {
            let home = self.places.1.as_ref().map(|held| held.place.clone());
            for place in std::iter::once(self.places.0.place.clone()).chain(home) {
                let next = self.place_mut(&place).and_then(|held| held.heard(&pages));
                if let Some(next) = next {
                    self.read_spots(place, next, cx);
                }
            }
        }
        self.editing_written(change, cx);
    }

    fn read_spots(&mut self, place: Place, asked: Vec<PageId>, cx: &mut Context<Self>) {
        let read = crate::places::listed_of(cx.host(), place.clone(), asked.clone());
        cx.land(read, move |view, read, cx| {
            if let Err(refusal) = &read {
                cx.log_refused("the pages a block wrote", refusal);
            }
            let Some(held) = view.place_mut(&place) else {
                return;
            };
            let (moved, next) = held.landed(asked, read);
            if moved {
                view.place_moved(&place, cx);
            }
            if let Some(next) = next {
                view.read_spots(place, next, cx);
            }
        })
        .detach();
    }

    fn place_moved(&mut self, _place: &Place, cx: &mut Context<Self>) {
        self.settle_filed(cx);
        self.tree_moved(cx);
    }

    // Each place's tree drawn again from its pages and where the workspace files them.
    pub(crate) fn tree_moved(&mut self, cx: &mut Context<Self>) {
        if let Some(shared) = self.tree_of(&self.places.0) {
            self.shared = shared;
        }
        let mine = self.places.1.as_ref().and_then(|held| self.tree_of(held));
        if let Some(mine) = mine {
            self.mine = mine;
        }
        self.unfold_pending();
        self.settle_orders(cx);
        cx.notify();
    }

    fn tree_of(&self, held: &crate::places::Held) -> Option<Loadable<Vec<store::Found>>> {
        Some(match held.listed()? {
            Ok(listed) => Loadable::Ready(store::in_reading_order(
                listed,
                |page| self.parent_of(page),
                |page| self.order_of(page),
            )),
            Err(refusal) => Loadable::Failed(refusal),
        })
    }

    fn stand_page_row(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            self.page_row = None;
            return;
        };
        let standing =
            (self.page_row.as_ref()).is_some_and(|held| held.asks(pages::ask::Page { page }));
        if standing {
            return;
        }
        let row = cx.watch(
            pages::ask::Page { page },
            move |view, pushed, cx| match pushed {
                Pushed::Answer(row) => {
                    let held = view.doc.as_ref().filter(|doc| doc.page.id == page);
                    let moved = held
                        .zip(row)
                        .is_some_and(|(doc, row)| row.seq > doc.sync.seq);
                    if moved {
                        view.pages_moved(cx);
                    }
                }
                Pushed::Refused(refusal) => cx.log_refused("the page", &refusal),
                Pushed::Moved | Pushed::Ended(_) => view.pages_moved(cx),
            },
        );
        self.page_row = Some(row);
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
        let kept = store::kept_names(cx.host());
        cx.land(kept, |view, kept, cx| {
            let Ok(Some((names, roster))) = kept else {
                return;
            };
            if view.roster.heard() {
                return;
            }
            view.names = names;
            view.roster = roster;
            cx.notify();
        })
        .detach();
        let read = store::names(cx.host());
        cx.land(read, |view, names, cx| {
            if let Ok((names, roster)) = names {
                view.names = names;
                view.roster = roster;
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn found(&self) -> Vec<Found> {
        let listed = |tree: &Loadable<Vec<Found>>| tree.ready().cloned().unwrap_or_default();
        let mut found = listed(&self.shared);
        found.extend(listed(&self.mine));
        found
    }

    fn open_link(&mut self, route: &str, cx: &mut Context<Self>) {
        if let Some(target) = target_of_route(route) {
            let returned = false;
            self.reach(Landing { target, returned }, cx);
        }
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        let page = String::from_utf8(place).ok();
        match page.and_then(|page| page.parse().ok()) {
            Some(page) => {
                let (target, returned) = (Target::Page(page), true);
                self.reach(Landing { target, returned }, cx);
            }
            None => {
                self.visits.returned();
                self.close(cx);
            }
        }
    }

    pub(crate) fn landed(&mut self, landing: Landing) {
        match landing.returned {
            true => self.visits.returned(),
            false => self.visits.routed(),
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => self.close(cx),
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let place = (self.doc.as_ref()).map(|doc| doc.page.id.to_string().into_bytes());
        let depth = usize::from(place.is_some());
        self.visits.settle(depth, place.unwrap_or_default(), cx);
        let showing = self.doc.as_ref().map(|doc| {
            let title = crate::words::shown_title(&doc.title().unwrap_or_default());
            (doc.page.id.to_string(), title)
        });
        if self.showing == showing {
            return;
        }
        let (item, title) = showing.clone().unwrap_or_default();
        cx.host().notify::<view::methods::HostShowing>(item);
        cx.host().notify::<view::methods::HostTitle>(title);
        self.showing = showing;
    }

    pub(crate) fn settle_labels(&mut self, cx: &mut Context<Self>) {
        let mut links: Vec<String> = Vec::new();
        if let Some(doc) = &self.doc {
            for id in doc.order() {
                let Some(row) = doc.row(id) else {
                    continue;
                };
                let text = row.field.text();
                let bare = pages::markdown::bare_links(&text).into_iter();
                links.extend(bare.map(|range| text[range].to_owned()));
                if let crate::block::Kind::Embed { link, .. } = &row.block.kind {
                    links.push(link.clone());
                }
            }
        }
        links.extend(self.link_under.iter().map(|(_, url)| url.clone()));
        let chain = self.chain.clone();
        let one_read_for_every_link = links.len() as u64;
        self.labels.show(
            &chain,
            links,
            one_read_for_every_link,
            cx,
            |pages: &mut Pages| &mut pages.labels,
        );
    }

    pub(crate) fn title_of(&self, page: PageId) -> Option<String> {
        let found = self.found().into_iter().find(|found| found.page == page)?;
        Some(found.title)
    }

    pub(crate) fn link(&self, page: PageId) -> Option<String> {
        ducklink::mint(&self.chain, pages::PROGRAM, &[&page.to_string()])
    }

    pub(crate) fn open(&mut self, page: PageId, cx: &mut Context<Self>) {
        self.landing = None;
        self.visit(page, cx);
    }

    pub(crate) fn visit(&mut self, page: PageId, cx: &mut Context<Self>) {
        let same = self.doc.as_ref().is_some_and(|doc| doc.page.id == page);
        if same {
            return;
        }
        self.leave_page(cx);
        self.reading = Some(page);
        self.removing = false;
        self.leave_acts(page);
        self.menu = None;
        self.page_menu = None;
        self.selected.clear();
        self.talk = Default::default();
        self.history = Default::default();
        self.read_page(page, cx);
        cx.notify();
    }

    fn read_page(&mut self, page: PageId, cx: &mut Context<Self>) {
        let host = cx.host();
        let read = async move {
            let opened = store::open(host.clone(), page).await?;
            let seed = store::random(host).await?;
            Ok::<_, Error>(opened.map(|opened| (opened, seed)))
        };
        cx.land(read, move |view, read, cx| {
            let wanted = (view.reading == Some(page))
                | view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
            if !wanted {
                return;
            }
            view.reading = None;
            match read {
                Ok(Some(((row, sync), seed))) => view.opened(row, sync, seed, cx),
                Ok(None) => view.act_unread(page, words::GONE.into()),
                Err(refusal) => view.act_unread(page, design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        self.leave_page(cx);
        self.doc = None;
        self.removing = false;
        self.acting = None;
        self.kept = None;
        self.visits.replaces();
        self.focus = None;
        self.menu = None;
        self.page_menu = None;
        self.side = crate::Side::None;
        self.talk = Default::default();
        self.history = Default::default();
        self.page_row = None;
        self.cursor = None;
        cx.notify();
    }

    fn show(&mut self, doc: Doc, cx: &mut Context<Self>) {
        let page = doc.page.id;
        let landing = (self.landing).take_if(|landing| landing.target.page() == page);
        if let Some(landing) = landing {
            self.landed(landing);
        }
        self.kept = Some(doc.page.id);
        self.unfold_to(doc.page.id);
        self.focus = doc.rows.first().map(|row| row.id);
        self.doc = Some(doc);
        self.saving = Saving::Saved;
        self.read_discussion(cx);
        self.read_cursor(cx);
        self.stand_page_row(cx);
        if self.side == crate::Side::History {
            self.open_history(cx);
        }
        if let Some(landing) = landing {
            self.arrive(landing.target, cx);
        }
        self.take_act(cx);
    }

    pub(crate) fn may_remove(&self) -> bool {
        let Some(doc) = &self.doc else { return false };
        let keeper = match &doc.page.place {
            Place::Shared => doc.page.by,
            Place::Home(owner) => *owner,
        };
        self.me == Some(keeper)
    }

    pub(crate) fn remove_page(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        self.removing = false;
        let acting = self.confirmed_act(page);
        let removed = store::remove(cx.host(), page);
        cx.land(removed, move |view, removed, cx| {
            let refused = match removed {
                Ok(Submitted::Applied { .. }) => {
                    if view.doc.as_ref().is_some_and(|doc| doc.page.id == page) {
                        view.close(cx);
                    }
                    view.note = Some(words::PAGE_DELETED.into());
                    None
                }
                Ok(Submitted::Refused { refusal, .. }) => Some(design::sentence(&refusal)),
                Ok(Submitted::InDoubt { .. }) => Some(words::REMOVE_IN_DOUBT.to_owned()),
                Err(refusal) => Some(design::sentence(&refusal)),
            };
            if let Some(said) = &refused {
                view.note = Some(said.clone());
            }
            match (acting, refused) {
                (Some(acting), None) => acting.done(),
                (Some(acting), Some(said)) => acting.refused(said),
                (None, _) => {}
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn new_page(&mut self, place: Place, cx: &mut Context<Self>) {
        self.make(place, None, None, None, cx);
    }

    pub(crate) fn create_asked(&mut self, ask: view::methods::CreateAsk, cx: &mut Context<Self>) {
        let asked = view::create::Asked::new(cx.host().clone(), ask.ask);
        if ask.label != crate::PAGE {
            return;
        }
        let place = self.home().unwrap_or(Place::Shared);
        self.make(place, None, None, Some(asked), cx);
    }

    pub(crate) fn sub_page_from(&mut self, after: u64, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let (place, parent) = (doc.page.place.clone(), doc.page.id);
        self.make(place, Some(parent), Some(after), None, cx);
    }

    fn make(
        &mut self,
        place: Place,
        parent: Option<PageId>,
        after: Option<u64>,
        asked: Option<view::create::Asked>,
        cx: &mut Context<Self>,
    ) {
        let host = cx.host();
        let made = async move {
            let page = store::random(host.clone()).await? >> 1;
            let title = words::UNTITLED.to_owned();
            let answer = store::make(host, page, place, title).await?;
            Ok::<_, Error>((page, answer))
        };
        cx.land(made, move |view, made, cx| {
            match made {
                Ok((page, answer)) => view.make_submitted(page, parent.zip(after), answer, asked),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    fn make_submitted(
        &mut self,
        page: PageId,
        link: Option<(PageId, u64)>,
        answer: Submitted,
        asked: Option<view::create::Asked>,
    ) {
        match answer {
            Submitted::Applied { frame, until, .. } | Submitted::InDoubt { frame, until } => {
                self.making = Some(Making {
                    page,
                    link,
                    frame: (frame, until),
                    asked,
                });
            }
            Submitted::Refused { refusal, .. } => self.note = Some(design::sentence(&refusal)),
        }
    }

    fn make_head(&mut self, height: u64, cx: &mut Context<Self>) {
        let Some(frame) = self.making.as_ref().map(|making| making.frame) else {
            return;
        };
        let read = store::landed(cx.host(), frame.0);
        cx.land(read, move |view, landed, cx| {
            let Ok(landed) = landed else { return };
            let this_make = view.making.as_ref().filter(|making| making.frame == frame);
            let Some(made) = this_make.map(|making| making.made(landed, height)) else {
                return;
            };
            match made {
                Made::Waiting => return,
                Made::Landed => {
                    let Some(making) = view.making.take() else {
                        return;
                    };
                    let Making {
                        page, link, asked, ..
                    } = making;
                    if let Some(asked) = asked {
                        asked.made(page.to_string());
                    }
                    if let Some((parent, after)) = link {
                        view.file_under(page, parent, cx);
                        view.link_page(parent, after, page, cx);
                    }
                    match link.is_some() {
                        true => view.go(Target::Page(page), cx),
                        false => view.open(page, cx),
                    }
                }
                Made::Lost => {
                    view.making = None;
                    view.note = Some(words::NOT_MADE.into());
                }
            }
            cx.notify();
        })
        .detach();
    }

    fn link_page(&mut self, parent: PageId, after: u64, page: PageId, cx: &mut Context<Self>) {
        let Some(url) = self.link(page) else { return };
        let Some(doc) = self.doc.as_mut().filter(|doc| doc.page.id == parent) else {
            return;
        };
        let Some(row) = doc.add_after(after, Kind::Paragraph) else {
            return;
        };
        let mut link = Inline::plain(words::UNTITLED);
        link.marks.push(TextMark {
            range: TextRange::from(0..words::UNTITLED.len()),
            mark: Mark::Link(url),
        });
        if let Some(row) = doc.row_mut(row) {
            row.block.inline = link.clone();
            let mut field = view::TextField::default();
            field.reset_with(link.text, link.tokens, link.marks);
            row.field = field;
            row.asked = None;
        }
        self.save(cx);
    }

    pub(crate) fn edited(&mut self, cx: &mut Context<Self>) {
        self.saving = Saving::Edited;
        self.save(cx);
    }

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        if doc.sync.flight.is_some() {
            self.saving = Saving::Sending;
            return;
        }
        doc.next += 1;
        let tag = doc.next;
        let Some(edits) = doc.send(tag) else {
            self.saving = Saving::Saved;
            return;
        };
        self.saving = Saving::Sending;
        let page = doc.page.id;
        let send = store::edit(cx.host(), page, tag, edits);
        cx.land(send, move |view, answer, cx| {
            let Some(doc) = view.doc.as_mut().filter(|doc| doc.page.id == page) else {
                return;
            };
            let Some(flight) = doc.sync.flight.as_mut().filter(|flight| flight.tag == tag) else {
                return;
            };
            match answer {
                Ok(
                    Submitted::Applied { frame, until, .. } | Submitted::InDoubt { frame, until },
                ) => {
                    flight.frame = Some((frame, until));
                }
                Ok(Submitted::Refused {
                    frame,
                    until,
                    refusal,
                }) => {
                    flight.frame = Some((frame, until));
                    view.saving = Saving::Refused(design::sentence(&refusal));
                }
                Err(refusal) => {
                    let why = design::sentence(&refusal);
                    return view.settled(page, Ended::Refused(why), cx);
                }
            }
            view.pages_moved(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    fn opened(&mut self, row: pages::Page, sync: Sync, seed: u64, cx: &mut Context<Self>) {
        self.stale = false;
        let Some(doc) = self.doc.as_mut().filter(|doc| doc.page.id == row.id) else {
            return self.show(Doc::of(row, sync, seed >> 1), cx);
        };
        let commands = doc.reread(row, sync);
        self.pending.extend(commands);
        self.save(cx);
    }

    fn read_again(&mut self, page: PageId, cx: &mut Context<Self>) {
        let flying = self
            .doc
            .as_ref()
            .is_some_and(|doc| doc.sync.flight.is_some());
        self.stale = flying;
        if !flying {
            self.read_page(page, cx);
        }
    }

    pub(crate) fn pages_moved(&mut self, cx: &mut Context<Self>) {
        if self.doc.is_some() {
            self.read_cursor(cx);
            let follows_history =
                (self.side == crate::Side::History) | self.history.since.is_some();
            if follows_history {
                self.history_moved(cx);
            }
        }
        let Some(doc) = &self.doc else {
            return;
        };
        if self.stale {
            return;
        }
        let (page, after) = (doc.page.id, doc.sync.seq);
        let read = store::since(cx.host(), page, after);
        cx.land(read, move |view, since, cx| match since {
            Ok(Since::Events { events, more }) => view.heard(page, events, more, cx),
            Ok(Since::Behind { .. }) => view.read_again(page, cx),
            Err(refusal) => cx.log_refused("the page's edits", &refusal),
        })
        .detach();
    }

    fn heard(&mut self, page: PageId, events: Vec<Event>, more: bool, cx: &mut Context<Self>) {
        let me = self.me;
        let Some(doc) = self.doc.as_mut().filter(|doc| doc.page.id == page) else {
            return;
        };
        for event in &events {
            if event.seq <= doc.sync.seq {
                continue;
            }
            if event.seq != doc.sync.seq + 1 {
                return self.read_again(page, cx);
            }
            match doc.hear(event, me) {
                Ok(commands) => self.pending.extend(commands),
                Err(_) => return self.read_again(page, cx),
            }
        }
        let flying = doc.sync.flight.is_some();
        if more {
            self.pages_moved(cx);
        }
        if !flying {
            self.save(cx);
        }
        cx.notify();
    }

    fn head(&mut self, height: u64, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let Some((frame, until)) = doc.sync.flight.as_ref().and_then(|flight| flight.frame) else {
            return;
        };
        let page = doc.page.id;
        let read = store::landed(cx.host(), frame);
        cx.land(read, move |view, landed, cx| {
            let Ok(landed) = landed else { return };
            let Some(doc) = view.doc.as_ref().filter(|doc| doc.page.id == page) else {
                return;
            };
            let ours = doc
                .sync
                .flight
                .as_ref()
                .is_some_and(|flight| flight.frame == Some((frame, until)));
            let lapsed = landed.is_none() & (height > until);
            let ended = match (ours, landed) {
                (true, Some(true)) => Ended::Landed,
                (true, Some(false)) => Ended::Refused(words::NOT_SAVED.into()),
                (true, None) if lapsed => Ended::Lapsed,
                _ => return,
            };
            view.settled(page, ended, cx);
        })
        .detach();
    }

    fn settled(&mut self, page: PageId, ended: Ended, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.as_mut().filter(|doc| doc.page.id == page) else {
            return;
        };
        let landed = matches!(ended, Ended::Landed);
        if !landed {
            doc.sync.lost();
        }
        if let Ended::Refused(why) = &ended {
            self.saving = Saving::Refused(why.clone());
        }
        match (self.stale, ended) {
            (true, _) => self.read_page(page, cx),
            (false, Ended::Landed) => self.pages_moved(cx),
            (false, Ended::Lapsed) => self.save(cx),
            (false, Ended::Refused(_)) => {}
        }
        cx.notify();
    }
}

/// How the edit in flight ended.
enum Ended {
    /// A block carries it: its event is in the feed.
    Landed,
    /// It was refused, so what it held is sent again with the next edit.
    Refused(String),
    /// No block carried it by its last height.
    Lapsed,
}

/// How a page being made ended, as far as the chain says.
enum Made {
    /// A block carries it: the page reads from now on.
    Landed,
    /// A block refused it, or none carried it by its last height.
    Lost,
    /// No block carries it yet, and one still may.
    Waiting,
}

impl Making {
    fn made(&self, landed: Option<bool>, height: u64) -> Made {
        let lapsed = height > self.frame.1;
        match landed {
            Some(true) => Made::Landed,
            Some(false) => Made::Lost,
            None if lapsed => Made::Lost,
            None => Made::Waiting,
        }
    }
}

fn target_of_route(route: &str) -> Option<crate::edit::Target> {
    let route = route.trim_matches('/');
    let tail: Vec<&str> = route.split('/').collect();
    taken_target(route).or_else(|| crate::edit::target_of(&tail))
}

fn taken_target(route: &str) -> Option<crate::edit::Target> {
    use crate::edit::Target;
    let taken = view::wire::manifest::Taken::of_marked(route, pages::discussed::PAGE)?;
    let page = ducklink::number(&taken.id)?;
    match taken.anchor.first() {
        Some((kind, block)) if kind == pages::discussed::BLOCK => {
            let block = ducklink::number(block)?;
            Some(match taken.seq {
                Some(seq) => Target::Message(page, Some(block), seq),
                None => Target::Comments(page, block),
            })
        }
        Some((kind, run)) if kind == pages::discussed::RUN => {
            Some(Target::Run(page, ducklink::number(run)?))
        }
        None => Some(match taken.seq {
            Some(seq) => Target::Message(page, None, seq),
            None => Target::Page(page),
        }),
        Some(_) => Some(Target::Page(page)),
    }
}

pub(crate) fn item_of(route: &str) -> String {
    target_of_route(route).map_or_else(String::new, |target| target.page().to_string())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use pages::{PageId, PageResponse, Place, Query, Reply};
    use view::methods::{
        ChainHeads, ChainTx, Head, HostRandom, Located, Outcome, Receipt, Submit, Submitted, Tx,
    };
    use view::prelude::*;
    use view::testing::TestAppContext;

    use crate::{Pages, Side, words};

    mod message_links;

    const FRAME: [u8; 32] = [9; 32];
    const UNTIL: u64 = 50;

    fn title() -> pages::PageBlock {
        pages::PageBlock {
            id: pages::TITLE,
            parent: None,
            pos: vec![1],
            kind: pages::Kind::Title,
            text: words::UNTITLED.into(),
            marks: Vec::new(),
            checked: false,
            rev: 0,
            by: 15,
        }
    }

    fn made_page(page: PageId) -> pages::Page {
        pages::Page {
            id: page,
            place: Place::Shared,
            parent: None,
            by: 15,
            made: 3,
            seq: 0,
        }
    }

    fn answered<T>(items: Vec<T>) -> PageResponse<T> {
        PageResponse {
            height: 3,
            items,
            next: None,
        }
    }

    fn carried() -> Located {
        let receipt = Receipt {
            program: pages::PROGRAM.to_owned(),
            outcome: Outcome::Applied { output: Vec::new() },
            events: Vec::new(),
            nested: Vec::new(),
        };
        let tx = Tx {
            hash: FRAME,
            receipt: Some(receipt),
            ..Tx::default()
        };
        Located {
            height: 3,
            position: 0,
            time: 0,
            tx,
        }
    }

    fn head(height: u64) -> Head {
        Head {
            height,
            time: 0,
            id: [0; 32],
        }
    }

    fn answer(cx: &TestAppContext, landed: Rc<Cell<bool>>) {
        let host = cx.host();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<conversations::Conversations>>();
        host.never::<view::methods::Query<harness::Harness>>();
        host.handle::<HostRandom>(|_| Ok(vec![14, 0, 0, 0, 0, 0, 0, 0]));
        host.handle::<Submit<pages::Pages>>(|_| {
            Ok(Submitted::Applied {
                frame: FRAME,
                until: UNTIL,
                output: Vec::new(),
            })
        });
        let made = landed.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Page { page } => Ok(Reply::Page(made.get().then(|| made_page(page)))),
            Query::Blocks { .. } => Ok(Reply::Blocks(answered(vec![title()]))),
            Query::Placed { .. } => Ok(Reply::Pages(answered(Vec::new()))),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        host.handle::<ChainTx>(move |_| Ok(landed.get().then(carried)));
    }

    fn shown(cx: &mut TestAppContext, pages: &Entity<Pages>) -> (Option<String>, Option<u64>) {
        cx.update(pages, |view, _, _| {
            (view.note.clone(), view.doc.as_ref().map(|doc| doc.page.id))
        })
    }

    #[test]
    fn a_made_page_opens_once_a_block_carries_it_and_never_reads_as_gone() {
        let mut cx = TestAppContext::new();
        let landed = Rc::new(Cell::new(false));
        answer(&cx, landed.clone());
        let heads = cx.host().stream::<ChainHeads>();
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.new_page(Place::Shared, cx));
        cx.run_until_parked();
        heads.send(head(3));
        cx.run_until_parked();
        let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
        let read_the_page = asked
            .iter()
            .any(|query| matches!(query, Query::Page { .. }));
        assert!(!read_the_page);
        assert_eq!(shown(&mut cx, &pages), (None, None));
        landed.set(true);
        heads.send(head(4));
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(7)));
    }

    #[test]
    fn a_made_page_no_block_carried_by_its_last_height_says_so_and_opens_nothing() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(false)));
        let heads = cx.host().stream::<ChainHeads>();
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.new_page(Place::Shared, cx));
        cx.run_until_parked();
        heads.send(head(UNTIL));
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, None));
        heads.send(head(UNTIL + 1));
        cx.run_until_parked();
        let lost = Some(words::NOT_MADE.to_owned());
        assert_eq!(shown(&mut cx, &pages), (lost, None));
    }

    #[test]
    fn opening_another_page_closes_the_bubble_open_on_this_one() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        let seen = cx.update(&pages, |view, _, cx| {
            view.talk.open = Some(5);
            view.show_side(Side::Discussion, cx);
            view.open(7, cx);
            (view.side, view.talk.open)
        });
        assert_eq!(seen, (Side::Discussion, None));
    }

    #[test]
    fn leaving_a_page_moves_its_read_cursor_to_what_it_showed() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        let shown = pages::Page {
            id: 3,
            place: Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        cx.update(&pages, |view, _, cx| {
            view.me = Some(18);
            let sync = crate::sync::Sync::of(3, 9, crate::sync::Tree::of(vec![title()]));
            view.doc = Some(crate::doc::Doc::of(shown, sync, 100));
            view.open(7, cx);
        });
        cx.run_until_parked();
        let told = cx.host().requests::<Submit<pages::Pages>>();
        let seen = |op: &pages::Op| matches!(op, pages::Op::Seen { page: 3, seq: 9 });
        assert!(told.iter().any(seen), "{} ops told", told.len());
    }

    fn written(
        id: pages::BlockId,
        parent: Option<pages::BlockId>,
        pos: Vec<u8>,
        kind: pages::Kind,
        by: u64,
    ) -> pages::PageBlock {
        pages::PageBlock {
            id,
            parent,
            pos,
            kind,
            text: format!("words {id}"),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by,
        }
    }

    #[test]
    fn blocks_another_moves_into_a_toggle_made_in_the_same_edit_stay_in_it_and_nothing_is_sent() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<conversations::Conversations>>();
        host.never::<view::methods::Query<harness::Harness>>();
        host.handle::<HostRandom>(|_| Ok(vec![14, 0, 0, 0, 0, 0, 0, 0]));
        host.handle::<Submit<pages::Pages>>(|_| {
            Ok(Submitted::Applied {
                frame: FRAME,
                until: UNTIL,
                output: Vec::new(),
            })
        });
        let toggle = written(
            9,
            None,
            vec![1, 128],
            pages::Kind::Toggle { open: true },
            18,
        );
        let into_the_toggle = |block, pos| pages::Change::Moved {
            block,
            rev: 2,
            parent: Some(9),
            pos: vec![pos],
        };
        let wrapped = pages::Event {
            seq: 1,
            height: 3,
            by: 18,
            tag: 4,
            changes: vec![
                pages::Change::Inserted(toggle),
                into_the_toggle(5, 1),
                into_the_toggle(6, 2),
            ],
        };
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Since { .. } => Ok(Reply::Since(pages::Since::Events {
                events: vec![wrapped.clone()],
                more: false,
            })),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        let paragraph = pages::Kind::Paragraph;
        let blocks = vec![
            title(),
            written(5, None, vec![2], paragraph.clone(), 15),
            written(6, None, vec![3], paragraph, 15),
        ];
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            let sync = crate::sync::Sync::of(3, 0, crate::sync::Tree::of(blocks));
            view.doc = Some(crate::doc::Doc::of(made_page(3), sync, 100));
            view.pages_moved(cx);
        });
        cx.run_until_parked();
        let shown = cx.update(&pages, |view, _, _| {
            let rows = &view.doc.as_ref().expect("the page stays open").rows;
            let top: Vec<u64> = rows.iter().map(|row| row.id).collect();
            let inside: Vec<u64> = (rows.iter())
                .flat_map(|row| row.children.iter().map(|child| child.id))
                .collect();
            (top, inside)
        });
        assert_eq!(shown, (vec![pages::TITLE, 9], vec![5, 6]));
        let sent = cx.host().requests::<Submit<pages::Pages>>();
        assert!(
            sent.is_empty(),
            "{} ops sent for edits made elsewhere",
            sent.len()
        );
    }

    fn ran(run: u64) -> pages::Run {
        pages::Run {
            run,
            by: 18,
            from_seq: run,
            to_seq: run,
            height: run,
            state: pages::RunState::Closed,
            blocks: vec![(5, pages::Before::Shape([run as u8; 32]), pages::After::Open)],
        }
    }

    #[test]
    fn a_run_link_opens_history_at_its_run_reading_on_until_the_run_is_loaded() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<conversations::Conversations>>();
        host.never::<view::methods::Query<harness::Harness>>();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Runs { list, .. } => Ok(Reply::Runs(match list.after {
                None => PageResponse {
                    height: 3,
                    items: vec![ran(9)],
                    next: Some(vec![1]),
                },
                Some(_) => answered(vec![ran(3)]),
            })),
            Query::Versions { .. } => Ok(Reply::Versions(answered(Vec::new()))),
            Query::Shapes { .. } => Ok(Reply::Shapes(answered(Vec::new()))),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            let sync = crate::sync::Sync::of(3, 9, crate::sync::Tree::of(vec![title()]));
            view.doc = Some(crate::doc::Doc::of(made_page(3), sync, 100));
            view.arrive(crate::edit::Target::Run(3, 3), cx);
        });
        cx.run_until_parked();
        let opened = cx.update(&pages, |view, _, _| (view.side, view.history.expanded));
        assert_eq!(opened, (Side::History, Some(3)));
        assert!(cx.find("pages-run-3").is_some());
        let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
        let shaped = |query: &Query| match query {
            Query::Shapes { hashes, .. } => hashes.contains(&[3; 32]),
            _ => false,
        };
        assert!(asked.iter().any(shaped), "the run's blocks are read");
    }

    #[test]
    fn the_next_page_of_runs_is_read_once_however_many_ask_for_it() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<conversations::Conversations>>();
        host.never::<view::methods::Query<harness::Harness>>();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Runs { list, .. } => Ok(Reply::Runs(match list.after {
                None => PageResponse {
                    height: 3,
                    items: vec![ran(9)],
                    next: Some(vec![1]),
                },
                Some(_) => answered(vec![ran(3)]),
            })),
            Query::Versions { .. } => Ok(Reply::Versions(answered(Vec::new()))),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            let sync = crate::sync::Sync::of(3, 9, crate::sync::Tree::of(vec![title()]));
            view.doc = Some(crate::doc::Doc::of(made_page(3), sync, 100));
            view.open_history(cx);
        });
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.more_runs(cx);
            view.more_runs(cx);
        });
        cx.run_until_parked();
        let listed = pages.read(|view| {
            let runs = view.history_runs();
            runs.iter().map(|run| run.run).collect::<Vec<u64>>()
        });
        assert_eq!(listed, vec![9, 3]);
        let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
        let runs_read = asked
            .iter()
            .filter(|query| matches!(query, Query::Runs { .. }))
            .count();
        assert_eq!(runs_read, 2, "the first page, then the next one once");
    }

    fn run_at(run: u64, to_seq: u64, state: pages::RunState) -> pages::Run {
        pages::Run {
            to_seq,
            state,
            ..ran(run)
        }
    }

    #[test]
    fn a_page_that_moves_reads_its_history_from_the_top_down_to_its_open_runs_and_keeps_the_rest() {
        use pages::RunState::{Closed, Open};
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<conversations::Conversations>>();
        host.never::<view::methods::Query<harness::Harness>>();
        let moved = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let edited = moved.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Runs { list, .. } => {
                let now = edited.load(std::sync::atomic::Ordering::SeqCst);
                Ok(Reply::Runs(match (now, list.after) {
                    (false, None) => PageResponse {
                        height: 3,
                        items: vec![run_at(9, 9, Open), ran(5)],
                        next: Some(vec![1]),
                    },
                    (true, None) => PageResponse {
                        height: 4,
                        items: vec![ran(12), run_at(9, 11, Closed), ran(5)],
                        next: Some(vec![2]),
                    },
                    (_, Some(_)) => answered(vec![ran(3)]),
                }))
            }
            Query::Versions { .. } => Ok(Reply::Versions(answered(Vec::new()))),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            let sync = crate::sync::Sync::of(3, 9, crate::sync::Tree::of(vec![title()]));
            view.doc = Some(crate::doc::Doc::of(made_page(3), sync, 100));
            view.open_history(cx);
        });
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.more_runs(cx));
        cx.run_until_parked();
        moved.store(true, std::sync::atomic::Ordering::SeqCst);
        cx.update(&pages, |view, _, cx| view.history_moved(cx));
        cx.run_until_parked();
        let listed = pages.read(|view| {
            let runs = view.history_runs();
            runs.iter()
                .map(|run| (run.run, run.to_seq, run.state))
                .collect::<Vec<_>>()
        });
        assert_eq!(
            listed,
            vec![
                (12, 12, Closed),
                (9, 11, Closed),
                (5, 5, Closed),
                (3, 3, Closed)
            ],
            "the run that grew and closed is replaced, not repeated, and the run read further down stays"
        );
        let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
        let runs_asked: Vec<Option<Vec<u8>>> = asked
            .iter()
            .filter_map(|query| match query {
                Query::Runs { list, .. } => Some(list.after.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(runs_asked, vec![None, Some(vec![1]), None]);
        let versions_asked = asked
            .iter()
            .filter(|query| matches!(query, Query::Versions { .. }))
            .count();
        assert_eq!(
            versions_asked, 2,
            "the versions are read once, then their top once"
        );
    }

    fn part_at(block: u64, head: u64) -> conversations::PartHead {
        let at = conversations::Part::new(pages::discussed::BLOCK, &block.to_string());
        conversations::PartHead {
            anchor: vec![at],
            count: 1,
            head,
        }
    }

    #[test]
    fn a_blocks_commenters_are_read_again_only_when_its_conversation_moves() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        let unasked = || view::host::malformed("not asked in this test".to_owned());
        host.handle::<view::methods::Query<identity::Identity>>(move |_| Err(unasked()));
        host.handle::<view::methods::Query<chat::Chat>>(move |_| Err(unasked()));
        host.handle::<view::methods::Query<pages::Pages>>(move |_| Err(unasked()));
        host.handle::<view::methods::Query<harness::Harness>>(move |_| Err(unasked()));
        let _stood = (
            host.stand::<identity::Identity>(),
            host.stand::<chat::Chat>(),
            host.stand::<pages::Pages>(),
        );
        let block_five_head = Rc::new(Cell::new(1));
        let head = block_five_head.clone();
        host.handle::<view::methods::Query<conversations::Conversations>>(
            move |query| match query {
                conversations::Query::Parts { .. } => {
                    let items = vec![part_at(5, head.get()), part_at(6, 1)];
                    Ok(conversations::Reply::Parts(conversations::PageResponse {
                        height: 1,
                        items,
                        next: None,
                    }))
                }
                conversations::Query::PartHeads { parts, .. } => {
                    let heads = [part_at(5, head.get()), part_at(6, 1)];
                    let items = (heads.into_iter())
                        .filter(|part| parts.contains(&part.anchor))
                        .collect();
                    Ok(conversations::Reply::Parts(conversations::PageResponse {
                        height: 1,
                        items,
                        next: None,
                    }))
                }
                conversations::Query::Roots { .. } => {
                    Ok(conversations::Reply::Roots(conversations::PageResponse {
                        height: 1,
                        items: Vec::new(),
                        next: None,
                    }))
                }
                _ => Err(view::host::malformed("not asked in this test".to_owned())),
            },
        );
        let talk = host.stream::<view::methods::Changes<conversations::Conversations>>();
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            let sync = crate::sync::Sync::of(3, 9, crate::sync::Tree::of(vec![title()]));
            view.doc = Some(crate::doc::Doc::of(made_page(3), sync, 100));
            view.read_parts(cx);
        });
        cx.run_until_parked();
        let resource = pages::discussed::resource(3);
        let wrote = |block: u64| {
            let head = (
                resource.key(),
                format!("{}:{block}", pages::discussed::BLOCK),
            );
            let keys = vec![conversations::tables::PART_HEADS.key(&head)];
            Some(view::methods::Change { height: 9, keys })
        };
        talk.send(wrote(6));
        cx.run_until_parked();
        block_five_head.set(2);
        talk.send(wrote(5));
        cx.run_until_parked();
        let asked = cx
            .host()
            .requests::<view::methods::Query<conversations::Conversations>>();
        let roots_read = |block| {
            let at = pages::discussed::block_address(3, block);
            let of_block = |query: &&conversations::Query| match query {
                conversations::Query::Roots { at: held, .. } => *held == at,
                _ => false,
            };
            asked.iter().filter(of_block).count()
        };
        assert_eq!((roots_read(5), roots_read(6)), (2, 1));
        let whole =
            |query: &&conversations::Query| matches!(query, conversations::Query::Parts { .. });
        assert_eq!(
            asked.iter().filter(whole).count(),
            1,
            "the parts are read whole once, and a block's parts alone"
        );
    }

    fn link_to(page: PageId) -> String {
        ducklink::mint("duckpond-725bcad1", pages::PROGRAM, &[&page.to_string()]).expect("a link")
    }

    fn steps(cx: &TestAppContext) -> Vec<view::methods::Navigation> {
        cx.host().requests::<view::methods::HostNavigate>()
    }

    fn visit(page: PageId) -> view::methods::Navigation {
        view::methods::Navigation::Visit(page.to_string().into_bytes())
    }

    fn replaced(place: &str) -> view::methods::Navigation {
        view::methods::Navigation::Replace(place.as_bytes().to_vec())
    }

    #[test]
    fn a_comments_link_opens_the_blocks_comments_on_the_page_shown_and_names_its_page_as_the_item()
    {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let routes = cx.host().stream::<HostRoute>();
        let asks = cx.host().stream::<view::methods::WatchItemAsks>();
        let pages = cx.open::<Pages>();
        routes.send("1".to_owned());
        cx.run_until_parked();
        let page_reads = |cx: &TestAppContext| {
            let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
            (asked.iter())
                .filter(|query| matches!(query, Query::Page { .. }))
                .count()
        };
        let read_before = page_reads(&cx);
        let comments = format!("1/{}/comments", pages::TITLE);
        routes.send(comments.clone());
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
        assert_eq!(pages.read(|view| view.talk.open), Some(pages::TITLE));
        assert_eq!(
            page_reads(&cx),
            read_before,
            "the page shown is not read again"
        );
        let block = format!("1/{}", pages::TITLE);
        let asked = [
            (3, comments.as_str()),
            (4, block.as_str()),
            (5, "1"),
            (6, "elsewhere"),
        ];
        for (ask, route) in asked {
            asks.send(view::methods::ItemAsk {
                ask,
                route: route.into(),
            });
        }
        cx.run_until_parked();
        let items: Vec<(u64, String)> = (cx.host().requests::<view::methods::AnswerItem>())
            .into_iter()
            .map(|answer| (answer.ask, answer.item))
            .collect();
        let expected =
            [(3, "1"), (4, "1"), (5, "1"), (6, "")].map(|(ask, item)| (ask, item.to_owned()));
        assert_eq!(items, expected);
    }

    #[test]
    fn a_page_a_link_opens_is_named_to_the_host_and_left_by_the_window_s_back() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let routes = cx.host().stream::<HostRoute>();
        let pages = cx.open::<Pages>();
        cx.simulate_touch(true);
        routes.send("1".to_owned());
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
        assert_eq!(steps(&cx).last(), Some(&visit(1)));
        assert_eq!(cx.back_handler(), None, "Back from it is the host's");
        cx.update(&pages, |view, _, cx| view.follow(link_to(2), cx));
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(2)));
        assert_eq!(steps(&cx).last(), Some(&visit(2)));
        assert_eq!(cx.back_handler(), None, "and from a page its link opened");
        cx.simulate_click("pages-page-back");
        cx.run_until_parked();
        assert_eq!(steps(&cx).last(), Some(&view::methods::Navigation::Back));
        assert_eq!(shown(&mut cx, &pages), (None, Some(2)));
    }

    #[test]
    fn under_a_pointer_the_page_has_no_back_of_its_own() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let routes = cx.host().stream::<HostRoute>();
        let pages = cx.open::<Pages>();
        routes.send("1".to_owned());
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
        assert!(cx.find("pages-head-back").is_none());
    }

    #[test]
    fn a_followed_link_to_a_gone_page_leaves_the_page_shown_and_no_back() {
        let mut cx = TestAppContext::new();
        let found = Rc::new(Cell::new(true));
        answer(&cx, found.clone());
        let routes = cx.host().stream::<HostRoute>();
        let pages = cx.open::<Pages>();
        routes.send("1".to_owned());
        cx.run_until_parked();
        found.set(false);
        cx.update(&pages, |view, _, cx| view.follow(link_to(2), cx));
        cx.run_until_parked();
        let gone = Some(words::GONE.to_owned());
        assert_eq!(shown(&mut cx, &pages), (gone, Some(1)));
        assert_eq!(steps(&cx).last(), Some(&visit(1)));
    }

    #[test]
    fn of_two_links_followed_before_the_first_lands_only_the_page_shown_is_a_visit() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let routes = cx.host().stream::<HostRoute>();
        let pages = cx.open::<Pages>();
        routes.send("1".to_owned());
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.follow(link_to(2), cx);
            view.follow(link_to(3), cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(3)));
        assert!(!steps(&cx).contains(&visit(2)));
        assert_eq!(steps(&cx).last(), Some(&visit(3)));
    }

    #[test]
    fn a_place_the_host_returns_to_opens_its_page_and_stands_in_its_visit() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let routes = cx.host().stream::<HostRoute>();
        let returns = cx.host().stream::<view::methods::HostReturn>();
        let pages = cx.open::<Pages>();
        routes.send("1".to_owned());
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.follow(link_to(2), cx));
        cx.run_until_parked();
        returns.send(b"1".to_vec());
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
        assert_eq!(steps(&cx).last(), Some(&replaced("1")));
        returns.send(Vec::new());
        cx.run_until_parked();
        let left = shown(&mut cx, &pages).1;
        assert_eq!(left, None, "the empty place is the list");
        assert_eq!(steps(&cx).last(), Some(&replaced("")));
    }

    #[test]
    fn on_the_phone_a_page_picked_from_the_list_pops_to_the_list_and_replaces_its_visit() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let pages = cx.open::<Pages>();
        cx.simulate_touch(true);
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.open(1, cx));
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
        assert_eq!(steps(&cx).last(), Some(&visit(1)));
        cx.simulate_back();
        cx.run_until_parked();
        let left = shown(&mut cx, &pages).1;
        assert_eq!(left, None);
        assert_eq!(steps(&cx).last(), Some(&replaced("")));
        assert_eq!(cx.back_handler(), None);
    }
}

#[cfg(test)]
mod taken_routes {
    use super::target_of_route;
    use crate::edit::Target;

    #[test]
    fn pages_takes_its_page_conversations() {
        let taken = view::wire::manifest::taken_type(pages::PROGRAM, pages::discussed::PAGE);
        assert_eq!(<crate::Pages as view::View>::TAKES, [taken.as_str()]);
    }

    #[test]
    fn a_marked_route_opens_its_page_its_block_comments_or_its_run_and_a_page_link_keeps_its_meaning()
     {
        let marked = |id: &str, anchor: Vec<(String, String)>, seq: Option<u64>| {
            let taken = view::wire::manifest::Taken {
                id: id.to_owned(),
                anchor,
                seq,
            };
            taken.marked_route(pages::discussed::PAGE)
        };
        let block = || vec![(pages::discussed::BLOCK.to_owned(), "7".to_owned())];
        assert_eq!(
            target_of_route(&marked("42", block(), Some(3))),
            Some(Target::Message(42, Some(7), 3))
        );
        assert_eq!(
            target_of_route(&marked("42", block(), None)),
            Some(Target::Comments(42, 7))
        );
        let run = vec![(pages::discussed::RUN.to_owned(), "2".to_owned())];
        assert_eq!(
            target_of_route(&marked("42", run, None)),
            Some(Target::Run(42, 2))
        );
        assert_eq!(
            target_of_route(&marked("42", Vec::new(), Some(7))),
            Some(Target::Message(42, None, 7))
        );
        assert_eq!(
            target_of_route(&marked("42", Vec::new(), None)),
            Some(Target::Page(42))
        );
        assert_eq!(target_of_route("42"), Some(Target::Page(42)));
        assert_eq!(target_of_route("42/7"), Some(Target::Block(42, 7)));
        assert_eq!(
            target_of_route("42/7/comments"),
            Some(Target::Comments(42, 7))
        );
    }
}
