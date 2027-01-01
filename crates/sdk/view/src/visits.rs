//! A view's part in its window's history, which the host keeps: the page it names as it settles, and
//! whether Back on a page is the view's own pop to that page's parent or the window's, which it is
//! only while the window holds a visit before this one (`host.before`). A step of the view's own is a
//! visit over the one it was taken in, so that one is before it from the drawing that shows the step,
//! ahead of the host's word. How a page stands, such as on which of its tabs, is no step and the host
//! never hears of it: it is kept here for the return to that page. A link the app opens here that
//! names no place of the view is said until the reader goes on. Under a finger one page fills the
//! screen, so there a page is one visit whatever on it a link led to, and the page a step up left is
//! closed: a phone's Back never shows one screen twice.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::design::{self, Ladder};
use crate::methods::{HostBefore, HostNavigate, HostReturn, HostRoute, Method, Navigation};
use crate::prelude::Theme;
use crate::snapshot::Landing;
use crate::{ClickEvent, Context, Div, View, Window};

/// Where a view stands: the page it shows, how many pages that is over its root, and how the page
/// stands. The window's history has one visit for a page, however it stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stands {
    depth: usize,
    page: Vec<u8>,
    visit: Option<Vec<u8>>,
    on: Option<Vec<u8>>,
}

impl Stands {
    /// The view's first page.
    #[must_use]
    pub fn root() -> Self {
        Self::default()
    }

    /// The page `depth` pages over the root whose name, in bytes only this view reads, opens it again.
    #[must_use]
    pub fn page(depth: usize, page: impl Into<Vec<u8>>) -> Self {
        Self {
            depth,
            page: page.into(),
            ..Self::default()
        }
    }

    /// One of several visits to a page, which `visit` tells from the others by its number
    /// ([`VisitNumber`]) or by what on the page a link led to. Under a pointer it is the name, since Back
    /// walks each of them. Under a finger they are one screen: `page` names it there, and `visit` is how
    /// it stands.
    #[must_use]
    pub fn visit(depth: usize, page: impl Into<Vec<u8>>, visit: impl Into<Vec<u8>>) -> Self {
        Self {
            visit: Some(visit.into()),
            ..Self::page(depth, page)
        }
    }

    /// The name the host hears, and how that page stands.
    fn named(self, touch: bool) -> (Vec<u8>, Option<Vec<u8>>) {
        let Self {
            page, visit, on, ..
        } = self;
        match (visit, touch) {
            (Some(visit), true) => (page, on.or(Some(visit))),
            (Some(visit), false) => (visit, on),
            (None, _) => (page, on),
        }
    }

    /// The same page on one of its tabs, over a range or under a filter: `place` is what a return to
    /// the page opens in place of its name.
    #[must_use]
    pub fn on(self, place: impl Into<Vec<u8>>) -> Self {
        Self {
            on: Some(place.into()),
            ..self
        }
    }
}

/// What a view keeps of its window's history: nothing of the visits themselves, which are the host's.
#[derive(Default)]
pub struct Visits {
    served: Option<bool>,
    before: Option<bool>,
    depth: usize,
    landed: usize,
    named: Vec<u8>,
    /// How each page stands, or stood as the reader left it, by the page's name.
    stood: BTreeMap<Vec<u8>, Vec<u8>>,
    arriving: Option<Arriving>,
    /// Where the view opened, until the first tick has told it whether a finger points.
    opened_on: Option<Stands>,
    unsent: Vec<Navigation>,
    nowhere: Option<String>,
    /// Made by [`Visits::follow`]: one a view holds before that has nothing to keep.
    follows: bool,
}

enum Arriving {
    Routed,
    Returned,
    Replacing,
    SteppingUnder,
}

impl Visits {
    /// The history of a view that opens where it `stands`: the reader's first step from there is a
    /// visit over it. A view that goes on from another instance's state stands on a page a link
    /// landed on as that one did, so Back there still leads where it led.
    #[must_use]
    pub fn follow<V: View>(
        cx: &mut Context<V>,
        stands: Stands,
        of: fn(&mut V) -> &mut Visits,
        mut returned: impl FnMut(&mut V, Vec<u8>, &mut Context<V>) + 'static,
    ) -> Self {
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await.unwrap_or_default();
            let serves = hosted.has(<HostNavigate as Method>::KIND);
            let says_before = hosted.has(<HostBefore as Method>::KIND);
            let _ = this.update(cx, |view, cx| {
                of(view).answered(serves, cx);
                if !serves {
                    return;
                }
                match says_before {
                    true => cx
                        .follow::<HostBefore>((), move |view, before, cx| match before {
                            Ok(before) => {
                                of(view).before = Some(before);
                                of(view).keeps_landing(cx);
                                cx.notify();
                            }
                            Err(refusal) => cx.log_refused("whether a visit is before", &refusal),
                        })
                        .detach(),
                    false => of(view).before = Some(true),
                }
                cx.follow::<HostReturn>((), move |view, page, cx| match page {
                    Ok(page) => {
                        let place = of(view).stood_at(page);
                        returned(view, place, cx);
                    }
                    Err(refusal) => cx.log_refused("the place to return to", &refusal),
                })
                .detach();
                cx.notify();
            });
        })
        .detach();
        let Landing { landed, before } = cx.inner.landing.get().unwrap_or_default();
        Self {
            depth: stands.depth,
            opened_on: Some(stands),
            landed,
            before,
            follows: true,
            ..Self::default()
        }
    }

    fn keeps_landing<V: 'static>(&self, cx: &Context<V>) {
        let (landed, before) = (self.landed, self.before);
        if self.follows {
            cx.inner.landing.set(Some(Landing { landed, before }));
        }
    }

    fn names_where_it_opened(&mut self, touch: bool) {
        let Some(stands) = self.opened_on.take() else {
            return;
        };
        let (page, on) = stands.named(touch);
        let is_its_root = page.is_empty();
        if !is_its_root {
            self.unsent.push(Navigation::Replace(page.clone()));
        }
        self.named.clone_from(&page);
        self.keeps(page, on);
    }

    /// Keeps how a page stands, and says whether it stood otherwise.
    fn keeps(&mut self, page: Vec<u8>, on: Option<Vec<u8>>) -> bool {
        let stood = match on.clone() {
            Some(on) => self.stood.insert(page, on),
            None => self.stood.remove(&page),
        };
        stood != on
    }

    fn stood_at(&self, page: Vec<u8>) -> Vec<u8> {
        self.stood.get(&page).cloned().unwrap_or(page)
    }

    fn answered<V: 'static>(&mut self, serves: bool, cx: &mut Context<V>) {
        self.names_where_it_opened(cx.touch());
        self.served = Some(serves);
        let unsent = std::mem::take(&mut self.unsent);
        for step in unsent.into_iter().filter(|_| serves) {
            cx.host().notify::<HostNavigate>(step);
        }
    }

    /// The links the app opens here: `place_of` reads the place a route names and `go` shows it. A
    /// route that names none shows the first page, as the view's own link does, and is said there.
    pub fn follow_links<V: View, P: Default>(
        cx: &mut Context<V>,
        of: fn(&mut V) -> &mut Visits,
        place_of: impl Fn(&str) -> Option<P> + 'static,
        go: impl Fn(&mut V, P, &mut Context<V>) + 'static,
    ) {
        cx.follow::<HostRoute>((), move |view, route, cx| match route {
            Ok(route) => {
                of(view).routed();
                match place_of(&route) {
                    Some(place) => go(view, place, cx),
                    None => {
                        go(view, P::default(), cx);
                        of(view).leads_nowhere(&route, cx);
                    }
                }
            }
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
    }

    pub fn routed(&mut self) {
        self.nowhere = None;
        self.arriving = Some(Arriving::Routed);
    }

    /// The link the app opened here names no place of the view, told after any move it made. A route
    /// of nothing is the view's own link, and names the view.
    pub fn leads_nowhere<V: 'static>(&mut self, route: &str, cx: &mut Context<V>) {
        let is_the_views_own = route.trim_matches('/').is_empty();
        self.nowhere = (!is_the_views_own).then(|| route.to_owned());
        cx.notify();
    }

    /// Says over the page's content that a link led nowhere, until the reader goes on or puts it away.
    pub fn led_nowhere<V: View>(
        &self,
        of: fn(&mut V) -> &mut Visits,
        ladder: &Ladder,
        theme: &Theme,
        cx: &Context<V>,
    ) -> Option<Div> {
        let dismiss = cx.listener(move |view: &mut V, _: &ClickEvent, _: &mut Window, cx| {
            of(view).puts_nowhere_away(cx);
        });
        Some(design::opens_nothing(
            self.nowhere()?,
            ladder,
            theme,
            dismiss,
        ))
    }

    /// The route that led nowhere, for a part of the view that is drawn by an entity of its own.
    pub fn nowhere(&self) -> Option<&str> {
        self.nowhere.as_deref()
    }

    pub fn puts_nowhere_away<V: 'static>(&mut self, cx: &mut Context<V>) {
        self.nowhere = None;
        cx.notify();
    }

    pub fn returned(&mut self) {
        self.nowhere = None;
        self.arriving = Some(Arriving::Returned);
    }

    pub fn replaces(&mut self) {
        self.arriving.get_or_insert(Arriving::Replacing);
    }

    /// The reader leaves a landed page for the one under it: a visit over it under a pointer, while
    /// under a finger the page is closed, as by the view's own Back.
    pub fn steps_under(&mut self) {
        self.arriving = Some(Arriving::SteppingUnder);
    }

    pub fn settle<V: 'static>(&mut self, stands: Stands, cx: &mut Context<V>) {
        self.names_where_it_opened(cx.touch());
        let depth = stands.depth;
        let (page, on) = stands.named(cx.touch());
        let turned = self.keeps(page.clone(), on);
        let moved = std::mem::replace(&mut self.named, page.clone()) != page;
        let left = std::mem::replace(&mut self.depth, depth);
        let landed_there = left > 0 && self.landed >= left;
        let is_the_links_own = matches!(self.arriving, Some(Arriving::Routed | Arriving::Returned));
        if (moved || turned) && !is_the_links_own {
            self.nowhere = None;
        }
        let arriving = match self.arriving.take() {
            Some(Arriving::SteppingUnder) if cx.touch() => Some(Arriving::Replacing),
            arriving => arriving,
        };
        let step = match arriving {
            Some(Arriving::Routed) => {
                self.landed = depth;
                Some(Navigation::Visit(page))
            }
            Some(Arriving::Returned) => {
                self.landed = depth;
                Some(Navigation::Replace(page))
            }
            Some(Arriving::Replacing) => {
                if landed_there {
                    self.landed = depth;
                }
                moved.then_some(Navigation::Replace(page))
            }
            Some(Arriving::SteppingUnder) | None => moved.then(|| {
                let was_landed_on = self.landed_on(depth);
                self.landed = self.landed.min(depth);
                self.before = Some(true);
                if self.landed_on(depth) != was_landed_on {
                    cx.notify();
                }
                Navigation::Visit(page)
            }),
        };
        match (step, self.served) {
            (Some(step), Some(true)) => cx.host().notify::<HostNavigate>(step),
            (Some(step), None) => self.unsent.push(step),
            (Some(_), Some(false)) | (None, _) => {}
        }
        self.keeps_landing(cx);
    }

    pub fn pops(&self, depth: usize) -> bool {
        let floor = match (self.served, self.before) {
            (Some(true), Some(true) | None) => self.landed,
            (Some(true), Some(false)) | (Some(false) | None, _) => 0,
        };
        depth > floor
    }

    /// Whether the page `depth` over the root is one a link landed on, with the window's Back past
    /// what is under it. Until the host has said that a visit is before, or the view made one over it,
    /// it isn't known to be.
    pub fn landed_on(&self, depth: usize) -> bool {
        let is_the_windows = self.before == Some(true) && !self.pops(depth);
        depth > 0 && is_the_windows
    }

    pub fn back<V: 'static>(&self, cx: &mut Context<V>) {
        cx.host().notify::<HostNavigate>(Navigation::Back);
    }
}

/// Which visit a view shows: with the place it names, it tells two visits to one place apart
/// ([`Stands::visit`]).
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VisitNumber {
    shown: u64,
    last: u64,
    landing: Option<String>,
}

impl VisitNumber {
    pub fn shown(&self) -> u64 {
        self.shown
    }

    pub fn opens(&mut self, here: bool, landing: Option<&str>) {
        let led_here = landing.is_none() || self.landing.as_deref() == landing;
        let moves_nobody = here && led_here && self.shown > 0;
        if moves_nobody {
            return;
        }
        self.last += 1;
        self.shown = self.last;
        self.landing = landing.map(str::to_owned);
    }

    pub fn reader_moved_on(&mut self) {
        self.landing = None;
    }

    pub fn returned(&mut self, visit: u64) {
        self.shown = visit;
        self.last = self.last.max(visit);
        self.landing = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::testing::TestAppContext;
    use serde::{Deserialize, Serialize};

    #[derive(Default, Serialize, Deserialize)]
    struct Shelf {
        open: Vec<String>,
        tab: Option<String>,
        line: Option<String>,
        #[serde(skip)]
        visits: Visits,
    }

    impl View for Shelf {
        const NAME: &'static str = "Shelf";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            // As a view that opens again what it kept, which settles before it follows.
            self.settle(cx);
            self.visits = Visits::follow(
                cx,
                self.where_it_stands(),
                |shelf| &mut shelf.visits,
                |shelf, place, cx| {
                    shelf.visits.returned();
                    shelf.show(place, cx);
                },
            );
            let place_of = |route: &str| (!route.starts_with("gone")).then(|| place(route));
            Visits::follow_links(cx, |shelf| &mut shelf.visits, place_of, Self::show);
        }
    }

    impl Shelf {
        fn where_it_stands(&self) -> Stands {
            let page = self.open.join("/");
            let stands = match &self.line {
                Some(line) => Stands::visit(self.open.len(), &*page, format!("{page}#{line}")),
                None => Stands::page(self.open.len(), &*page),
            };
            match &self.tab {
                Some(tab) => stands.on(format!("{page}?{tab}")),
                None => stands,
            }
        }

        fn show(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
            let place = String::from_utf8(place).unwrap_or_default();
            let (page, tab) = match place.split_once('?') {
                Some((page, tab)) => (page, Some(tab.to_owned())),
                None => (place.as_str(), None),
            };
            let (page, line) = match page.split_once('#') {
                Some((page, line)) => (page, Some(line.to_owned())),
                None => (page, None),
            };
            let pages = page.split('/').filter(|page| !page.is_empty());
            self.open = pages.map(str::to_owned).collect();
            (self.tab, self.line) = (tab, line);
            self.settle(cx);
        }

        fn enter(&mut self, page: &str, cx: &mut Context<Self>) {
            self.open.push(page.to_owned());
            (self.tab, self.line) = (None, None);
            self.settle(cx);
        }

        fn turn(&mut self, tab: &str, cx: &mut Context<Self>) {
            self.tab = Some(tab.to_owned());
            self.settle(cx);
        }

        fn pop(&mut self, cx: &mut Context<Self>) {
            self.open.pop();
            (self.tab, self.line) = (None, None);
            self.visits.replaces();
            self.settle(cx);
        }

        fn step_under(&mut self, cx: &mut Context<Self>) {
            self.visits.steps_under();
            self.pop(cx);
        }

        fn landing_led_to(&mut self, page: &str, cx: &mut Context<Self>) {
            self.open.push(page.to_owned());
            self.visits.replaces();
            self.settle(cx);
        }

        fn settle(&mut self, cx: &mut Context<Self>) {
            self.visits.settle(self.where_it_stands(), cx);
            cx.notify();
        }
    }

    impl Render for Shelf {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let back = self.visits.pops(self.open.len()).then(|| {
                cx.listener(|shelf: &mut Shelf, _: &BackEvent, _window, cx| shelf.pop(cx))
            });
            let (ladder, theme) = (window.ladder(), *cx.global::<Theme>());
            let nowhere = (self.visits).led_nowhere(|shelf| &mut shelf.visits, &ladder, &theme, cx);
            div()
                .id("shelf")
                .when_some(back, |root, back| root.on_back(back))
                .children(nowhere)
                .child(self.open.join("/"))
        }
    }

    fn opened() -> (TestAppContext, Entity<Shelf>) {
        let mut cx = TestAppContext::new();
        let view = cx.open::<Shelf>();
        cx.run_until_parked();
        (cx, view)
    }

    fn steps(cx: &TestAppContext) -> Vec<Navigation> {
        cx.host().requests::<HostNavigate>()
    }

    fn place(at: &str) -> Vec<u8> {
        at.as_bytes().to_vec()
    }

    fn enter(cx: &mut TestAppContext, view: &Entity<Shelf>, page: &'static str) {
        cx.update(view, |shelf, _, cx| shelf.enter(page, cx));
        cx.run_until_parked();
    }

    fn route(cx: &mut TestAppContext, to: &str) {
        cx.host().stream::<HostRoute>().send(to.to_owned());
        cx.run_until_parked();
    }

    fn turn(cx: &mut TestAppContext, view: &Entity<Shelf>, tab: &'static str) {
        cx.update(view, |shelf, _, cx| shelf.turn(tab, cx));
        cx.run_until_parked();
    }

    fn back_to(cx: &mut TestAppContext, view: &Entity<Shelf>, page: &str) -> (String, String) {
        cx.host().stream::<HostReturn>().send(place(page));
        cx.run_until_parked();
        assert_eq!(steps(cx).last(), Some(&Navigation::Replace(place(page))));
        view.read(|shelf| (shelf.open.join("/"), shelf.tab.clone().unwrap_or_default()))
    }

    #[test]
    fn a_view_opening_on_its_root_names_nothing_and_then_each_place_once_as_it_settles_there() {
        let (mut cx, view) = opened();
        assert!(steps(&cx).is_empty(), "an unnamed view stands on its root");
        enter(&mut cx, &view, "a");
        cx.update(&view, |shelf, _, cx| shelf.settle(cx));
        cx.run_until_parked();
        assert_eq!(steps(&cx), [Navigation::Visit(place("a"))]);
    }

    #[test]
    fn a_page_is_one_visit_however_many_of_its_tabs_are_turned_and_back_from_any_leaves_it() {
        let (mut cx, view) = opened();
        for tab in ["log", "files", "log"] {
            turn(&mut cx, &view, tab);
        }
        assert!(steps(&cx).is_empty(), "the tabs of the first page");
        enter(&mut cx, &view, "a");
        for tab in ["log", "files"] {
            turn(&mut cx, &view, tab);
        }
        assert_eq!(steps(&cx), [Navigation::Visit(place("a"))]);
        cx.simulate_back();
        cx.run_until_parked();
        assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(Vec::new())));
        view.read(|shelf| assert!(shelf.open.is_empty()));
    }

    #[test]
    fn a_page_returned_to_stands_on_the_tab_it_was_left_on() {
        let (mut cx, view) = opened();
        turn(&mut cx, &view, "log");
        enter(&mut cx, &view, "a");
        turn(&mut cx, &view, "files");
        enter(&mut cx, &view, "b");
        let left = |page: &str, tab: &str| (page.to_owned(), tab.to_owned());
        assert_eq!(back_to(&mut cx, &view, "a"), left("a", "files"));
        assert_eq!(back_to(&mut cx, &view, ""), left("", "log"));
        assert_eq!(back_to(&mut cx, &view, "a/b"), left("a/b", ""));
    }

    #[test]
    fn a_tab_turned_after_links_led_away_and_back_keeps_the_pages_between() {
        let (mut cx, view) = opened();
        for link in ["a", "b", "a?files"] {
            route(&mut cx, link);
        }
        let pages = ["a", "b", "a"].map(|page| Navigation::Visit(place(page)));
        assert_eq!(steps(&cx), pages);
        for tab in ["log", "files"] {
            turn(&mut cx, &view, tab);
        }
        assert_eq!(steps(&cx), pages, "nothing is stepped back past");
        assert_eq!(cx.back_handler(), None, "Back is the window's, to b");
    }

    #[test]
    fn a_link_to_another_tab_of_the_page_shown_names_the_same_page() {
        let (mut cx, view) = opened();
        enter(&mut cx, &view, "a");
        route(&mut cx, "a?files");
        let page = Navigation::Visit(place("a"));
        assert_eq!(steps(&cx), [page.clone(), page], "which adds no visit");
        view.read(|shelf| assert_eq!(shelf.tab.as_deref(), Some("files")));
    }

    #[test]
    fn a_place_an_older_view_named_with_its_tab_still_opens() {
        let (mut cx, view) = opened();
        cx.host().stream::<HostReturn>().send(place("a?files"));
        cx.run_until_parked();
        view.read(|shelf| assert_eq!(shelf.tab.as_deref(), Some("files")));
        assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(place("a"))));
    }

    #[test]
    fn a_route_into_a_view_just_opened_is_its_first_step_with_no_root_under_it() {
        let mut cx = TestAppContext::new();
        let routes = cx.host().stream::<HostRoute>();
        let _view = cx.open::<Shelf>();
        routes.send("a".to_owned());
        cx.run_until_parked();
        assert_eq!(steps(&cx), [Navigation::Visit(place("a"))]);
    }

    #[test]
    fn steps_taken_before_the_host_answers_reach_it_whole_and_in_order() {
        let mut cx = TestAppContext::new();
        let view = cx.open::<Shelf>();
        cx.update(&view, |shelf, _, cx| {
            shelf.enter("a", cx);
            shelf.pop(cx);
        });
        cx.run_until_parked();
        let taken = [
            Navigation::Visit(place("a")),
            Navigation::Replace(Vec::new()),
        ];
        assert_eq!(steps(&cx), taken);
    }

    #[test]
    fn a_view_restored_off_its_root_says_where_it_stands_without_a_visit() {
        let (mut cx, view) = opened();
        enter(&mut cx, &view, "a");
        let kept = cx.snapshot().unwrap();
        let mut restored = TestAppContext::new();
        let view = restored.restore::<Shelf>(&kept).unwrap();
        restored.run_until_parked();
        enter(&mut restored, &view, "b");
        let taken = [
            Navigation::Replace(place("a")),
            Navigation::Visit(place("a/b")),
        ];
        assert_eq!(steps(&restored), taken);
    }

    #[test]
    fn a_link_to_nothing_shows_the_first_page_and_is_said_until_the_reader_goes_on() {
        let (mut cx, view) = opened();
        enter(&mut cx, &view, "a");
        cx.simulate_link_to_nothing("gone/7");
        view.read(|shelf| assert!(shelf.open.is_empty(), "not what stood there before"));
        assert_eq!(steps(&cx).last(), Some(&Navigation::Visit(Vec::new())));
        cx.update(&view, |shelf, _, cx| shelf.settle(cx));
        cx.run_until_parked();
        assert!(says_nothing_opened(&cx), "nobody went anywhere");
        turn(&mut cx, &view, "log");
        assert!(!says_nothing_opened(&cx), "a tab is going on too");
        cx.simulate_link_to_nothing("gone/7");
        enter(&mut cx, &view, "b");
        assert!(!says_nothing_opened(&cx));
    }

    #[test]
    fn what_is_said_of_a_link_to_nothing_ends_with_a_page_shown_beside_the_list_and_with_a_return()
    {
        let (mut cx, view) = opened();
        cx.simulate_link_to_nothing("gone/7");
        cx.update(&view, |shelf, _, cx| shelf.landing_led_to("a", cx));
        cx.run_until_parked();
        assert!(
            !says_nothing_opened(&cx),
            "a page that is no visit of its own"
        );
        cx.simulate_link_to_nothing("gone/7");
        cx.host().stream::<HostReturn>().send(place("a"));
        cx.run_until_parked();
        assert!(!says_nothing_opened(&cx));
    }

    #[test]
    fn a_link_that_opens_something_and_the_views_own_link_say_nothing() {
        for next in ["a", "", "/"] {
            let (mut cx, _view) = opened();
            cx.simulate_link_to_nothing("gone/7");
            route(&mut cx, next);
            assert!(!says_nothing_opened(&cx), "{next:?}");
        }
    }

    fn says_nothing_opened(cx: &TestAppContext) -> bool {
        cx.find(design::OPENS_NOTHING).is_some()
    }

    #[test]
    fn a_route_names_its_place_each_time_even_the_place_already_shown() {
        let (mut cx, _view) = opened();
        route(&mut cx, "a");
        route(&mut cx, "a");
        let visit = Navigation::Visit(place("a"));
        assert_eq!(steps(&cx), [visit.clone(), visit]);
    }

    #[test]
    fn the_page_a_route_landed_on_is_the_window_s_to_leave_and_a_page_entered_over_it_the_view_s() {
        let (mut cx, view) = opened();
        route(&mut cx, "a");
        assert_eq!(cx.back_handler(), None, "Back there is the window's");
        enter(&mut cx, &view, "b");
        assert!(cx.back_handler().is_some(), "the view pops what it pushed");
        cx.simulate_back();
        cx.run_until_parked();
        view.read(|shelf| assert_eq!(shelf.open, ["a"]));
        assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(place("a"))));
        assert_eq!(cx.back_handler(), None, "the landed page again");
    }

    #[test]
    fn the_step_from_a_landed_page_to_the_one_under_it_is_a_visit_and_pages_opened_there_the_view_s()
     {
        let (mut cx, view) = opened();
        let is_landed =
            |view: &Entity<Shelf>| view.read(|shelf| shelf.visits.landed_on(shelf.open.len()));
        route(&mut cx, "a/b");
        assert!(is_landed(&view), "the page under it is to be named");
        cx.update(&view, |shelf, _, cx| shelf.step_under(cx));
        cx.run_until_parked();
        let stepped = [
            Navigation::Visit(place("a/b")),
            Navigation::Visit(place("a")),
        ];
        assert_eq!(steps(&cx), stepped, "Back returns to the landed page");
        assert!(
            is_landed(&view),
            "and the root under it is still to be named"
        );
        enter(&mut cx, &view, "c");
        assert!(!is_landed(&view), "a page opened over another has its Back");
        cx.simulate_back();
        cx.run_until_parked();
        assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(place("a"))));
        cx.update(&view, |shelf, _, cx| shelf.step_under(cx));
        cx.run_until_parked();
        assert_eq!(steps(&cx).last(), Some(&Navigation::Visit(Vec::new())));
        assert!(!is_landed(&view), "nothing is under the root");
    }

    #[test]
    fn under_a_finger_the_step_from_a_landed_page_to_the_one_under_it_closes_the_landed_page() {
        let (mut cx, view) = opened();
        cx.simulate_touch(true);
        a_visit_is_before(&mut cx, true);
        route(&mut cx, "a/b");
        for under in ["a", ""] {
            view.read(|shelf| assert!(shelf.visits.landed_on(shelf.open.len()), "{under:?}"));
            assert_eq!(cx.back_handler(), None, "Back there is the window's");
            cx.update(&view, |shelf, _, cx| shelf.step_under(cx));
            cx.run_until_parked();
            assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(place(under))));
        }
        enter(&mut cx, &view, "c");
        assert!(cx.back_handler().is_some(), "the view pops what it pushed");
    }

    #[test]
    fn what_on_a_page_a_link_led_to_is_a_visit_under_a_pointer_and_under_a_finger_how_it_stands() {
        for touch in [false, true] {
            let (mut cx, view) = opened();
            cx.simulate_touch(touch);
            route(&mut cx, "a");
            route(&mut cx, "a#7");
            let at_the_line = if touch { "a" } else { "a#7" };
            let visits = ["a", at_the_line].map(|page| Navigation::Visit(place(page)));
            assert_eq!(steps(&cx), visits);
            enter(&mut cx, &view, "b");
            back_to(&mut cx, &view, at_the_line);
            view.read(|shelf| assert_eq!(shelf.line.as_deref(), Some("7")));
        }
    }

    #[test]
    fn a_view_restored_under_a_finger_names_the_page_alone_from_the_first() {
        let (mut cx, _view) = opened();
        route(&mut cx, "a#7");
        let kept = cx.snapshot().unwrap();
        let mut restored = TestAppContext::new();
        restored.simulate_touch(true);
        let view = restored.restore::<Shelf>(&kept).unwrap();
        restored.update(&view, |shelf, _, cx| shelf.settle(cx));
        restored.run_until_parked();
        assert_eq!(steps(&restored), [Navigation::Replace(place("a"))]);
    }

    #[test]
    fn a_landed_page_with_no_visit_before_it_has_its_back_to_the_page_under_it() {
        let (mut cx, view) = opened();
        a_visit_is_before(&mut cx, false);
        route(&mut cx, "a");
        view.read(|shelf| assert!(!shelf.visits.landed_on(1)));
        a_visit_is_before(&mut cx, true);
        view.read(|shelf| assert!(shelf.visits.landed_on(1)));
    }

    #[test]
    fn a_step_of_the_view_s_own_has_the_page_it_was_taken_on_before_it_ahead_of_the_host_s_word() {
        let (mut cx, view) = opened();
        a_visit_is_before(&mut cx, false);
        route(&mut cx, "a");
        let is_landed = || view.read(|shelf| shelf.visits.landed_on(1));
        assert!(!is_landed(), "a link opened the window");
        cx.update(&view, |shelf, _, cx| shelf.show(place("b"), cx));
        cx.run_until_parked();
        assert_eq!(steps(&cx).last(), Some(&Navigation::Visit(place("b"))));
        assert!(
            is_landed(),
            "the drawing that shows it names the page under it"
        );
        assert_eq!(cx.back_handler(), None, "Back leads to the page before");
    }

    #[test]
    fn a_place_the_host_returns_to_is_shown_and_stands_in_its_visit() {
        let (mut cx, view) = opened();
        enter(&mut cx, &view, "a");
        enter(&mut cx, &view, "b");
        assert!(cx.back_handler().is_some());
        cx.host().stream::<HostReturn>().send(place("a"));
        cx.run_until_parked();
        view.read(|shelf| assert_eq!(shelf.open, ["a"]));
        assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(place("a"))));
        assert_eq!(cx.back_handler(), None, "Back from there is the window's");
    }

    #[test]
    fn the_instance_that_goes_on_from_a_landed_page_leaves_back_there_to_the_window() {
        let (mut cx, _view) = opened();
        a_visit_is_before(&mut cx, true);
        route(&mut cx, "a");
        let kept = cx.snapshot().unwrap();
        let mut next = TestAppContext::new();
        let view = next.restore::<Shelf>(&kept).unwrap();
        next.run_until_parked();
        let is_landed = || view.read(|shelf| shelf.visits.landed_on(1));
        assert!(is_landed(), "before the host says anything of this window");
        assert_eq!(next.back_handler(), None, "not the view's own pop");
        a_visit_is_before(&mut next, false);
        assert!(!is_landed(), "the host's word stands over what was kept");
        assert!(next.back_handler().is_some());
    }

    fn a_visit_is_before(cx: &mut TestAppContext, before: bool) {
        cx.host().stream::<HostBefore>().send(before);
        cx.run_until_parked();
    }

    #[test]
    fn a_landing_that_leads_on_to_a_page_over_it_is_still_one_visit_and_the_window_s_to_leave() {
        let (mut cx, view) = opened();
        route(&mut cx, "a");
        cx.update(&view, |shelf, _, cx| shelf.landing_led_to("b", cx));
        cx.run_until_parked();
        let one_visit = [
            Navigation::Visit(place("a")),
            Navigation::Replace(place("a/b")),
        ];
        assert_eq!(steps(&cx), one_visit);
        assert_eq!(cx.back_handler(), None, "Back there is the window's");
        enter(&mut cx, &view, "c");
        cx.simulate_back();
        cx.run_until_parked();
        view.read(|shelf| assert_eq!(shelf.open, ["a", "b"]));
        assert_eq!(cx.back_handler(), None, "the landed page again");
    }

    #[test]
    fn with_no_visit_before_a_landed_page_is_left_for_the_one_under_it_down_to_the_root() {
        for returned in [false, true] {
            let (mut cx, view) = opened();
            a_visit_is_before(&mut cx, false);
            match returned {
                true => cx.host().stream::<HostReturn>().send(place("a/b")),
                false => cx.host().stream::<HostRoute>().send("a/b".to_owned()),
            }
            cx.run_until_parked();
            for under in ["a", ""] {
                cx.simulate_back();
                cx.run_until_parked();
                assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(place(under))));
            }
            view.read(|shelf| assert!(shelf.open.is_empty()));
            assert_eq!(cx.back_handler(), None, "the root is the window's to leave");
        }
    }

    #[test]
    fn a_landed_page_is_the_window_s_to_leave_as_soon_as_a_visit_is_before_it() {
        let (mut cx, _view) = opened();
        a_visit_is_before(&mut cx, false);
        route(&mut cx, "a/b");
        assert!(cx.back_handler().is_some());
        a_visit_is_before(&mut cx, true);
        assert_eq!(cx.back_handler(), None);
    }

    #[test]
    fn a_page_is_known_to_be_landed_on_only_once_the_host_has_said_that_a_visit_is_before() {
        let mut cx = TestAppContext::new();
        let before = cx.host().stream::<HostBefore>();
        let view = cx.open::<Shelf>();
        cx.run_until_parked();
        route(&mut cx, "a");
        let is_landed_on = || view.read(|shelf| shelf.visits.landed_on(1));
        assert!(!is_landed_on());
        assert_eq!(cx.back_handler(), None, "Back is the window's until then");
        for is_before in [true, false] {
            before.send(is_before);
            cx.run_until_parked();
            assert_eq!(is_landed_on(), is_before);
            assert_eq!(cx.back_handler().is_none(), is_before);
        }
    }

    #[test]
    fn a_host_that_does_not_say_whether_a_visit_is_before_is_asked_back_from_a_landed_page() {
        let mut cx = TestAppContext::new();
        cx.host().handle::<HostMethods>(|()| {
            Ok(Hosted {
                level: 100,
                kinds: vec![<HostNavigate as Method>::KIND.to_owned()],
            })
        });
        let view = cx.open::<Shelf>();
        cx.run_until_parked();
        route(&mut cx, "a");
        assert_eq!(cx.back_handler(), None);
        assert!(view.read(|shelf| shelf.visits.landed_on(1)));
    }

    #[test]
    fn on_a_host_that_keeps_no_history_every_page_is_the_view_s_to_leave_and_no_place_is_named() {
        let mut cx = TestAppContext::new();
        cx.host().handle::<HostMethods>(|()| {
            Ok(Hosted {
                level: 79,
                kinds: Vec::new(),
            })
        });
        let _view = cx.open::<Shelf>();
        cx.run_until_parked();
        route(&mut cx, "a");
        assert!(steps(&cx).is_empty());
        assert!(cx.back_handler().is_some(), "the view pops to its root");
    }

    #[test]
    fn a_place_opened_is_a_visit_of_its_own_only_where_it_moves_the_reader() {
        let mut visit = VisitNumber::default();
        let mut opened = |here, landing| {
            visit.opens(here, landing);
            visit.shown()
        };
        assert_eq!(opened(false, None), 1);
        assert_eq!(opened(true, None), 1, "the place shown, opened again");
        assert_eq!(opened(true, Some("7")), 2, "a link to something in it");
        assert_eq!(opened(true, Some("7")), 2, "the same link again");
        assert_eq!(opened(true, None), 2);
        assert_eq!(opened(true, Some("9")), 3);
        assert_eq!(opened(false, Some("9")), 4, "the same words elsewhere");
        visit.reader_moved_on();
        visit.opens(true, Some("9"));
        assert_eq!(visit.shown(), 5, "the same link from where the reader went");
    }

    #[test]
    fn a_link_followed_again_after_back_is_a_visit_again_and_no_number_is_given_twice() {
        let mut visit = VisitNumber::default();
        visit.opens(false, None);
        visit.opens(true, Some("7"));
        visit.returned(1);
        assert_eq!(visit.shown(), 1);
        visit.opens(true, Some("7"));
        assert_eq!(visit.shown(), 3);
        let mut begun_anew = VisitNumber::default();
        begun_anew.returned(5);
        begun_anew.opens(true, Some("7"));
        assert_eq!(begun_anew.shown(), 6);
    }
}
