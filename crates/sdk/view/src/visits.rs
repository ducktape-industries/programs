//! A view's part in its window's history, which the host keeps (`host.navigate`, `host.return`):
//! the place it names as it settles, and whether Back on a page is the view's own pop to that
//! page's parent or the window's Back.
use crate::methods::{HostNavigate, HostReturn, Method, Navigation};
use crate::{Context, View};

/// What a view keeps of its window's history: nothing of the visits themselves, which are the host's.
#[derive(Default)]
pub struct Visits {
    served: Option<bool>,
    landed: usize,
    named: Option<Vec<u8>>,
    arriving: Option<Arriving>,
    unsent: Vec<Navigation>,
}

enum Arriving {
    Routed,
    Returned,
    Replacing,
}

impl Visits {
    pub fn follow<V: View>(
        cx: &mut Context<V>,
        of: fn(&mut V) -> &mut Visits,
        mut returned: impl FnMut(&mut V, Vec<u8>, &mut Context<V>) + 'static,
    ) {
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let kind = <HostNavigate as Method>::KIND;
            let serves = hosted.await.is_some_and(|hosted| hosted.has(kind));
            let _ = this.update(cx, |view, cx| {
                of(view).answered(serves, cx);
                if !serves {
                    return;
                }
                cx.follow::<HostReturn>((), move |view, place, cx| match place {
                    Ok(place) => returned(view, place, cx),
                    Err(refusal) => cx.log_refused("the place to return to", &refusal),
                })
                .detach();
                cx.notify();
            });
        })
        .detach();
    }

    fn answered<V: 'static>(&mut self, serves: bool, cx: &mut Context<V>) {
        self.served = Some(serves);
        let unsent = std::mem::take(&mut self.unsent);
        for step in unsent.into_iter().filter(|_| serves) {
            cx.host().notify::<HostNavigate>(step);
        }
    }

    pub fn routed(&mut self) {
        self.arriving = Some(Arriving::Routed);
    }

    pub fn returned(&mut self) {
        self.arriving = Some(Arriving::Returned);
    }

    pub fn replaces(&mut self) {
        self.arriving.get_or_insert(Arriving::Replacing);
    }

    pub fn settle<V: 'static>(&mut self, lands: usize, place: Vec<u8>, cx: &mut Context<V>) {
        let stood = self.named.replace(place.clone());
        let moved = stood.as_deref().unwrap_or_default() != place.as_slice();
        let step = match (self.arriving.take(), stood) {
            (Some(Arriving::Routed), _) => {
                self.landed = lands;
                Some(Navigation::Visit(place))
            }
            (Some(Arriving::Returned), _) => {
                self.landed = lands;
                Some(Navigation::Replace(place))
            }
            (Some(Arriving::Replacing), _) | (None, None) => {
                moved.then_some(Navigation::Replace(place))
            }
            (None, Some(_)) => moved.then_some(Navigation::Visit(place)),
        };
        match (step, self.served) {
            (Some(step), Some(true)) => cx.host().notify::<HostNavigate>(step),
            (Some(step), None) => self.unsent.push(step),
            (Some(_), Some(false)) | (None, _) => {}
        }
    }

    pub fn pops(&self, depth: usize) -> bool {
        let floor = match self.served {
            Some(true) => self.landed,
            Some(false) | None => 0,
        };
        depth > floor
    }

    pub fn back<V: 'static>(&self, cx: &mut Context<V>) {
        cx.host().notify::<HostNavigate>(Navigation::Back);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::testing::TestAppContext;
    use serde::{Deserialize, Serialize};

    const PART: &str = "part:";

    #[derive(Default, Serialize, Deserialize)]
    struct Shelf {
        open: Vec<String>,
        #[serde(skip)]
        visits: Visits,
    }

    impl View for Shelf {
        const NAME: &'static str = "Shelf";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            Visits::follow(
                cx,
                |shelf| &mut shelf.visits,
                |shelf, place, cx| {
                    shelf.visits.returned();
                    shelf.show(place, cx);
                },
            );
            cx.follow::<HostRoute>((), |shelf, route, cx| {
                if let Ok(route) = route {
                    shelf.visits.routed();
                    shelf.show(route.into_bytes(), cx);
                }
            })
            .detach();
            self.settle(cx);
        }
    }

    impl Shelf {
        fn show(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
            let place = String::from_utf8(place).unwrap_or_default();
            let pages = place.split('/').filter(|page| !page.is_empty());
            self.open = pages.map(str::to_owned).collect();
            self.settle(cx);
        }

        fn enter(&mut self, page: &str, cx: &mut Context<Self>) {
            self.open.push(page.to_owned());
            self.settle(cx);
        }

        fn pop(&mut self, cx: &mut Context<Self>) {
            self.open.pop();
            self.visits.replaces();
            self.settle(cx);
        }

        fn settle(&mut self, cx: &mut Context<Self>) {
            let place = self.open.join("/").into_bytes();
            let lands = self.open.iter().filter(|page| !page.starts_with(PART));
            self.visits.settle(lands.count(), place, cx);
            cx.notify();
        }
    }

    impl Render for Shelf {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let back = self.visits.pops(self.open.len()).then(|| {
                cx.listener(|shelf: &mut Shelf, _: &BackEvent, _window, cx| shelf.pop(cx))
            });
            div()
                .id("shelf")
                .when_some(back, |root, back| root.on_back(back))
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
        restored.restore::<Shelf>(&kept).unwrap();
        restored.run_until_parked();
        assert_eq!(steps(&restored), [Navigation::Replace(place("a"))]);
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
    fn a_page_that_is_part_of_the_one_under_it_is_left_for_that_one_however_it_was_reached() {
        for returned in [false, true] {
            let (mut cx, view) = opened();
            match returned {
                true => cx.host().stream::<HostReturn>().send(place("a/part:b")),
                false => cx.host().stream::<HostRoute>().send("a/part:b".to_owned()),
            }
            cx.run_until_parked();
            view.read(|shelf| assert_eq!(shelf.open, ["a", "part:b"]));
            cx.simulate_back();
            cx.run_until_parked();
            view.read(|shelf| assert_eq!(shelf.open, ["a"]));
            assert_eq!(steps(&cx).last(), Some(&Navigation::Replace(place("a"))));
            assert_eq!(
                cx.back_handler(),
                None,
                "the page it is part of is where the reader landed"
            );
        }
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
}
