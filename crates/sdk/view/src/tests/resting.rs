//! A pane the host does not draw (`Event::Drawn`): the view hears, keeps its state and tells the app
//! what it is, lowers no tree, and draws once from the state it holds as the pane is drawn again.
use super::*;
use crate::design::{Arrivals, Moves, Once, Opening};
use crate::methods::{Capability, HostTitle, HostWidget};
use crate::{FocusHandle, Input, Role, ScrollHandle, TextField};

#[derive(Default, Serialize, Deserialize)]
struct Letters {
    from: Vec<String>,
    folder: String,
    finds: bool,
    #[serde(skip)]
    found: Option<FocusHandle>,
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
        self.found = Some(cx.focus_handle());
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
            .children(self.finds.then(|| {
                div()
                    .id("finding")
                    .child(Input::new("find", &TextField::default(), "Find a letter"))
                    .child(
                        div()
                            .id("found")
                            .role(Role::Button)
                            .track_focus(self.found.as_ref().expect("a handle"))
                            .on_click(|_, _, _| {})
                            .child("The letter found"),
                    )
            }))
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

type Ask = fn(&mut Letters, &mut Window, &mut Context<Letters>);

fn asks_while_it_rests(asks: &[Ask]) -> TestAppContext {
    let (mut cx, letters) = opened::<Letters>();
    cx.simulate_drawn(false);
    for ask in asks {
        cx.update(&letters, |letters, window, cx| {
            letters.finds = true;
            ask(letters, window, cx);
            cx.notify();
        });
        cx.run_until_parked();
    }
    cx
}

const FIND: Ask = |_, window, _| window.focus("find");
const FOUND: Ask = |letters, window, cx| letters.found.clone().expect("a handle").focus(window, cx);
const WRITE: Ask = |_, window, _| window.focus("write");

fn keys_at(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

#[test]
fn keys_asked_for_what_only_the_next_draw_brings_are_asked_for_with_that_draw() {
    for (ask, place) in [(FIND, "find"), (FOUND, "found")] {
        let mut cx = asks_while_it_rests(&[ask]);
        let asked = cx.host().requests::<HostWidget>();
        assert!(asked.is_empty(), "the app holds no {place} yet: {asked:?}");
        cx.simulate_drawn(true);
        assert_eq!(keys_at(&cx), Some(place));
        assert_eq!(cx.host().requests::<HostWidget>().len(), 1);
    }
}

#[test]
fn keys_asked_for_later_end_an_ask_that_waits_for_the_draw() {
    let mut cx = asks_while_it_rests(&[FIND, WRITE]);
    assert_eq!(keys_at(&cx), Some("write"), "it stands, so it has them now");
    cx.simulate_drawn(true);
    assert!(cx.has_text("The letter found"));
    assert_eq!(keys_at(&cx), Some("write"));

    let mut cx = asks_while_it_rests(&[FIND, FOUND]);
    cx.simulate_drawn(true);
    assert_eq!(keys_at(&cx), Some("found"));
    assert_eq!(cx.host().requests::<HostWidget>().len(), 1);
}

#[derive(Default, Serialize, Deserialize)]
struct Ages {
    #[serde(skip)]
    told: Vec<bool>,
}

impl View for Ages {
    const NAME: &'static str = "Ages";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_drawn(|ages, is_drawn, _| ages.told.push(is_drawn))
            .detach();
    }
}

impl Render for Ages {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("3 minutes ago")
    }
}

#[test]
fn a_view_is_told_as_the_host_draws_it_no_more_and_as_it_draws_it_again() {
    let mut cx = TestAppContext::new();
    cx.simulate_drawn(false);
    let ages = cx.open::<Ages>();
    let told = |cx: &mut TestAppContext| cx.update(&ages, |ages, _, _| ages.told.clone());
    assert_eq!(told(&mut cx), [false], "a view starts drawn");
    cx.simulate_drawn(true);
    assert_eq!(told(&mut cx), [false, true]);
    cx.simulate_drawn(false);
    cx.simulate_drawn(true);
    assert_eq!(told(&mut cx), [false, true], "nothing came between");
    cx.simulate_drawn(false);
    cx.run_until_parked();
    assert_eq!(told(&mut cx), [false, true, false]);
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
