//! A row of places a hand goes over: a pointer above it, a finger slid along it, a press and the
//! arrows reach one listener, each by the place it is at. The view says what stands in each place.
use super::{Ladder, Orientation, Spread, Whole, composite, focus_shown};
use crate::prelude::*;
use crate::{Div, Rems, TouchPhase};
use std::cell::Cell;
use std::rc::Rc;

const REACH: f32 = 1.8;

/// What a hand did to a row of places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// It is over this place now, or over none of them.
    Over(Option<usize>),
    /// A finger was lifted at this place, or an arrow stepped onto it.
    Settled(usize),
    /// It pressed this place, or Enter or Space did while the arrows stood on it.
    Pressed(usize),
}

#[derive(Clone, Copy, Debug, Default)]
struct Held {
    row: Option<Bounds<Pixels>>,
    at: Option<Pixels>,
    said: Option<usize>,
    pressed: Option<f32>,
}

impl Held {
    fn place(&self, count: usize) -> Option<usize> {
        let (row, at) = (self.row?, self.at?);
        let into = f32::from(at - row.origin.x) / f32::from(row.size.width).max(1.);
        let place = (into.max(0.) * count as f32) as usize;
        Some(place.min(count.checked_sub(1)?))
    }
}

/// Where the hand is over one row, kept by the view that draws the row. A view that shows the row
/// of something else lets go of it, since a row taken from under a hand says nothing.
#[derive(Clone, Debug, Default)]
pub struct HandOver(Rc<Cell<Held>>);

impl HandOver {
    pub fn let_go(&self) {
        self.0.set(Held {
            row: self.0.get().row,
            ..Held::default()
        });
    }

    pub fn spread(&self, count: usize, at: usize, whole: Whole, room: Rems) -> Spread {
        Spread::held(count, at, whole, room, self.0.get().pressed)
    }

    fn opens_the_next_picked_at(&self, at: Option<f32>) {
        self.0.set(Held {
            pressed: at,
            ..self.0.get()
        });
    }

    fn goes_to(&self, at: Option<Pixels>, count: usize) -> Option<Hand> {
        let held = Held { at, ..self.0.get() };
        let over = held.place(count);
        let pressed = held.pressed.filter(|_| over.is_none());
        self.0.set(Held {
            said: over,
            pressed,
            ..held
        });
        (over != held.said).then_some(Hand::Over(over))
    }

    fn lies(&self, row: Bounds<Pixels>, count: usize) -> Option<Hand> {
        let held = Held {
            row: Some(row),
            ..self.0.get()
        };
        let over = held.place(count);
        self.0.set(Held { said: over, ..held });
        over.map(|place| Hand::Over(Some(place)))
    }

    fn slid(&self, event: &ScrollEvent, count: usize) -> Vec<Hand> {
        let by = event.delta.pixel_delta(px(1.));
        let held = self.0.get();
        let at = match event.touch_phase {
            TouchPhase::Started => Some(event.position.x + by.x),
            TouchPhase::Moved | TouchPhase::Ended => held.at.map(|at| at + by.x),
            TouchPhase::Cancelled => None,
        };
        let Some(at) = at.filter(|_| by.y == px(0.)) else {
            return self.goes_to(None, count).into_iter().collect();
        };
        let over = match by.x == px(0.) {
            true => {
                self.0.set(Held {
                    at: Some(at),
                    ..held
                });
                None
            }
            false => self.goes_to(Some(at), count),
        };
        let mut says: Vec<Hand> = over.into_iter().collect();
        if matches!(event.touch_phase, TouchPhase::Ended) {
            says.extend(self.0.get().said.map(Hand::Settled));
            says.extend(self.goes_to(None, count));
        }
        says
    }
}

pub fn rises(place: usize, at: Option<usize>) -> f32 {
    at.map_or(0., |at| (1. - place.abs_diff(at) as f32 / REACH).max(0.))
}

type OnHand = Rc<dyn Fn(&Hand, &mut Window, &mut App)>;

struct Place {
    id: SharedString,
    name: SharedString,
    stands: AnyElement,
}

/// The row being built: its places share its width evenly, or stand as a `Spread` says.
pub struct UnderHand {
    id: SharedString,
    label: SharedString,
    over: HandOver,
    ladder: Ladder,
    theme: Theme,
    on_hand: OnHand,
    at: Option<usize>,
    gap: Rems,
    spread: Option<Spread>,
    places: Vec<Place>,
}

pub fn under_hand(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    over: &HandOver,
    ladder: &Ladder,
    theme: &Theme,
    on_hand: impl Fn(&Hand, &mut Window, &mut App) + 'static,
) -> UnderHand {
    UnderHand {
        id: id.into(),
        label: label.into(),
        over: over.clone(),
        ladder: *ladder,
        theme: *theme,
        on_hand: Rc::new(on_hand),
        at: None,
        gap: Rems(0.),
        spread: None,
        places: Vec::new(),
    }
}

impl UnderHand {
    pub fn at(mut self, place: Option<usize>) -> Self {
        self.at = place;
        self
    }

    pub fn gap(mut self, gap: Rems) -> Self {
        self.gap = gap;
        self
    }

    pub fn spread(mut self, spread: Spread) -> Self {
        self.gap = spread.apart();
        self.spread = Some(spread);
        self
    }

    pub fn place(
        mut self,
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        stands: impl IntoElement,
    ) -> Self {
        self.places.push(Place {
            id: id.into(),
            name: name.into(),
            stands: stands.into_any_element(),
        });
        self
    }
}

impl IntoElement for UnderHand {
    type Element = Div;

    fn into_element(self) -> Div {
        let Self {
            id,
            label,
            over,
            ladder,
            theme,
            on_hand,
            at,
            gap,
            spread,
            places,
        } = self;
        let (count, half) = (places.len(), gap / 2.);
        let (stepped, pressed) = (on_hand.clone(), on_hand.clone());
        let (steps, presses) = (over.clone(), over.clone());
        let stood = spread.clone();
        let row = composite(id.clone(), Role::ListBox, label)
            .orientation(Orientation::Horizontal)
            .active(at.unwrap_or(count.saturating_sub(1)), count)
            .on_move(move |place, window, cx| {
                steps.opens_the_next_picked_at(None);
                stepped(&Hand::Settled(place), window, cx);
            })
            .on_press(move |press, window, cx| {
                let stood = stood.as_ref().map(|spread| spread.stands_at(press.index));
                presses.opens_the_next_picked_at(stood);
                pressed(&Hand::Pressed(press.index), window, cx);
            });
        let items = row.items();
        let places = places.into_iter().enumerate().map(|(index, place)| {
            let stands = div()
                .id(place.id)
                .aria_label(place.name)
                .aria_selected(at == Some(index))
                .min_w_0()
                .px(half)
                .child(place.stands);
            let stands = match &spread {
                Some(spread) => stands.flex_auto().w(spread.wide(index) + gap),
                None => stands.flex_1(),
            };
            items.item(index, stands, Role::ListBoxOption)
        });
        let row = row.children(places).build();
        let row = focus_shown(row, &theme, |style| style).flex().w_full();
        let row = match ladder.touch {
            true => {
                let (over, on_hand) = (over.clone(), on_hand.clone());
                row.on_scroll_wheel(move |event: &ScrollEvent, window, cx| {
                    for hand in over.slid(event, count) {
                        on_hand(&hand, window, cx);
                    }
                })
            }
            false => {
                let (moved, left) = (over.clone(), over.clone());
                let (moves, leaves) = (on_hand.clone(), on_hand.clone());
                row.on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                    if let Some(hand) = moved.goes_to(Some(event.position.x), count) {
                        moves(&hand, window, cx);
                    }
                })
                .on_hover(move |is_over, window, cx| {
                    if *is_over {
                        return;
                    }
                    if let Some(hand) = left.goes_to(None, count) {
                        leaves(&hand, window, cx);
                    }
                })
            }
        };
        let lies = sensor(SharedString::from(format!("{id}-places")), row).on_bounds(
            move |row, window, cx| {
                if let Some(hand) = over.lies(*row, count) {
                    on_hand(&hand, window, cx);
                }
            },
        );
        let lies = match &spread {
            Some(spread) => lies.flex_none().w(spread.across() + gap),
            None => lies.w_full(),
        };
        div().flex().mx(-half).child(lies)
    }
}

#[cfg(test)]
mod tests {
    use gpui::point;
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::design::{rem, space};
    use crate::testing::TestAppContext;
    use crate::{ScrollDelta, ScrollSource};

    #[derive(Default, Serialize, Deserialize)]
    struct Hours {
        #[serde(skip)]
        heard: Vec<Hand>,
        #[serde(skip)]
        over: HandOver,
    }

    impl View for Hours {
        const NAME: &'static str = "Hours";
    }

    impl Render for Hours {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::light();
            let ladder = window.ladder();
            let heard = cx.listener(|hours: &mut Self, hand: &Hand, _, _| hours.heard.push(*hand));
            let row = under_hand("hours", "Hours", &self.over, &ladder, &theme, heard);
            (0..4).fold(row.gap(space::XS), |row, hour| {
                let stands = div().h(space::LG);
                row.place(format!("hour-{hour}"), format!("Hour {hour}"), stands)
            })
        }
    }

    fn hours(touch: bool) -> (TestAppContext, Entity<Hours>) {
        let mut cx = TestAppContext::new();
        let hours = cx.open::<Hours>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.simulate_bounds("hours-places", (10., 0.), (400., 40.));
        (cx, hours)
    }

    fn heard(cx: &mut TestAppContext, hours: &Entity<Hours>) -> Vec<Hand> {
        cx.update(hours, |hours, _, _| std::mem::take(&mut hours.heard))
    }

    fn moves(cx: &mut TestAppContext, x: f32) {
        let event = MouseMoveEvent {
            position: point(px(x), px(20.)),
            ..Default::default()
        };
        cx.simulate_mouse_move("hours", event);
    }

    fn slides(cx: &mut TestAppContext, row: &str, touch_phase: TouchPhase, x: f32, y: f32) {
        let event = ScrollEvent {
            position: point(px(196.), px(20.)),
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            touch_phase,
            source: ScrollSource::Touch,
            ..Default::default()
        };
        cx.simulate_scroll_wheel(row, event);
    }

    #[test]
    fn a_pointer_says_each_place_once_and_that_it_left() {
        let (mut cx, hours) = hours(false);
        moves(&mut cx, 12.);
        moves(&mut cx, 90.);
        moves(&mut cx, 215.);
        moves(&mut cx, 409.);
        cx.simulate_hover("hours", false);
        let said = [Some(0), Some(2), Some(3), None].map(Hand::Over);
        assert_eq!(heard(&mut cx, &hours), said);
    }

    #[test]
    fn a_row_that_changes_under_a_still_hand_says_the_place_again() {
        let (mut cx, hours) = hours(false);
        cx.simulate_bounds("hours-places", (10., 0.), (300., 40.));
        assert_eq!(heard(&mut cx, &hours), [], "no hand is over it");
        moves(&mut cx, 215.);
        cx.simulate_bounds("hours-places", (10., 0.), (800., 40.));
        cx.simulate_bounds("hours-places", (20., 0.), (800., 40.));
        let said = [Some(2), Some(1), Some(0)].map(Hand::Over);
        assert_eq!(heard(&mut cx, &hours), said);
    }

    #[test]
    fn a_row_let_go_of_says_the_place_of_the_next_move() {
        let (mut cx, hours) = hours(false);
        moves(&mut cx, 215.);
        cx.update(&hours, |hours, _, _| hours.over.let_go());
        cx.simulate_bounds("hours-places", (10., 0.), (410., 40.));
        moves(&mut cx, 215.);
        let said = [Some(2), Some(2)].map(Hand::Over);
        assert_eq!(heard(&mut cx, &hours), said);
    }

    #[test]
    fn a_finger_slid_along_it_settles_where_it_is_lifted() {
        let (mut cx, hours) = hours(true);
        slides(&mut cx, "hours", TouchPhase::Started, -10., 0.);
        slides(&mut cx, "hours", TouchPhase::Moved, 100., 0.);
        slides(&mut cx, "hours", TouchPhase::Moved, 900., 0.);
        slides(&mut cx, "hours", TouchPhase::Moved, -900., 0.);
        slides(&mut cx, "hours", TouchPhase::Ended, 0., 0.);
        slides(&mut cx, "hours", TouchPhase::Moved, -100., 0.);
        let said = [
            Hand::Over(Some(1)),
            Hand::Over(Some(2)),
            Hand::Over(Some(3)),
            Hand::Over(Some(2)),
            Hand::Settled(2),
            Hand::Over(None),
        ];
        assert_eq!(heard(&mut cx, &hours), said);
    }

    #[test]
    fn a_finger_that_scrolls_the_page_or_is_called_off_settles_nowhere() {
        let (mut cx, hours) = hours(true);
        slides(&mut cx, "hours", TouchPhase::Started, 0., -10.);
        slides(&mut cx, "hours", TouchPhase::Moved, -50., 0.);
        slides(&mut cx, "hours", TouchPhase::Ended, 0., 0.);
        assert_eq!(heard(&mut cx, &hours), []);
        slides(&mut cx, "hours", TouchPhase::Started, -10., 0.);
        slides(&mut cx, "hours", TouchPhase::Cancelled, 0., 0.);
        let said = [Some(1), None].map(Hand::Over);
        assert_eq!(heard(&mut cx, &hours), said);
    }

    #[test]
    fn a_press_names_its_place_and_the_arrows_begin_at_the_last() {
        for touch in [false, true] {
            let (mut cx, hours) = hours(touch);
            cx.simulate_click("hour-1");
            cx.simulate_focus("hours");
            cx.simulate_key_down("hours", "left");
            let said = [Hand::Pressed(1), Hand::Settled(2)];
            assert_eq!(heard(&mut cx, &hours), said, "touch {touch}");
        }
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Cards {
        #[serde(skip)]
        at: usize,
        #[serde(skip)]
        over: HandOver,
    }

    const MANY: usize = 49;
    const ROOM: Rems = rem(310.);

    impl Cards {
        fn spread(&self) -> Spread {
            let card = Whole {
                wide: rem(26.),
                apart: rem(4.),
            };
            self.over.spread(MANY, self.at, card, ROOM)
        }
    }

    impl View for Cards {
        const NAME: &'static str = "Cards";
    }

    impl Render for Cards {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::light();
            let ladder = window.ladder();
            let on_hand = cx.listener(|cards: &mut Self, hand: &Hand, _, cx| {
                let place = match *hand {
                    Hand::Over(place) => place,
                    Hand::Settled(place) | Hand::Pressed(place) => Some(place),
                };
                cards.at = place.unwrap_or(cards.at);
                cx.notify();
            });
            let row = under_hand("cards", "Cards", &self.over, &ladder, &theme, on_hand);
            let row = row.spread(self.spread()).at(Some(self.at));
            (0..MANY).fold(row, |row, card| {
                row.place(format!("card-{card}"), format!("Card {card}"), div())
            })
        }
    }

    fn cards(touch: bool) -> (TestAppContext, Entity<Cards>) {
        let mut cx = TestAppContext::new();
        let cards = cx.open::<Cards>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.simulate_bounds("cards-places", (0., 0.), (311., 32.));
        (cx, cards)
    }

    fn drawn_from_and_to(cx: &TestAppContext, card: usize) -> (f32, f32) {
        let wide = |card: usize| {
            let style = cx.style(&format!("card-{card}"));
            let Some(gpui::Length::Definite(wide)) = style.size.width else {
                panic!("card {card} says how wide it is")
            };
            f32::from(wide.to_pixels(px(0.).into(), px(super::super::ROOT as f32)))
        };
        let before: f32 = (0..card).map(wide).sum();
        (before, before + wide(card))
    }

    #[test]
    fn many_cards_stay_in_their_room_and_the_one_a_hand_is_at_is_under_it() {
        let (mut cx, cards) = cards(true);
        slides(&mut cx, "cards", TouchPhase::Started, -100., 0.);
        for x in [96., 150., 224., 310.] {
            let by = x - cx.update(&cards, |cards, _, _| {
                f32::from(cards.over.0.get().at.unwrap())
            });
            slides(&mut cx, "cards", TouchPhase::Moved, by, 0.);
            let at = cx.update(&cards, |cards, _, _| cards.at);
            assert_eq!(at, ((x / 311. * MANY as f32) as usize).min(MANY - 1));
            let (from, to) = drawn_from_and_to(&cx, at);
            assert!((from..=to).contains(&x), "{x} is over {from} to {to}");
            assert!(
                (to - from - 27.).abs() < 1e-2,
                "whole, with what is between"
            );
            assert!(drawn_from_and_to(&cx, MANY - 1).1 <= 311. + 1e-2);
        }
    }

    #[test]
    fn what_a_screen_rounds_each_card_by_is_shared_so_the_last_ends_where_the_room_does() {
        let (cx, _) = cards(true);
        for card in 0..MANY {
            let style = cx.style(&format!("card-{card}"));
            let shares = (style.flex_grow, style.flex_shrink);
            assert_eq!(shares, (Some(1.), Some(1.)), "card {card}");
        }
    }

    #[test]
    fn a_card_pressed_among_many_opens_under_the_finger_until_the_arrows_go_on() {
        let (mut cx, cards) = cards(true);
        for card in [9, 30, 47, 46, 2] {
            let (from, to) = drawn_from_and_to(&cx, card);
            let finger = (from + to) / 2.;
            cx.simulate_click(&format!("card-{card}"));
            cx.run_until_parked();
            assert_eq!(cx.update(&cards, |cards, _, _| cards.at), card);
            let (from, to) = drawn_from_and_to(&cx, card);
            assert!((from..=to).contains(&finger), "{card} left the finger");
        }
        cx.simulate_click("card-9");
        cx.run_until_parked();
        cx.simulate_focus("cards");
        cx.simulate_key_down("cards", "right");
        cx.run_until_parked();
        let pressed = cx.update(&cards, |cards, _, _| cards.over.0.get().pressed);
        assert_eq!(pressed, None);
    }

    #[test]
    fn a_hand_lifts_the_places_beside_it_and_none_two_away() {
        assert_eq!([4, 6, 7].map(|place| rises(place, Some(4))), [1., 0., 0.]);
        assert_eq!(rises(3, Some(4)), rises(5, Some(4)));
        assert!(rises(5, Some(4)) > 0.4);
        assert_eq!(rises(4, None), 0.);
    }
}
