//! What a screen reader is told as it happens: the newest thing said from one place of the screen,
//! once. It draws nothing, and a place that opens or comes back tells nothing of what stood there.
use std::cell::RefCell;

use super::Stood;
use crate::context::Render;
use crate::prelude::*;
use crate::{Div, Stateful};
use gpui::accesskit::Live;

const LEAST_BOX: Pixels = px(1.);

/// One thing to tell. Its words are told when they come, and again when they come back after they were
/// gone; numbered, it is one of a series that only grows, and an older one is never told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    words: SharedString,
    interrupts: bool,
    number: Option<u64>,
}

impl Said {
    pub fn polite(words: impl Into<SharedString>) -> Self {
        Self {
            words: words.into(),
            interrupts: false,
            number: None,
        }
    }

    pub fn alert(words: impl Into<SharedString>) -> Self {
        Self {
            interrupts: true,
            ..Self::polite(words)
        }
    }

    pub fn numbered(mut self, number: u64) -> Self {
        self.number = Some(number);
        self
    }

    pub fn as_it_opens(self, id: impl Into<ElementId>) -> Stateful<Div> {
        let (role, live) = match self.interrupts {
            true => (Role::Alert, Live::Assertive),
            false => (Role::Status, Live::Polite),
        };
        div()
            .id(id)
            .absolute()
            .top_0()
            .left_0()
            .size(LEAST_BOX)
            .role(role)
            .aria_live(live)
            .aria_label(self.words.clone())
            .aria_value(self.words)
    }
}

/// What one place has told so far. It belongs to the one part of a view that asks it.
#[derive(Clone, Debug, Default)]
pub struct Told(RefCell<Heard>);

#[derive(Clone, Copy, Debug)]
enum Series {
    OfThePlace,
    OfTheView,
}

#[derive(Clone, Debug, Default)]
struct Heard {
    stood: Stood,
    place: SharedString,
    last: Option<Said>,
    newest: Option<u64>,
    times: u64,
    tells: bool,
}

impl Heard {
    fn is_news(&self, said: &Said) -> bool {
        said.number
            .is_none_or(|number| self.newest.is_none_or(|newest| number > newest))
    }
}

impl Told {
    pub fn tells(
        &self,
        place: impl Into<SharedString>,
        said: Option<Said>,
        cx: &App,
    ) -> Stateful<Div> {
        self.drawn(place.into(), said, Series::OfThePlace, cx)
    }

    pub fn tells_wherever(
        &self,
        place: impl Into<SharedString>,
        said: Option<Said>,
        cx: &App,
    ) -> Stateful<Div> {
        self.drawn(place.into(), said, Series::OfTheView, cx)
    }

    fn drawn(
        &self,
        place: SharedString,
        said: Option<Said>,
        series: Series,
        cx: &App,
    ) -> Stateful<Div> {
        let times = self.tells_in(cx.render_now(), &place, said.as_ref(), series);
        let told = said
            .zip(times)
            .map(|(said, times)| said.as_it_opens(("told", times)));
        div()
            .id(place)
            .absolute()
            .top_0()
            .left_0()
            .size(LEAST_BOX)
            .children(told)
    }

    fn tells_in(
        &self,
        render: impl Into<Render>,
        place: &SharedString,
        said: Option<&Said>,
        series: Series,
    ) -> Option<u64> {
        let mut heard = self.0.borrow_mut();
        let stood = heard.stood.through(render);
        let stands = stood && heard.place == *place;
        let goes_on = match series {
            Series::OfThePlace => stands,
            Series::OfTheView => stood,
        };
        if !goes_on {
            heard.newest = None;
        }
        if !stands {
            heard.place = place.clone();
        }
        let moved = !stands || heard.last.as_ref() != said;
        if moved {
            heard.tells = goes_on && said.is_some_and(|said| heard.is_news(said));
            heard.times += u64::from(heard.tells);
            heard.newest = heard.newest.max(said.and_then(|said| said.number));
            heard.last = said.cloned();
        }
        heard.tells.then_some(heard.times)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::Node;

    fn heard(told: &Told, place: &str, said: Option<Said>) -> Vec<(Role, Live, String, String)> {
        let (tree, _, _) = crate::testing::lower(|cx: &mut Context<()>| {
            div()
                .relative()
                .child(told.tells(place.to_owned(), said, cx))
        });
        crate::testing::assert_accessible(&tree);
        let mut found = Vec::new();
        collect(&tree, &mut found);
        found
    }

    fn collect(node: &Node, found: &mut Vec<(Role, Live, String, String)>) {
        let words = |words: &Option<SharedString>| words.as_deref().expect("said").to_owned();
        let live = (node.interactivity()).and_then(|node| node.aria.live.map(|live| (node, live)));
        if let Some((node, live)) = live {
            let role = node.role.expect("a live node has a role");
            let (label, value) = (words(&node.aria.label), words(&node.aria.value));
            found.push((role, live, label, value));
        }
        for child in node.children() {
            collect(child, found);
        }
    }

    #[test]
    fn a_place_that_opens_tells_only_what_comes_after() {
        let told = Told::default();
        let old = || Some(Said::polite("Bo: hello").numbered(4));
        assert_eq!(heard(&told, "room", old()), []);
        assert_eq!(heard(&told, "room", old()), [], "it stood there already");
        let new = || Some(Said::polite("Bo: are you there").numbered(5));
        let words = || "Bo: are you there".to_owned();
        let status = (Role::Status, Live::Polite, words(), words());
        assert_eq!(heard(&told, "room", new()), std::slice::from_ref(&status));
        assert_eq!(heard(&told, "room", new()), [status], "it stands as told");
        assert_eq!(
            heard(&told, "other", new()),
            [],
            "another place opens silent"
        );
    }

    #[test]
    fn a_failure_interrupts_and_is_told_again_when_it_comes_back() {
        let told = Told::default();
        let failed = || Some(Said::alert("Not sent"));
        let words = || "Not sent".to_owned();
        let alert = (Role::Alert, Live::Assertive, words(), words());
        assert_eq!(heard(&told, "room", None), []);
        assert_eq!(heard(&told, "room", failed()), std::slice::from_ref(&alert));
        assert_eq!(heard(&told, "room", failed()), std::slice::from_ref(&alert));
        assert_eq!(heard(&told, "room", None), [], "it was sent again");
        assert_eq!(heard(&told, "room", failed()), [alert]);
    }

    fn times(told: &Told, render: impl Into<Render>, said: Said) -> Option<u64> {
        told.tells_in(render, &"room".into(), Some(&said), Series::OfThePlace)
    }

    #[test]
    fn each_thing_told_is_another_node_and_an_older_one_is_told_no_more() {
        let told = Told::default();
        let said = |number, words: &'static str| Said::polite(words).numbered(number);
        assert_eq!(times(&told, 1, said(1, "yes")), None);
        assert_eq!(times(&told, 2, said(2, "yes")), Some(1));
        assert_eq!(times(&told, 3, said(3, "yes")), Some(2), "the same words");
        assert_eq!(times(&told, 4, said(3, "no")), None, "it was edited");
        assert_eq!(times(&told, 5, said(2, "yes")), None, "3 was deleted");
        assert_eq!(times(&told, 6, said(4, "yes")), Some(3));
    }

    #[test]
    fn a_series_of_the_views_goes_on_in_the_dialog_that_draws_it_and_after_it() {
        let told = Told::default();
        let at = |render: u64, place: &'static str, number| {
            let said = (number > 0).then(|| Said::polite("Joined").numbered(number));
            told.tells_in(render, &place.into(), said.as_ref(), Series::OfTheView)
        };
        assert_eq!(at(1, "view", 0), None);
        assert_eq!(at(2, "dialog", 0), None);
        assert_eq!(at(3, "dialog", 1), Some(1));
        assert_eq!(at(4, "view", 1), None, "the dialog told it");
        assert_eq!(at(5, "dialog", 1), None);
        assert_eq!(at(6, "view", 2), Some(2), "it closed on this one");
        assert_eq!(at(7, "view", 2), Some(2), "it stands as told");
    }

    #[test]
    fn a_pane_shown_again_tells_nothing_of_what_stands_in_it() {
        let told = Told::default();
        assert_eq!(times(&told, 1, Said::alert("one")), None);
        assert_eq!(times(&told, 2, Said::alert("two")), Some(1));
        assert_eq!(
            times(&told, 4, Said::alert("two")),
            None,
            "render 3 had none"
        );
        assert_eq!(times(&told, 5, Said::alert("three")), Some(2));
        let mut again = Render::from(6);
        again.still = true;
        assert_eq!(times(&told, again, Said::alert("four")), None);
    }
}
