//! A pane the host does not draw (`Event::Drawn`): the view hears, keeps its state and tells the app
//! what it is, lowers no tree, and draws once from the state it holds as the pane is drawn again.
use super::*;
use crate::design::{Arrivals, Moves, Once, Opening};
use crate::methods::{Capability, HostTitle, HostWidget};
use crate::{Role, ScrollHandle};

#[derive(Default, Serialize, Deserialize)]
struct Letters {
    from: Vec<String>,
    folder: String,
    #[serde(skip)]
    scroll: ScrollHandle,
    #[serde(skip)]
    arrivals: Arrivals<String>,
    #[serde(skip)]
    moves: Moves<&'static str, usize>,
    #[serde(skip)]
    once: Once<usize>,
    #[serde(skip)]
    opening: Opening<String>,
}

impl View for Letters {
    const NAME: &'static str = "Letters";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_self(|letters, _, cx| cx.set_title(format!("{} letters", letters.from.len())))
            .detach();
    }
}

impl Render for Letters {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.from.len();
        let turns = self.arrivals.turns(self.from.iter().cloned(), cx);
        let plays = [
            (!turns.is_empty()).then_some("a letter comes in"),
            (self.opening.turn(&self.folder, 0, cx)).map(|_| "the folder opens"),
            (self.moves.row("count", count, cx)).map(|_| "the count moves"),
            (self.once.plays(count, cx)).then_some("the chart draws itself"),
        ];
        let width = f32::from(window.viewport_size().width);
        div()
            .id("pane")
            .child(format!("{width} wide"))
            .children(plays.into_iter().flatten())
            .child(
                div()
                    .id("letters")
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(self.from.clone()),
            )
            .child(
                div()
                    .id("write")
                    .role(Role::Button)
                    .focusable()
                    .on_click(|_, _, _| {})
                    .child("Write"),
            )
    }
}

fn comes(cx: &mut TestAppContext, letters: &Entity<Letters>, from: &str) {
    cx.update(letters, |letters, _, cx| {
        letters.from.push(from.into());
        cx.notify();
    });
    cx.run_until_parked();
}

fn plays(cx: &TestAppContext) -> Vec<String> {
    let texts = cx.texts();
    let said = ["comes in", "opens", "moves", "draws itself"];
    let plays = |text: &String| said.iter().any(|said| text.ends_with(said));
    texts.into_iter().filter(plays).collect()
}

#[test]
fn a_pane_that_is_not_drawn_hears_everything_and_draws_once_as_it_is_drawn_again() {
    let (mut cx, letters) = opened::<Letters>();
    cx.simulate_drawn(false);
    let renders = cx.renders();
    for from in ["Ada", "Grace"] {
        comes(&mut cx, &letters, from);
        assert!(cx.last_frame().unchanged);
    }
    assert_eq!(cx.renders(), renders);
    assert!(
        !cx.has_text("Ada"),
        "the app holds the tree it was drawn with"
    );
    assert_eq!(
        cx.host().requests::<HostTitle>(),
        ["0 letters", "1 letters", "2 letters"],
        "what the app shows of the pane elsewhere is told as it moves"
    );
    cx.simulate_drawn(true);
    assert_eq!(cx.renders(), renders + 1);
    assert!(cx.reports()[0].rendered, "in the tick that tells it");
    assert!(cx.has_text("Ada") && cx.has_text("Grace"));
    cx.simulate_drawn(false);
    cx.simulate_drawn(true);
    assert_eq!(cx.renders(), renders + 1, "nothing moved while it rested");
}

#[test]
fn what_moved_while_a_pane_was_not_drawn_stands_still_as_it_is_drawn_again() {
    let (mut cx, letters) = opened::<Letters>();
    assert_eq!(plays(&cx), ["the folder opens", "the chart draws itself"]);
    comes(&mut cx, &letters, "Ada");
    comes(&mut cx, &letters, "Grace");
    assert!(plays(&cx).contains(&"a letter comes in".into()));
    cx.simulate_drawn(false);
    cx.update(&letters, |letters, _, cx| {
        letters.folder = "sent".into();
        cx.notify();
    });
    comes(&mut cx, &letters, "Joan");
    cx.simulate_drawn(true);
    assert!(cx.has_text("Joan"));
    assert_eq!(plays(&cx), [""; 0]);
    comes(&mut cx, &letters, "Alan");
    assert_eq!(
        plays(&cx),
        [
            "a letter comes in",
            "the count moves",
            "the chart draws itself"
        ],
        "and what moves from then on plays"
    );
}

#[test]
fn a_pane_opened_behind_another_has_its_first_tree_and_a_host_that_lost_it_gets_it_whole() {
    let mut cx = TestAppContext::new();
    cx.simulate_drawn(false);
    let letters = cx.open::<Letters>();
    assert_eq!(cx.renders(), 1);
    assert!(cx.has_text("Write"));
    assert_eq!(plays(&cx), [""; 0], "nobody is there to watch it open");
    comes(&mut cx, &letters, "Ada");
    assert_eq!(cx.renders(), 1);
    cx.simulate_resync();
    assert_eq!(cx.renders(), 2);
    assert!(cx.has_text("Ada"));
}

#[test]
fn a_size_told_to_a_pane_that_is_not_drawn_is_taken_in_as_it_is_drawn_again() {
    let (mut cx, _) = opened::<Letters>();
    cx.simulate_drawn(false);
    let renders = cx.renders();
    cx.simulate_resize(300., 500.);
    assert_eq!(cx.renders(), renders);
    assert!(cx.last_frame().unchanged);
    cx.simulate_drawn(true);
    assert_eq!(cx.renders(), renders + 1);
    assert!(cx.has_text("300 wide"));
}

#[test]
fn a_scroll_asked_in_a_pane_that_is_not_drawn_goes_out_with_the_draw_it_is_about() {
    let (mut cx, letters) = opened::<Letters>();
    cx.simulate_drawn(false);
    cx.update(&letters, |letters, window, cx| {
        letters.from.push("Ada".into());
        letters.scroll.scroll_to_bottom();
        window.focus_next();
        cx.notify();
    });
    cx.run_until_parked();
    let keys = wire::WidgetCommand::FocusNext;
    assert_eq!(
        cx.host().requests::<HostWidget>(),
        std::slice::from_ref(&keys),
        "whether the keys move is the host's to say, and it says so now"
    );
    cx.simulate_drawn(true);
    let end = wire::WidgetCommand::SnapEnd {
        target: ["pane", "letters"]
            .map(|name| wire::ElementIdWire::Name(name.into()))
            .to_vec(),
    };
    assert_eq!(cx.host().requests::<HostWidget>(), [keys, end]);
}

#[derive(Default, Serialize, Deserialize)]
struct Door {
    waits: bool,
    inside: bool,
    knocks: usize,
}

impl View for Door {
    const NAME: &'static str = "Door";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_self(|door, _, cx| cx.set_draws_unseen(door.waits || door.inside))
            .detach();
    }
}

impl Render for Door {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(format!("{} knocks", self.knocks))
            .children(self.inside.then_some("the voice"))
    }
}

#[test]
fn a_view_that_draws_unseen_is_drawn_until_it_says_otherwise_and_once_more() {
    let (mut cx, door) = opened::<Door>();
    let set = |cx: &mut TestAppContext, waits, inside| {
        cx.update(&door, |door, _, cx| {
            (door.waits, door.inside) = (waits, inside);
            door.knocks += 1;
            cx.notify();
        });
        cx.run_until_parked();
    };
    set(&mut cx, true, false);
    cx.simulate_drawn(false);
    set(&mut cx, false, true);
    assert!(cx.has_text("the voice"), "let in with nobody there");
    set(&mut cx, false, false);
    assert!(!cx.has_text("the voice"), "what the draw opened goes");
    let renders = cx.renders();
    set(&mut cx, false, false);
    assert_eq!(cx.renders(), renders);
    assert!(cx.has_text("3 knocks"));
    cx.simulate_drawn(true);
    assert!(cx.has_text("4 knocks"));
}
