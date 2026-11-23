//! The open page against the pages program: follows the session, links, the program and the
//! chain's heads; lists each place's pages, opens and makes them, sends what the page shows as one
//! edit at a time, and hears what lands on it.
use pages::{Change, Event, PageId, Place, Since, TITLE};
use view::methods::{ChainHeads, Submitted};
use view::prelude::*;
use view::wire::{Mark, TextMark, TextRange};

use crate::doc::Doc;
use crate::inline::Inline;
use crate::md::Kind;
use crate::store::{self, Found};
use crate::sync::Sync;
use crate::{Pages, Saving, words};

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
        cx.follow::<Changes<pages::Pages>>((), |view, change, cx| match change {
            Ok(_) => view.pages_moved(cx),
            Err(refusal) => cx.log_refused("the pages' live heads", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => {
                view.comment_head(head.height, cx);
                view.head(head.height, cx)
            }
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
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
        self.read_threads(cx);
        self.read_cursor(cx);
        cx.notify();
    }

    pub(crate) fn home(&self) -> Option<Place> {
        self.me.map(Place::Home)
    }

    pub(crate) fn read_tree(&mut self, cx: &mut Context<Self>) {
        let read = store::tree(cx.host(), Place::Shared);
        cx.load(self, read, |view| &mut view.shared);
        if let Some(home) = self.home() {
            let read = store::tree(cx.host(), home);
            cx.load(self, read, |view| &mut view.mine);
        }
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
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
        let tail: Vec<&str> = route.trim_matches('/').split('/').collect();
        if let Some(target) = crate::edit::target_of(&tail) {
            self.go(target, cx);
        }
    }

    pub(crate) fn title_of(&self, page: PageId) -> Option<String> {
        let found = self.found().into_iter().find(|found| found.page == page)?;
        Some(found.title)
    }

    pub(crate) fn link(&self, page: PageId) -> Option<String> {
        ducklink::mint(&self.chain, pages::PROGRAM, &[&page.to_string()])
    }

    pub(crate) fn open(&mut self, page: PageId, cx: &mut Context<Self>) {
        let same = self.doc.as_ref().is_some_and(|doc| doc.page.id == page);
        if same {
            return;
        }
        self.reading = Some(page);
        self.removing = false;
        self.menu = None;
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
                Ok(None) => view.note = Some(words::GONE.into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        self.doc = None;
        self.removing = false;
        self.kept = None;
        self.focus = None;
        self.menu = None;
        self.side = crate::Side::None;
        self.talk = Default::default();
        self.history = Default::default();
        cx.notify();
    }

    fn show(&mut self, doc: Doc, cx: &mut Context<Self>) {
        self.kept = Some(doc.page.id);
        self.focus = doc.rows.first().map(|row| row.id);
        self.doc = Some(doc);
        self.saving = Saving::Saved;
        self.read_threads(cx);
        self.read_cursor(cx);
        if self.side == crate::Side::History {
            self.read_history(cx);
        }
        let here = self.doc.as_ref().map(|doc| doc.page.id);
        if let Some(target) = self
            .landing
            .take()
            .filter(|target| Some(target.page()) == here)
        {
            self.arrive(target, cx);
        }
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
        let removed = store::remove(cx.host(), page);
        cx.land(removed, move |view, removed, cx| {
            match removed {
                Ok(Submitted::Applied { .. }) => {
                    if view.doc.as_ref().is_some_and(|doc| doc.page.id == page) {
                        view.close(cx);
                    }
                    view.note = Some(words::PAGE_DELETED.into());
                    view.read_tree(cx);
                }
                Ok(Submitted::Refused { refusal, .. }) => {
                    view.note = Some(design::sentence(&refusal));
                }
                Ok(Submitted::InDoubt { .. }) => view.note = Some(words::REMOVE_IN_DOUBT.into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn new_page(&mut self, place: Place, cx: &mut Context<Self>) {
        self.make(place, None, None, cx);
    }

    pub(crate) fn sub_page_from(&mut self, after: u64, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let (place, parent) = (doc.page.place.clone(), doc.page.id);
        self.make(place, Some(parent), Some(after), cx);
    }

    fn make(
        &mut self,
        place: Place,
        parent: Option<PageId>,
        after: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let host = cx.host();
        let made = async move {
            let page = store::random(host.clone()).await? >> 1;
            let title = words::UNTITLED.to_owned();
            let answer = store::make(host, page, place, parent, title).await?;
            Ok::<_, Error>((page, answer))
        };
        cx.land(made, move |view, made, cx| {
            match made {
                Ok((page, Submitted::Applied { .. })) => {
                    if let Some((parent, after)) = parent.zip(after) {
                        view.link_page(parent, after, page, cx);
                    }
                    view.read_tree(cx);
                    view.open(page, cx);
                }
                Ok((_, Submitted::Refused { refusal, .. })) => {
                    view.note = Some(design::sentence(&refusal));
                }
                Ok((_, Submitted::InDoubt { .. })) => view.note = Some(words::IN_DOUBT.into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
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
            self.read_threads(cx);
            self.read_cursor(cx);
            let follows_history =
                (self.side == crate::Side::History) | self.history.since.is_some();
            if follows_history {
                self.read_history(cx);
            }
        }
        let Some(doc) = &self.doc else {
            return self.read_tree(cx);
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
        let mut titled = events.is_empty();
        for event in &events {
            if event.seq <= doc.sync.seq {
                continue;
            }
            if event.seq != doc.sync.seq + 1 {
                return self.read_again(page, cx);
            }
            titled |= event.changes.iter().any(touches_title);
            match doc.hear(event, me) {
                Ok(commands) => self.pending.extend(commands),
                Err(_) => return self.read_again(page, cx),
            }
        }
        let flying = doc.sync.flight.is_some();
        if titled {
            self.read_tree(cx);
        }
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

fn touches_title(change: &Change) -> bool {
    match change {
        Change::Text { block, .. } => *block == TITLE,
        _ => false,
    }
}
