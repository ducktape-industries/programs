//! The open page against the pages program: follows the session, links and the program; lists each
//! place's pages, opens, makes and removes them. What is typed in them is `unsent.rs`.
use pages_contract::{PageId, Place, Titled};
use view::methods::Submitted;
use view::prelude::*;

use crate::doc::Doc;
use crate::edit::{Landing, Target};
use crate::focus::Focus;
use crate::store::{self, Found};
use crate::{Pages, words};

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
        cx.follow::<HostVisible>((), |view, visible, cx| match visible {
            Ok(visible) => view.seen_on_screen(visible, cx),
            Err(refusal) => cx.log_refused("whether the page is on screen", &refusal),
        })
        .detach();
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        self.chain = session.chain_id;
        if session.account == self.me {
            return cx.notify();
        }
        self.me = session.account;
        self.present.leaves_page();
        let kept = self.me.map(|me| format!("reader/{me}/fences-settled"));
        self.fences.screens().keep_at(kept, cx);
        self.places.home = Reread::default();
        self.mine = Loadable::Idle;
        self.read_tree(cx);
        self.reseat(cx);
        self.read_discussion(cx);
        self.read_cursor(cx);
        cx.notify();
    }

    pub(crate) fn home(&self) -> Option<Place> {
        self.me.map(Place::Home)
    }

    pub(crate) fn read_tree(&mut self, cx: &mut Context<Self>) {
        self.read_shared(cx);
        self.read_home(cx);
    }

    fn read_shared(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.places.shared,
            |_, reading| crate::places::titled(reading.host(), Place::Shared),
            Self::read_shared,
            Self::places_moved,
        );
    }

    fn read_home(&mut self, cx: &mut Context<Self>) {
        let Some(home) = self.home() else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.places.home,
            |_, reading| crate::places::titled(reading.host(), home),
            Self::read_home,
            Self::places_moved,
        );
    }

    fn places_moved(&mut self, cx: &mut Context<Self>) {
        self.settle_filed(cx);
        self.tree_moved(cx);
    }

    pub(crate) fn tree_moved(&mut self, cx: &mut Context<Self>) {
        self.moves_read();
        let shared = self.tree_of(&self.places.shared);
        let mine = self.tree_of(&self.places.home);
        let mut draws = shared.is_some_and(|tree| self.shared.arrived(tree));
        draws |= mine.is_some_and(|tree| self.mine.arrived(tree));
        let unfolding = self.unfolding;
        self.unfold_pending();
        draws |= self.unfolding != unfolding;
        self.settle_orders(cx);
        if draws {
            cx.notify();
        }
    }

    fn tree_of(&self, place: &Reread<Vec<Titled>>) -> Option<Result<Vec<Found>, Error>> {
        if let Some(refusal) = place.failed() {
            return Some(Err(refusal.clone()));
        }
        Some(Ok(store::in_reading_order(
            place.ready()?,
            |page| self.parent_of(page),
            |page| self.order_of(page),
        )))
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
        let kept = store::kept_names(cx.host());
        cx.land(kept, |view, kept, cx| {
            let Ok(Some((accounts, roster))) = kept else {
                return;
            };
            if !view.roster.heard() {
                view.take_names(&accounts, roster, cx);
            }
        })
        .detach();
        let read = store::names(cx.host());
        cx.land(read, |view, names, cx| {
            if let Ok((accounts, roster)) = names {
                view.take_names(&accounts, roster, cx);
            }
        })
        .detach();
    }

    fn take_names(
        &mut self,
        accounts: &[identity_contract::Account],
        roster: conversations_contract::view::Names,
        cx: &mut Context<Self>,
    ) {
        self.names = store::shown(accounts);
        self.faces.list(accounts);
        self.roster = roster;
        cx.notify();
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
                let bare = pages_contract::markdown::bare_links(&text).into_iter();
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
        ducklink::mint(&self.chain, pages_contract::PROGRAM, &[&page.to_string()])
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
        let left = self.take_left(page);
        self.reading = left.is_none().then_some(page);
        self.removing = false;
        self.menu = None;
        self.page_menu = None;
        self.selected.clear();
        self.talk = Default::default();
        self.fresh = Default::default();
        self.editing = Default::default();
        self.present.leaves_page();
        self.history = Default::default();
        match left {
            Some(doc) => self.show(doc, cx),
            None => self.fetch(page, cx),
        }
        cx.notify();
    }

    fn fetch(&mut self, page: PageId, cx: &mut Context<Self>) {
        let host = cx.host();
        let read = async move {
            let opened = store::open(host.clone(), page).await?;
            let seed = store::random(host).await?;
            Ok::<_, Error>(opened.map(|opened| (opened, seed)))
        };
        cx.land(read, move |view, read, cx| {
            if view.reading != Some(page) {
                return;
            }
            view.reading = None;
            match read {
                Ok(Some(((row, sync), seed))) => {
                    let read = Doc::of(row, sync, seed >> 1);
                    let doc = view.take_left(page).unwrap_or(read);
                    view.show(doc, cx)
                }
                Ok(None) => view.note = Some(words::GONE.into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.leave_page(cx);
        self.put_by(cx);
        self.removing = false;
        self.kept = None;
        self.visits.replaces();
        self.focus = Focus::default();
        self.menu = None;
        self.page_menu = None;
        self.side = crate::Side::None;
        self.talk = Default::default();
        self.fresh = Default::default();
        self.editing = Default::default();
        self.present.leaves_page();
        self.history = Default::default();
        self.stand_pages(cx);
        self.cursor = None;
        cx.notify();
    }

    pub(crate) fn show(&mut self, mut doc: Doc, cx: &mut Context<Self>) {
        let page = doc.page.id;
        let landing = (self.landing).take_if(|landing| landing.target.page() == page);
        if let Some(landing) = landing {
            self.landed(landing);
        }
        self.put_by(cx);
        doc.by = doc.by.or(self.me);
        self.doc = Some(doc);
        self.stands(cx);
        if self.side == crate::Side::History {
            self.open_history(cx);
        }
        if let Some(landing) = landing {
            self.arrive(landing.target, cx);
        }
    }

    pub(crate) fn stands(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let page = doc.page.id;
        self.kept = Some(page);
        self.focus = Focus::on(doc.rows.first().map(|row| row.id));
        self.unfold_to(page);
        self.read_discussion(cx);
        self.read_cursor(cx);
        self.stand_pages(cx);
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
                    let open = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
                    view.forget(page);
                    view.stand_pages(cx);
                    if open {
                        view.close(cx);
                    }
                    view.note = Some(words::PAGE_DELETED.into());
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
        self.make(place, None, cx);
    }

    pub(crate) fn create_asked(&mut self, ask: view::methods::CreateAsk, cx: &mut Context<Self>) {
        let asked = view::create::Asked::new(cx.host().clone(), ask.ask);
        if ask.label != crate::PAGE {
            return;
        }
        let place = self.home().unwrap_or(Place::Shared);
        self.make(place, Some(asked), cx);
    }

    fn make(&mut self, place: Place, asked: Option<view::create::Asked>, cx: &mut Context<Self>) {
        let host = cx.host();
        let made = async move {
            let page = store::random(host.clone()).await? >> 1;
            let title = words::UNTITLED.to_owned();
            let answer = store::make(host, page, place, title).await?;
            Ok::<_, Error>((page, answer))
        };
        cx.land(made, move |view, made, cx| {
            match made {
                Ok((page, answer)) => view.make_answered(page, answer, asked, cx),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    fn make_answered(
        &mut self,
        page: PageId,
        answer: Submitted,
        asked: Option<view::create::Asked>,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Submitted::Applied { .. } => {}
            Submitted::InDoubt { .. } => {
                self.note = Some(words::MAKE_IN_DOUBT.into());
                return;
            }
            Submitted::Refused { refusal, .. } => {
                self.note = Some(design::sentence(&refusal));
                return;
            }
        }
        if let Some(asked) = asked {
            asked.made(page.to_string());
        }
        self.open(page, cx);
    }
}

fn target_of_route(route: &str) -> Option<crate::edit::Target> {
    let route = route.trim_matches('/');
    let tail: Vec<&str> = route.split('/').collect();
    taken_target(route).or_else(|| crate::edit::target_of(&tail))
}

fn taken_target(route: &str) -> Option<crate::edit::Target> {
    use crate::edit::Target;
    let taken = view::wire::manifest::Taken::of_marked(route, pages_contract::discussed::PAGE)?;
    let page = ducklink::number(&taken.id)?;
    match taken.anchor.first() {
        Some((kind, block)) if kind == pages_contract::discussed::BLOCK => {
            let block = ducklink::number(block)?;
            Some(match taken.seq {
                Some(seq) => Target::Message(page, Some(block), seq),
                None => Target::Comments(page, block),
            })
        }
        Some((kind, run)) if kind == pages_contract::discussed::RUN => {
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
    use view::methods::{HostRandom, Submit, Submitted};
    use view::prelude::*;
    use view::testing::TestAppContext;

    use crate::{Pages, Side, words};

    mod another_page;
    mod carried;
    mod left;
    mod message_links;
    mod sub_page;
    mod ticks;
    mod tree_steps;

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
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Page { page } => Ok(Reply::Page(landed.get().then(|| made_page(page)))),
            Query::Blocks { .. } => Ok(Reply::Blocks(answered(vec![title()]))),
            Query::Titles { .. } => Ok(Reply::Titles(answered(Vec::new()).into())),
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
    }

    fn shown(cx: &mut TestAppContext, pages: &Entity<Pages>) -> (Option<String>, Option<u64>) {
        cx.update(pages, |view, _, _| {
            (view.note.clone(), view.doc.as_ref().map(|doc| doc.page.id))
        })
    }

    #[test]
    fn a_made_page_opens_once_the_program_made_it_and_never_reads_as_gone() {
        let mut cx = TestAppContext::new();
        let landed = Rc::new(Cell::new(false));
        answer(&cx, landed.clone());
        cx.host().never::<Submit<pages::Pages>>();
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.new_page(Place::Shared, cx));
        cx.run_until_parked();
        let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
        let read_the_page = asked
            .iter()
            .any(|query| matches!(query, Query::Page { .. }));
        assert!(!read_the_page);
        assert_eq!(shown(&mut cx, &pages), (None, None));
        answer(&cx, landed.clone());
        landed.set(true);
        cx.host().answer_held::<Submit<pages::Pages>>();
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(7)));
    }

    #[test]
    fn a_page_the_program_would_not_make_says_why_and_opens_nothing() {
        let refused = Submitted::Refused {
            frame: FRAME,
            until: UNTIL,
            refusal: view::host::Error::new("unauthorized", "a home page is its account's to make"),
        };
        let in_doubt = Submitted::InDoubt {
            frame: FRAME,
            until: UNTIL,
        };
        let cases = [
            (refused, "a home page is its account's to make"),
            (in_doubt, words::MAKE_IN_DOUBT),
        ];
        for (answered, said) in cases {
            let mut cx = TestAppContext::new();
            answer(&cx, Rc::new(Cell::new(false)));
            cx.host()
                .handle::<Submit<pages::Pages>>(move |_| Ok(answered.clone()));
            let pages = cx.open::<Pages>();
            cx.run_until_parked();
            cx.update(&pages, |view, _, cx| view.new_page(Place::Shared, cx));
            cx.run_until_parked();
            let (note, open) = shown(&mut cx, &pages);
            let note = note.expect("the refusal is said");
            assert_eq!((note.trim_end_matches('.'), open), (said, None));
        }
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
    fn a_version_pages_refuses_keeps_its_note_and_says_why() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        cx.host().handle::<Submit<pages::Pages>>(|_| {
            Ok(Submitted::Refused {
                frame: FRAME,
                until: UNTIL,
                refusal: view::host::Error::new("unauthorized", "Only its owner freezes it"),
            })
        });
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.me = Some(18);
            view.open(7, cx);
        });
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.show_history(cx));
        cx.run_until_parked();
        cx.simulate_input("pages-freeze-note", "for the board");
        cx.simulate_click("pages-freeze");
        cx.run_until_parked();
        let (kept, said) = cx.update(&pages, |view, _, _| {
            (view.history.note.text().to_owned(), view.note.clone())
        });
        assert_eq!(kept, "for the board");
        let said = said.unwrap_or_default();
        assert!(said.contains("Only its owner freezes it"), "{said}");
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
            Query::Page { page } => Ok(Reply::Page(Some(pages::Page {
                seq: 1,
                ..made_page(page)
            }))),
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
            view.stand_pages(cx);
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
        cx.host().stand::<pages::Pages>().moved();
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
        let talk = host.stand::<conversations::Conversations>();
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            let sync = crate::sync::Sync::of(3, 9, crate::sync::Tree::of(vec![title()]));
            view.doc = Some(crate::doc::Doc::of(made_page(3), sync, 100));
            view.read_parts(cx);
        });
        cx.run_until_parked();
        block_five_head.set(2);
        talk.moved();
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
