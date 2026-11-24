//! The test host draws only the icons the app bundles: a view naming one the app has no file for
//! (a Lucide alias such as `history`) is refused in its own tests, as the app would draw nothing.
use serde::{Deserialize, Serialize};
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
