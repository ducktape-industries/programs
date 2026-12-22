//! The test host draws only the icons the app bundles: a view naming one the app has no file for
//! (a Lucide alias such as `history`, or a name not spelled `icons/<name>.svg`), in its tree or as
//! its own `ICON`, is refused in its own tests.
use serde::{Deserialize, Serialize};
use std::panic::catch_unwind;
use view::design::{self, rem};
use view::prelude::*;
use view::{View, testing::TestAppContext};

#[derive(Default, Serialize, Deserialize)]
struct Glyph<const BUNDLED: bool>;

impl<const BUNDLED: bool> View for Glyph<BUNDLED> {
    const NAME: &'static str = "Glyph";
}

impl<const BUNDLED: bool> Render for Glyph<BUNDLED> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = match BUNDLED {
            true => "rotate-ccw-clock",
            false => "history",
        };
        div().id("glyph").child(design::icon(name, rem(1.)))
    }
}

#[test]
fn a_bundled_icon_draws() {
    let mut cx = TestAppContext::new();
    cx.open::<Glyph<true>>();
    assert!(cx.find("glyph").is_some());
}

#[test]
#[should_panic(expected = "icons/history.svg")]
fn an_icon_the_app_does_not_bundle_is_refused() {
    let mut cx = TestAppContext::new();
    cx.open::<Glyph<false>>();
}

const SPELLED: [&str; 6] = [
    "",
    "icons/circle-check.svg",
    "icons/check-circle.svg",
    "icons/circle-check",
    "circle-check.svg",
    "circle-check",
];

#[derive(Default, Serialize, Deserialize)]
struct Listed<const AS: usize>;

impl<const AS: usize> View for Listed<AS> {
    const NAME: &'static str = "Listed";
    const ICON: &'static str = SPELLED[AS];
}

impl<const AS: usize> Render for Listed<AS> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("listed")
    }
}

fn opens<const AS: usize>() -> bool {
    catch_unwind(|| {
        TestAppContext::new().open::<Listed<AS>>();
    })
    .is_ok()
}

#[test]
fn a_view_is_listed_by_no_icon_or_by_a_file_the_app_bundles() {
    assert!(opens::<0>());
    assert!(opens::<1>());
}

#[test]
fn a_view_listed_by_an_icon_the_app_has_no_file_for_is_refused() {
    assert!(!opens::<2>());
    assert!(!opens::<3>());
    assert!(!opens::<4>());
    assert!(!opens::<5>());
}

#[derive(Default, Serialize, Deserialize)]
struct Drawn<const AS: usize>;

impl<const AS: usize> View for Drawn<AS> {
    const NAME: &'static str = "Drawn";
}

impl<const AS: usize> Render for Drawn<AS> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        svg().path(SPELLED[AS]).id("drawn")
    }
}

#[test]
#[should_panic(expected = "circle-check")]
fn a_drawn_icon_not_spelled_as_a_file_the_app_bundles_is_refused() {
    TestAppContext::new().open::<Drawn<5>>();
}
