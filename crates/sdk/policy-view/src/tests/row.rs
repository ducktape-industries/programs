//! The "Who can edit" row in a view that shows one item, against a fake host.
use view::design::POINTER;
use view::methods::Query;
use view::prelude::*;
use view::testing::TestAppContext;

use crate::item::WHO;
use crate::{Held, Item, Label};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Pane {
    #[serde(skip)]
    policy: Held,
}

impl View for Pane {
    const NAME: &'static str = "Pane";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let notes = Item {
            program: files::PROGRAM.into(),
            key: files::guard_key("/shared/notes.txt"),
            label: Label::Name("/shared/notes.txt".into()),
        };
        self.policy.hold(notes, None, cx);
    }
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.policy.row("policy", &POINTER, &Theme::light()))
    }
}

#[test]
fn a_row_being_read_says_who_can_edit_once() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<ownership::Ownership>>();
    cx.open::<Pane>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), [WHO.said(), "Reading"]);
}

#[test]
fn a_read_that_is_over_in_a_moment_never_shows_that_it_ran() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<ownership::Ownership>>();
    cx.open::<Pane>();
    cx.run_until_parked();
    let words = cx.interactivity("policy/words");
    assert!(words.aria.busy);
    let motion = words.motion.as_ref().expect("it comes in");
    let unseen_for = motion.enter.as_ref().map(|enter| enter.timing.delay_ms);
    assert!(unseen_for > Some(0), "{unseen_for:?}");
}
