//! The open page against the pages program: follows the session, links and the program; lists each
//! place's pages, opens, makes and removes them. What is typed in them is `unsent.rs`.
use pages_contract::{BlockId, PageId, Place};
use view::accounts::Accounts;
use view::host::Ended;
use view::methods::{KeyState, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;

use crate::doc::{Doc, Row};
use crate::edit::{Landing, Target};
use crate::focus::Focus;
use crate::open_page::{Opening, Unopened};
use crate::removed::{Became, Told};
use crate::store;
use crate::visited::Visit;
use crate::{Pages, find, words};

impl Pages {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.key = Some(key);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("this device's key", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.open_link(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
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
        let somebody_else = self.whose.changes(&session);
        self.seat_changed(&session, cx);
        let left = std::mem::replace(&mut self.chain, session.chain_id);
        let is_another = left != self.chain;
        if is_another {
            self.settle_labels(cx);
            self.settle_pictures(cx);
        }
        let leaves_one = is_another & !left.is_empty();
        if leaves_one {
            self.follow_accounts(cx);
        }
        if session.account == self.me {
            return cx.notify();
        }
        self.me = session.account;
        self.settle_in_place(cx);
        let begun_as_another = self.opening.take_if(|_| somebody_else);
        self.open_page.present = Default::default();
        let kept = self.me.map(|me| format!("reader/{me}/fences-settled"));
        self.fences.screens().keep_at(kept, cx);
        self.places.home = None;
        self.removed = Default::default();
        self.reseat(cx);
        if let Some(opening) = begun_as_another {
            self.visit(opening.page, opening.landing, cx);
        }
        self.read_discussion(cx);
        self.read_cursor(cx);
        cx.notify();
    }

    pub(crate) fn nobody(&self) -> Option<Nobody> {
        Nobody::of(&self.chain, self.me, self.key.as_ref())
    }

    /// Whether no key opens here, so a page is read and nothing on it is changed.
    pub(crate) fn only_reads(&self) -> bool {
        self.key == Some(KeyState::Absent)
    }

    pub(crate) fn home(&self) -> Option<Place> {
        self.me.map(Place::Home)
    }

    pub(crate) fn follow_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow_then(
            cx,
            |view| &mut view.accounts,
            |view, cx| view.fences.screens().wear(view.accounts.faces(), cx),
        );
    }

    fn open_link(&mut self, route: &str, cx: &mut Context<Self>) {
        let Some(target) = target_of_route(route) else {
            return self.visits.leads_nowhere(route, cx);
        };
        let returned = None;
        let tail: Vec<&str> = route.trim_matches('/').split('/').collect();
        self.opens_in_the_language_of(&tail, cx);
        self.routed = Some(target);
        self.card = Default::default();
        self.reach(Landing { target, returned }, cx);
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        match Visit::at(&place) {
            Some(Visit { page, number }) => {
                let (target, returned) = (Target::Page(page), Some(number));
                self.reach(Landing { target, returned }, cx);
            }
            None => {
                self.visits.returned();
                self.close(cx);
            }
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => self.close(cx),
            false => self.visits.back(cx),
        }
    }

    /// From a page a link or a return landed on to the pages it is among.
    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.close(cx);
    }

    pub(crate) fn where_it_stands(&self) -> view::Stands {
        let number = self.visit.shown();
        let page = self.page_stood_at();
        let visit = page.map(|page| Visit { page, number });
        visit.map_or_else(view::Stands::root, Visit::stands)
    }

    pub(crate) fn settle_showing(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
        let page = self.page_stood_at();
        let title = match &self.doc {
            Some(doc) => Some(self.on_paper().unwrap_or(doc).called()),
            None if self.was_opened_to_make_a_page => Some(words::UNTITLED.to_owned()),
            None => self.listed_title(),
        };
        cx.set_showing(page.map_or_else(String::new, |page| page.to_string()));
        cx.set_title(title.unwrap_or_default());
    }

    pub(crate) fn settle_labels(&mut self, cx: &mut Context<Self>) {
        let mut links: Vec<String> = Vec::new();
        if let Some(doc) = self.on_paper() {
            let links_of = doc.drawn().into_iter().flat_map(Row::links);
            links.extend(links_of.cloned());
        } else {
            links.extend(self.places.links(&self.chain));
        }
        links.extend(self.open_page.link_under.iter().map(|(_, url)| url.clone()));
        for (_, line) in self.card.lines.held() {
            links.extend(markdown::labels::bare_links(std::slice::from_ref(line)));
        }
        if let Some(viewed) = self.open_page.history.viewed.ready() {
            links.extend(markdown::labels::bare_links(&viewed.blocks));
        }
        let chain = self.chain.clone();
        let one_read_for_every_link = links.len() as u64;
        self.labels.show(
            &chain,
            links,
            one_read_for_every_link,
            cx,
            |pages: &mut Pages| &mut pages.labels,
        );
        self.settle_in_place(cx);
    }

    pub(crate) fn title_of(&self, page: PageId) -> Option<String> {
        self.places.title_of(page).map(words::shown_title)
    }

    pub(crate) fn link(&self, page: PageId) -> Option<String> {
        ducklink::mint(&self.chain, pages_contract::PROGRAM, &[&page.to_string()])
    }

    /// The link of a page a search found, at the block its words are in.
    pub(crate) fn link_to_hit(&self, page: PageId, block: Option<BlockId>) -> Option<String> {
        let (page, block) = (page.to_string(), block.map(|block| block.to_string()));
        let mut path = vec![page.as_str()];
        path.extend(block.as_deref());
        ducklink::mint(&self.chain, pages_contract::PROGRAM, &path)
    }

    pub(crate) fn shown_page(&self) -> Option<PageId> {
        self.doc.as_ref().map(|doc| doc.page.id)
    }

    fn page_stood_at(&self) -> Option<PageId> {
        self.shown_page().or(self.kept)
    }

    pub(crate) fn shows_the_list(&self) -> bool {
        self.page_stood_at().is_none() & !self.was_opened_to_make_a_page
    }

    pub(crate) fn unopened(&self) -> Option<&Unopened> {
        self.opening.as_ref()?.unopened.as_ref()
    }

    pub(crate) fn listed_title(&self) -> Option<String> {
        self.page_stood_at().and_then(|page| self.title_of(page))
    }

    fn stands_unread(&self) -> bool {
        self.doc.is_none() & self.kept.is_some()
    }

    pub(crate) fn wanted_page(&self) -> Option<PageId> {
        let opening = self.opening.as_ref().map(|opening| opening.page);
        opening.or(self.shown_page())
    }

    pub(crate) fn open(&mut self, page: PageId, cx: &mut Context<Self>) {
        self.visit(page, None, cx);
    }

    pub(crate) fn visit(&mut self, page: PageId, landing: Option<Landing>, cx: &mut Context<Self>) {
        self.opening = None;
        self.was_opened_to_make_a_page &= self.just_made == Some(page);
        cx.notify();
        if self.shown_page() == Some(page) {
            return;
        }
        match self.take_left(page) {
            Some(doc) => self.show(doc, landing, cx),
            None => self.fetch(page, landing, cx),
        }
    }

    fn fetch(&mut self, page: PageId, landing: Option<Landing>, cx: &mut Context<Self>) {
        let host = cx.host();
        let read = async move {
            let opened = store::open(host.clone(), page).await?;
            let seed = store::random(host).await?;
            Ok::<_, Error>(opened.map(|opened| (opened, seed)))
        };
        let read = cx.land(read, move |view, read, cx| {
            match read {
                Ok(Some(((row, sync), seed))) => {
                    view.opening = None;
                    let read = Doc::of(row, sync, seed >> 1);
                    let doc = view.take_left(page).unwrap_or(read);
                    view.show(doc, landing, cx)
                }
                Ok(None) => view.does_not_open(Unopened::Gone, cx),
                Err(refusal) => {
                    view.does_not_open(Unopened::Refused(design::sentence(&refusal)), cx)
                }
            }
            cx.notify();
        });
        let on_the_list = self.shows_the_list() & self.places.lists_pages();
        let has_what_stays = self.doc.is_some() | on_the_list;
        if !has_what_stays {
            self.begin_visit(page, landing);
            self.kept = Some(page);
        }
        self.opening = Some(Opening {
            page,
            landing,
            unopened: None,
            returns: None,
            _read: read,
        });
    }

    fn does_not_open(&mut self, why: Unopened, cx: &mut Context<Self>) {
        self.was_opened_to_make_a_page = false;
        let stands_there = self.stands_unread();
        match self.opening.as_mut().filter(|_| stands_there) {
            Some(opening) => {
                let is_gone = matches!(why, Unopened::Gone);
                opening.returns = is_gone.then(|| opens_once_back(opening.page, cx));
                opening.unopened = Some(why);
            }
            None => {
                self.opening = None;
                self.says_of_the_page(match why {
                    Unopened::Gone => words::GONE.to_owned(),
                    Unopened::Refused(sentence) => sentence,
                });
            }
        }
    }

    pub(crate) fn open_again(&mut self, cx: &mut Context<Self>) {
        if let Some(opening) = self.opening.take() {
            self.visit(opening.page, opening.landing, cx);
        }
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.opening = None;
        self.was_opened_to_make_a_page = false;
        self.leave_page(cx);
        self.put_by(cx);
        self.kept = None;
        self.visits.replaces();
        self.side = crate::Side::None;
        self.settle_labels(cx);
        self.stand_pages(cx);
        cx.notify();
    }

    pub(crate) fn show(&mut self, mut doc: Doc, landing: Option<Landing>, cx: &mut Context<Self>) {
        let began_unread = self.stands_unread() & (self.kept == Some(doc.page.id));
        if !began_unread {
            self.begin_visit(doc.page.id, landing);
        }
        self.leave_page(cx);
        self.put_by(cx);
        doc.by = doc.by.or(self.me);
        if let Some(as_left) = self.toggles.get(&doc.page.id) {
            doc.stands_unfolded(as_left);
        }
        let is_just_made = self.just_made.take() == Some(doc.page.id);
        self.was_opened_to_make_a_page = false;
        self.removed.told = None;
        self.doc = Some(doc);
        self.stands(cx);
        self.open_page.is_just_made = is_just_made;
        if is_just_made {
            self.open_page.pending_focus = Some(find::Place::Block(pages_contract::TITLE));
        }
        if self.side == crate::Side::History {
            self.open_history(cx);
        }
        if let Some(landing) = landing {
            self.land_at(landing, cx);
        }
    }

    pub(crate) fn stands(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let page = doc.page.id;
        self.kept = Some(page);
        self.open_page.focus = Focus::on(doc.rows.first().map(|row| row.id));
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

    pub(crate) fn is_removing(&self) -> bool {
        (self.shown_page()).is_some_and(|page| self.removals.contains_key(&page))
    }

    pub(crate) fn remove_page(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.as_ref().filter(|_| !self.is_removing()) else {
            return;
        };
        let (page, title, by) = (doc.page.id, doc.called(), self.me);
        self.open_page.asks_to_remove = false;
        let host = cx.host();
        let removed = async move {
            let answer = store::remove(host.clone(), page).await;
            host.ended(pages_contract::PROGRAM, answer).await
        };
        let removal = cx.hear(removed, move |view, ended, cx| {
            view.removals.remove(&page);
            view.note = words::not_done(&ended);
            match view.note.is_some() {
                true => view.hear_the_page_anew(page, cx),
                false => {
                    view.lets_go_of(page, cx);
                    let became = Became::Deleted;
                    let told = Told {
                        page,
                        title,
                        became,
                    };
                    view.removed.told = Some(told).filter(|_| view.me == by);
                }
            }
            cx.notify();
        });
        self.removals.insert(page, removal);
        cx.notify();
    }

    pub(crate) fn lets_go_of(&mut self, page: PageId, cx: &mut Context<Self>) {
        let is_open = self.shown_page() == Some(page);
        self.forget(page);
        self.stand_pages(cx);
        if is_open {
            self.close(cx);
        }
    }

    pub(crate) fn new_page(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.making.is_none() {
            self.making = Some(self.make(place, None, cx));
            cx.notify();
        }
    }

    pub(crate) fn create_asked(&mut self, ask: view::methods::CreateAsk, cx: &mut Context<Self>) {
        let asked = view::create::Asked::new(cx.host().clone(), ask.ask);
        if !Self::CREATES.contains(&ask.label.as_str()) {
            return;
        }
        self.was_opened_to_make_a_page |= self.shows_the_list() & self.wanted_page().is_none();
        self.make(Place::Shared, Some(asked), cx).detach();
        cx.notify();
    }

    fn make(
        &mut self,
        place: Place,
        asked: Option<view::create::Asked>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let stood_at = (self.me, self.wanted_page());
        let began = self.was_opened_to_make_a_page;
        let host = cx.host();
        let made = async move {
            let page = store::random(host.clone()).await? >> 1;
            let answer = store::make(host.clone(), page, place).await;
            let ended = host.ended(pages_contract::PROGRAM, answer).await;
            Ok::<_, Error>((page, ended))
        };
        cx.land(made, move |view, made, cx| {
            let is_pressed = asked.is_none();
            if is_pressed {
                view.making = None;
            }
            let opens = match (is_pressed, began) {
                (true, _) => (view.me, view.wanted_page()) == stood_at,
                (false, true) => view.was_opened_to_make_a_page,
                (false, false) => true,
            };
            match made {
                Ok((page, ended)) => view.make_ended(page, &ended, asked, opens, cx),
                Err(refusal) => view.does_not_make(design::sentence(&refusal)),
            }
            cx.notify();
        })
    }

    fn make_ended(
        &mut self,
        page: PageId,
        ended: &Ended,
        asked: Option<view::create::Asked>,
        opens: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(why) = words::not_done(ended) {
            return self.does_not_make(why);
        }
        if let Some(asked) = asked {
            asked.made(page.to_string());
        }
        if opens {
            self.just_made = Some(page);
            self.open(page, cx);
        }
    }

    fn does_not_make(&mut self, why: String) {
        self.was_opened_to_make_a_page = false;
        self.note = Some(why);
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

fn opens_once_back(page: PageId, cx: &mut Context<Pages>) -> view::Standing {
    cx.watch(pages_contract::ask::Page { page }, |view, row, cx| {
        if matches!(row, Ok(Some(_))) {
            view.open_again(cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use pages::{PageId, PageResponse, PageRows, Place, Query, Reply};
    use view::methods::{HostRandom, Submit, Submitted};
    use view::prelude::*;
    use view::testing::TestAppContext;

    use crate::{Pages, Side, words};

    mod another_page;
    mod beside;
    mod called;
    mod calls;
    mod carded;
    mod carried;
    mod enter;
    mod folds;
    mod history;
    mod in_place;
    mod korean;
    mod languages;
    mod left;
    mod long;
    mod marks;
    mod menus;
    mod message_links;
    mod offer;
    mod on_days;
    mod opening;
    mod outside;
    mod pictures;
    mod removed;
    mod sub_page;
    mod talk_line;
    mod ticks;
    mod tree_keys;
    mod tree_steps;
    mod two_writers;
    mod undone;
    mod visits;

    const FRAME: [u8; 32] = [9; 32];
    const UNTIL: u64 = 50;

    fn title() -> pages::PageBlock {
        pages::PageBlock {
            id: pages::TITLE,
            parent: None,
            pos: vec![1],
            kind: pages::Kind::Title,
            text: pages_contract::UNTITLED.into(),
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
        host.never::<view::methods::Query<identity_role::Contract>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<messaging_trait::Asked>>();
        host.never::<view::methods::Query<agents_trait::Asked>>();
        host.never::<view::methods::Query<hierarchy_trait::Asked>>();
        host.never::<view::methods::Query<programs_role::Contract>>();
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
            (view.said_last(), view.doc.as_ref().map(|doc| doc.page.id))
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
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(false)));
        cx.host()
            .handle::<Submit<pages::Pages>>(move |_| Ok(refused.clone()));
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.new_page(Place::Shared, cx));
        cx.run_until_parked();
        let (note, open) = shown(&mut cx, &pages);
        let note = note.expect("the refusal is said");
        let said = "a home page is its account's to make";
        assert_eq!((note.trim_end_matches('.'), open), (said, None));
    }

    #[test]
    fn opening_another_page_closes_the_bubble_open_on_this_one() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.open_page.talk.open = Some(5);
            view.show_side(Side::Discussion, cx);
            view.open(7, cx);
        });
        cx.run_until_parked();
        let seen = pages.read(|view| (view.side, view.open_page.talk.open));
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
            (
                view.open_page.history.note.text().to_owned(),
                view.note.clone(),
            )
        });
        assert_eq!(kept, "for the board");
        let said = said.unwrap_or_default();
        assert!(said.contains("Only its owner freezes it"), "{said}");
    }

    /// Page 7 with no history yet beside it, whose version 1 pages lists once `listed` is set.
    fn beside_no_history() -> (TestAppContext, Rc<Cell<bool>>) {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let listed = Rc::new(Cell::new(false));
        let lists = listed.clone();
        cx.host()
            .handle::<view::methods::Query<pages::Pages>>(move |query| match query {
                Query::Page { page } => Ok(Reply::Page(Some(made_page(page)))),
                Query::Blocks { .. } => Ok(Reply::Blocks(answered(vec![title()]))),
                Query::Titles { .. } => Ok(Reply::Titles(answered(Vec::new()).into())),
                Query::RunHeads { .. } => Ok(Reply::RunHeads(answered(Vec::new()).into())),
                Query::Versions { .. } => {
                    let version = pages::Version {
                        n: 1,
                        seq: 0,
                        by: 18,
                        height: 4,
                        note: "for the board".into(),
                        marks: Vec::new(),
                    };
                    let versions = lists.get().then_some(version).into_iter().collect();
                    Ok(Reply::Versions(answered(versions)))
                }
                _ => Err(view::host::malformed("not asked in this test".to_owned())),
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
        assert!(cx.has_text(&words::NO_HISTORY), "{:?}", cx.texts());
        assert!(cx.has_text(&words::freeze(1)));
        (cx, listed)
    }

    fn freezes(cx: &mut TestAppContext) {
        cx.simulate_input("pages-freeze-note", "for the board");
        cx.simulate_click("pages-freeze");
        cx.run_until_parked();
    }

    #[test]
    fn a_version_listed_before_its_op_ends_is_frozen_then() {
        let (mut cx, listed) = beside_no_history();
        cx.host().never::<Submit<pages::Pages>>();
        freezes(&mut cx);
        assert!(cx.interactivity("pages-freeze").aria.busy);
        listed.set(true);
        cx.host().stand::<pages::Pages>().moved();
        let stands = |cx: &mut TestAppContext, when: &str| {
            cx.run_until_parked();
            assert!(cx.has_text(&words::freeze(2)), "{when}: {:?}", cx.texts());
            assert!(!cx.interactivity("pages-freeze").aria.busy, "{when}");
            let note = cx.field_text("pages-freeze-note");
            assert_eq!(note.as_deref(), Some(""), "{when}");
        };
        stands(&mut cx, "as it is listed");
        cx.host().handle::<Submit<pages::Pages>>(|_| {
            Ok(view::testing::applied(view::methods::encode(&1_u64)))
        });
        cx.host().answer_held::<Submit<pages::Pages>>();
        stands(&mut cx, "as its op ends");
    }

    #[test]
    fn a_page_just_frozen_is_not_said_to_have_no_history_before_the_version_is_listed() {
        let (mut cx, listed) = beside_no_history();
        cx.host().handle::<Submit<pages::Pages>>(|_| {
            Ok(view::testing::applied(view::methods::encode(&1_u64)))
        });
        freezes(&mut cx);
        assert!(!cx.has_text(&words::NO_HISTORY), "{:?}", cx.texts());
        assert!(cx.has_text(&words::freeze(2)), "{:?}", cx.texts());
        listed.set(true);
        cx.host().stand::<pages::Pages>().moved();
        cx.run_until_parked();
        assert!(cx.find("pages-version-1").is_some());
        assert!(cx.has_text(&words::freeze(2)), "{:?}", cx.texts());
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
        host.never::<view::methods::Query<identity_role::Contract>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<messaging_trait::Asked>>();
        host.never::<view::methods::Query<agents_trait::Asked>>();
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

    fn ran(run: u64) -> pages::RunHead {
        pages::RunHead {
            run,
            by: 18,
            from_seq: run,
            to_seq: run,
            height: run,
            state: pages::RunState::Closed,
            first: Some(5),
            blocks: 1,
        }
    }

    fn heads(runs: Vec<pages::RunHead>, next: Option<u8>) -> Result<Reply, Error> {
        Ok(Reply::RunHeads(PageRows {
            items: runs,
            next: next.map(|next| vec![next]),
        }))
    }

    fn reads_runs(cx: &TestAppContext) -> usize {
        let asked = cx.host().requests::<view::methods::Query<pages::Pages>>();
        let runs = |query: &&Query| matches!(query, Query::RunHeads { .. });
        asked.iter().filter(runs).count()
    }

    #[test]
    fn a_run_link_opens_history_at_its_run_reading_on_until_the_run_is_loaded() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<identity_role::Contract>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<messaging_trait::Asked>>();
        host.never::<view::methods::Query<agents_trait::Asked>>();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::RunHeads { list, .. } => match list.after {
                None => heads(vec![ran(9)], Some(1)),
                Some(_) => heads(vec![ran(3)], None),
            },
            Query::RunBlocks { run, .. } => Ok(Reply::RunBlocks(PageRows {
                items: vec![pages::RunBlock {
                    block: 5,
                    before: pages::Before::Shape([run as u8; 32]),
                    after: pages::After::Open,
                }],
                next: None,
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
        let opened = cx.update(&pages, |view, _, _| {
            (view.side, view.open_page.history.opened_run())
        });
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
        host.never::<view::methods::Query<identity_role::Contract>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<messaging_trait::Asked>>();
        host.never::<view::methods::Query<agents_trait::Asked>>();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::RunHeads { list, .. } => match list.after {
                None => heads(vec![ran(9)], Some(1)),
                Some(_) => heads(vec![ran(3)], None),
            },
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
            let runs = view.open_page.history.runs();
            runs.iter().map(|run| run.run).collect::<Vec<u64>>()
        });
        assert_eq!(listed, vec![9, 3]);
        assert_eq!(reads_runs(&cx), 2, "the first page, then the next one once");
    }

    fn run_at(run: u64, to_seq: u64, state: pages::RunState) -> pages::RunHead {
        pages::RunHead {
            to_seq,
            state,
            ..ran(run)
        }
    }

    #[test]
    fn a_page_that_moves_holds_as_many_runs_as_were_read_from_the_top_and_reads_on_from_there() {
        use pages::RunState::{Closed, Open};
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<identity_role::Contract>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Query<messaging_trait::Asked>>();
        host.never::<view::methods::Query<agents_trait::Asked>>();
        let moved = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let edited = moved.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::RunHeads { list, .. } => {
                let now = edited.load(std::sync::atomic::Ordering::SeqCst);
                match (now, list.after) {
                    (false, None) => heads(vec![run_at(9, 9, Open), ran(5)], Some(1)),
                    (true, None) => {
                        let runs = vec![ran(12), run_at(9, 11, Closed), ran(5)];
                        heads(runs, Some(2))
                    }
                    (_, Some(_)) => heads(vec![ran(3)], None),
                }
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
        let listed = || {
            pages.read(|view| {
                let runs = view.open_page.history.runs().iter();
                let runs = runs.map(|run| (run.run, run.to_seq, run.state));
                runs.collect::<Vec<_>>()
            })
        };
        let newest = [(12, 12, Closed), (9, 11, Closed), (5, 5, Closed)];
        assert_eq!(
            listed(),
            newest,
            "the run that grew and closed is replaced, not repeated, and three runs were read"
        );
        cx.update(&pages, |view, _, cx| view.more_runs(cx));
        cx.run_until_parked();
        assert_eq!(listed(), [&newest[..], &[(3, 3, Closed)]].concat());
    }

    fn part_at(block: u64, newest: u64) -> messaging_trait::Head {
        messaging_trait::Head {
            newest: Some(newest),
            shown: Some(1),
            ..messaging_trait::Head::at(pages::discussed::block_address(3, block))
        }
    }

    fn speakers_read(cx: &TestAppContext, block: u64) -> usize {
        let asked = cx
            .host()
            .requests::<view::methods::Query<messaging_trait::Asked>>();
        let at = pages::discussed::block_address(3, block);
        let of_block = |query: &&messaging_trait::Query| match query {
            messaging_trait::Query::Speakers { at: held, .. } => *held == at,
            _ => false,
        };
        asked.iter().filter(of_block).count()
    }

    #[test]
    fn a_blocks_commenters_are_read_as_it_nears_the_screen_and_again_as_its_conversation_moves() {
        const FAR: u64 = 60;
        let mut cx = TestAppContext::new();
        let host = cx.host();
        let unasked = || view::host::malformed("not asked in this test".to_owned());
        host.handle::<view::methods::Query<identity_role::Contract>>(move |_| Err(unasked()));
        host.handle::<view::methods::Query<chat::Chat>>(move |_| Err(unasked()));
        host.handle::<view::methods::Query<pages::Pages>>(move |_| Err(unasked()));
        host.handle::<view::methods::Query<agents_trait::Asked>>(move |_| Err(unasked()));
        let _stood = (
            host.stand::<identity_role::Contract>(),
            host.stand::<chat::Chat>(),
            host.stand::<pages::Pages>(),
        );
        let block_five_head = Rc::new(Cell::new(1));
        let head = block_five_head.clone();
        host.handle::<view::methods::Query<messaging_trait::Asked>>(move |query| match query {
            messaging_trait::Query::Heads { .. } => {
                let items = [part_at(5, head.get()), part_at(6, 1), part_at(FAR, 1)];
                let items = items.into_iter().map(Into::into).collect();
                Ok(messaging_trait::Reply::Heads(
                    messaging_trait::PageResponse {
                        height: 1,
                        items,
                        next: None,
                    },
                ))
            }
            messaging_trait::Query::Speakers { .. } => {
                let speaker = |account, first| messaging_trait::Speaker {
                    who: messaging_trait::Principal::Account(account),
                    first,
                };
                Ok(messaging_trait::Reply::Speakers(
                    messaging_trait::PageRows {
                        items: vec![speaker(15, 4).into(), speaker(18, 1).into()],
                        next: None,
                    },
                ))
            }
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let talk = host.stand::<messaging_trait::Asked>();
        let pages = cx.open::<Pages>();
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            let line = |id| written(id, None, vec![id as u8], pages::Kind::Paragraph, 15);
            let blocks = std::iter::once(title()).chain((5..=FAR).map(line));
            let tree = crate::sync::Tree::of(blocks.collect());
            view.doc = Some(crate::doc::Doc::of(
                made_page(3),
                crate::sync::Sync::of(3, 9, tree),
                100,
            ));
            view.lines_seen(0..3, cx);
            view.read_parts(cx);
        });
        cx.run_until_parked();
        block_five_head.set(2);
        talk.moved();
        cx.run_until_parked();
        let read = |cx: &TestAppContext| [5, 6, FAR].map(|block| speakers_read(cx, block));
        assert_eq!(read(&cx), [2, 1, 0]);
        cx.update(&pages, |view, _, cx| view.lines_seen(40..50, cx));
        cx.run_until_parked();
        assert_eq!(read(&cx), [2, 1, 1]);
        let by = pages.read(|view| view.open_page.talk.commenters[&5].by.clone());
        assert_eq!(by, [18, 15], "who wrote first comes first");
    }

    fn link_to(page: PageId) -> String {
        ducklink::mint(left::CHAIN, pages::PROGRAM, &[&page.to_string()]).expect("a link")
    }

    fn opened_on_its_network(cx: &mut TestAppContext) -> Entity<Pages> {
        let pages = cx.open::<Pages>();
        cx.host().stream::<HostSession>().send(Session {
            chain_id: left::CHAIN.into(),
            connected: true,
            ..Session::default()
        });
        cx.run_until_parked();
        pages
    }

    fn steps(cx: &TestAppContext) -> Vec<view::methods::Navigation> {
        cx.host().requests::<view::methods::HostNavigate>()
    }

    fn visit(page: PageId, number: u64) -> view::methods::Navigation {
        let visit = crate::visited::Visit { page, number };
        view::methods::Navigation::Visit(visit.place())
    }

    /// What a step to the page under a finger names.
    fn page(page: PageId) -> view::methods::Navigation {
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
        assert_eq!(
            pages.read(|view| view.open_page.talk.open),
            Some(pages::TITLE)
        );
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
        let pages = opened_on_its_network(&mut cx);
        cx.simulate_touch(true);
        routes.send("1".to_owned());
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(1)));
        assert_eq!(steps(&cx).last(), Some(&page(1)));
        assert_eq!(cx.back_handler(), None, "Back from it is the host's");
        cx.update(&pages, |view, _, cx| view.follow(link_to(2), cx));
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(2)));
        assert_eq!(steps(&cx).last(), Some(&page(2)));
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
        let pages = opened_on_its_network(&mut cx);
        cx.simulate_touch(true);
        routes.send("1".to_owned());
        cx.run_until_parked();
        found.set(false);
        cx.update(&pages, |view, _, cx| view.follow(link_to(2), cx));
        cx.run_until_parked();
        let gone = Some(words::GONE.to_owned());
        assert_eq!(shown(&mut cx, &pages), (gone, Some(1)));
        assert_eq!(steps(&cx).last(), Some(&page(1)));
    }

    #[test]
    fn of_two_links_followed_before_the_first_lands_only_the_page_shown_is_a_visit() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let routes = cx.host().stream::<HostRoute>();
        let pages = opened_on_its_network(&mut cx);
        cx.simulate_touch(true);
        routes.send("1".to_owned());
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| {
            view.follow(link_to(2), cx);
            view.follow(link_to(3), cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(3)));
        assert!(!steps(&cx).contains(&page(2)));
        assert_eq!(steps(&cx).last(), Some(&page(3)));
    }

    #[test]
    fn a_place_the_host_returns_to_opens_its_page_and_stands_in_its_visit() {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let routes = cx.host().stream::<HostRoute>();
        let returns = cx.host().stream::<view::methods::HostReturn>();
        let pages = opened_on_its_network(&mut cx);
        cx.simulate_touch(true);
        routes.send("1".to_owned());
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.follow(link_to(2), cx));
        cx.run_until_parked();
        returns.send(b"1 1".to_vec());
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
        assert_eq!(steps(&cx).last(), Some(&page(1)));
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
