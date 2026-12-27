//! A list whose rows hold presses of their own, as one Tab stop: the arrows walk the rows and the
//! presses of a row, and Enter or Space does what a click on that press does. A person on the keys
//! reaches what stands after the list in one Tab, however long the list is.
use std::cell::Cell;
use std::rc::Rc;

use super::{Button, CellStep, Composite, Press, composite, item};
use crate::prelude::*;
use crate::{Div, Stateful};

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type Pressing = Rc<dyn Fn(&Press, &mut Window, &mut App)>;
type Standing = Rc<dyn Fn(usize, Option<usize>, bool, &mut Window, &mut App)>;

/// Where a person stands in a [`rows`], kept by the view that draws them: on a row by its name, so
/// a row that moves keeps them, and where that row is gone, on the one that took its place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stand {
    row: SharedString,
    at: usize,
    press: Option<usize>,
    by_keys: bool,
}

impl Stand {
    pub fn goes_to(&self, row: impl Into<SharedString>, at: usize) -> Self {
        Self {
            row: row.into(),
            at,
            press: None,
            by_keys: self.by_keys,
        }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn is_by_keys(&self) -> bool {
        self.by_keys
    }
}

/// One row of a [`rows`]: its name, which no other row has, and what each of its presses does, from
/// the row's start to its end.
pub struct Presses {
    row: SharedString,
    does: Vec<Option<Click>>,
    lead: usize,
}

impl Presses {
    pub fn of(row: impl Into<SharedString>) -> Self {
        Self {
            row: row.into(),
            does: Vec::new(),
            lead: 0,
        }
    }

    pub fn press(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.does.push(Some(Rc::new(click)));
        self
    }

    pub fn lead(mut self, click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.lead = self.does.len();
        self.press(click)
    }

    pub fn idle(mut self) -> Self {
        self.does.push(None);
        self
    }

    fn last(&self) -> usize {
        self.does.len().saturating_sub(1)
    }

    fn met_at(&self, press: Option<usize>) -> usize {
        press.unwrap_or(self.lead).min(self.last())
    }
}

/// The maker of a [`rows`]'s rows. The view draws each row and each press, and this gives them
/// their place, their role and their click.
#[derive(Clone)]
pub struct Rows {
    held: Rc<[Presses]>,
    goes_on: bool,
    row: usize,
    press: usize,
    by_keys: bool,
    pressing: Pressing,
}

/// All a list's maker puts on one of its rows, for the key of a row kept by `cx.memo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub(super) at: usize,
    pub(super) of: Option<usize>,
    pub(super) met: Option<usize>,
    pub(super) is_lit: bool,
}

impl Rows {
    pub fn kept(&self, at: usize) -> Kept {
        Kept {
            at,
            of: self.of(),
            met: self.met(at),
            is_lit: self.is_lit(at),
        }
    }

    fn of(&self) -> Option<usize> {
        (!self.goes_on).then_some(self.held.len())
    }

    pub fn met(&self, at: usize) -> Option<usize> {
        (at == self.row).then_some(self.press)
    }

    pub fn stands_at(&self) -> usize {
        self.row
    }

    pub fn is_lit(&self, at: usize) -> bool {
        self.by_keys && at == self.row
    }

    /// `name` is what a person who sees the row reads first. The app names a row that has no name of
    /// its own by every word it draws, however long.
    pub fn row(
        &self,
        at: usize,
        name: impl Into<SharedString>,
        element: Stateful<Div>,
    ) -> Stateful<Div> {
        let row = element.role(Role::Row).aria_row_index(at + 1);
        row.aria_label(name)
    }

    pub fn press(
        &self,
        at: usize,
        press: usize,
        element: Stateful<Div>,
        role: Role,
    ) -> Stateful<Div> {
        let element = match self.held[at].does[press] {
            Some(_) => element.on_click(self.click(at, press)),
            None => element.aria_disabled(true),
        };
        self.made(at, press, element, role)
    }

    pub fn click(
        &self,
        at: usize,
        press: usize,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let pressing = self.pressing.clone();
        move |click, window, app| {
            let press = Press {
                index: at,
                cell: Some(press),
                click: click.clone(),
            };
            pressing(&press, window, app)
        }
    }

    pub fn option(&self, at: usize, element: Stateful<Div>, picked: bool) -> Stateful<Div> {
        let does = self.held.get(at).and_then(|row| row.does.first());
        let is_idle = !matches!(does, Some(Some(_)));
        let element = element
            .on_click(self.click(at, 0))
            .aria_selected(picked)
            .when(is_idle, |row| row.cursor_default());
        item(element, Role::ListBoxOption, at == self.row)
            .aria_position_in_set(at + 1)
            .when_some(self.of(), |row, of| row.aria_size_of_set(of))
    }

    pub fn made(
        &self,
        at: usize,
        press: usize,
        element: Stateful<Div>,
        role: Role,
    ) -> Stateful<Div> {
        let is_met = (at, press) == (self.row, self.press);
        let mut element = item(element, role, is_met);
        let name = element.interactivity().interactions().aria.label.clone();
        div()
            .id(format!("cell-{press}"))
            .role(Role::GridCell)
            .when_some(name, |cell, name| cell.aria_label(name))
            .child(element)
    }

    pub fn button<F>(&self, at: usize, press: usize, button: Button<F>) -> Stateful<Div>
    where
        F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    {
        let is_met = (at, press) == (self.row, self.press);
        div()
            .id(format!("cell-{press}"))
            .role(Role::GridCell)
            .child(button.item(is_met))
    }
}

pub fn rows(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    stand: &Stand,
    held: Vec<Presses>,
    moved: impl Fn(Stand, &mut Window, &mut App) + 'static,
) -> (Stateful<Div>, Rows) {
    let walk = Walk::of(stand, held, moved);
    let list = composite(id, Role::Grid, label)
        .cells(walk.press)
        .on_move_cell(walk.steps());
    let count = walk.held.len();
    let (list, made) = walk.over(list);
    (list.aria_row_count(count), made)
}

pub fn options(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    stand: &Stand,
    held: Vec<Presses>,
    moved: impl Fn(Stand, &mut Window, &mut App) + 'static,
) -> (Stateful<Div>, Rows) {
    Walk::of(stand, held, moved).over(composite(id, Role::ListBox, label))
}

pub fn columns(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    stand: &Stand,
    held: Vec<Presses>,
    moved: impl Fn(Stand, &mut Window, &mut App) + 'static,
) -> (Stateful<Div>, Rows) {
    let line = composite(id, Role::ListBox, label).orientation(super::Orientation::Horizontal);
    Walk::of(stand, held, moved).over(line)
}

pub fn partly((mut list, made): (Stateful<Div>, Rows), goes_on: bool) -> (Stateful<Div>, Rows) {
    if goes_on {
        list.interactivity().interactions().aria.row_count = None;
    }
    (list, Rows { goes_on, ..made })
}

struct Walk {
    held: Rc<[Presses]>,
    row: usize,
    press: usize,
    by_keys: bool,
    now: Rc<Cell<(usize, Option<usize>)>>,
    stands: Standing,
}

impl Walk {
    fn of(
        stand: &Stand,
        held: Vec<Presses>,
        moved: impl Fn(Stand, &mut Window, &mut App) + 'static,
    ) -> Self {
        let held: Rc<[Presses]> = held.into();
        let found = held.iter().position(|row| row.row == stand.row);
        let row = found.unwrap_or(stand.at.min(held.len().saturating_sub(1)));
        let press = held.get(row).map_or(0, |row| row.met_at(stand.press));
        let now = Rc::new(Cell::new((row, stand.press)));
        let stands = {
            let (held, now) = (held.clone(), now.clone());
            move |at: usize, press, by_keys, window: &mut Window, app: &mut App| {
                now.set((at, press));
                let row = held[at].row.clone();
                let stand = Stand {
                    row,
                    at,
                    press,
                    by_keys,
                };
                moved(stand, window, app)
            }
        };
        Self {
            held,
            row,
            press,
            by_keys: stand.by_keys,
            now,
            stands: Rc::new(stands),
        }
    }

    fn steps(&self) -> impl Fn(CellStep, &mut Window, &mut App) + 'static {
        let (held, now, stands) = (self.held.clone(), self.now.clone(), self.stands.clone());
        move |step: CellStep, window: &mut Window, app: &mut App| {
            let (at, press) = now.get();
            let row = &held[at];
            let to = step.land(row.met_at(press), row.last());
            stands(at, Some(to), true, window, app)
        }
    }

    fn pressing(&self) -> Pressing {
        let (held, now, stands) = (self.held.clone(), self.now.clone(), self.stands.clone());
        Rc::new(move |press: &Press, window: &mut Window, app: &mut App| {
            let row = &held[press.index];
            let is_by_keys = press.cell.is_none();
            let cell = press.cell.or(now.get().1);
            stands(press.index, cell, is_by_keys, window, app);
            let at = row.met_at(cell);
            if let Some(Some(click)) = row.does.get(at) {
                click(&press.click, window, app)
            }
        })
    }

    fn over(self, list: Composite) -> (Stateful<Div>, Rows) {
        let pressing = self.pressing();
        let made = Rows {
            held: self.held.clone(),
            goes_on: false,
            row: self.row,
            press: self.press,
            by_keys: self.by_keys,
            pressing: pressing.clone(),
        };
        let (now, stands) = (self.now, self.stands);
        let list = list
            .active(self.row, self.held.len())
            .on_move(move |to, window, app| stands(to, now.get().1, true, window, app))
            .on_press(move |press, window, app| pressing(press, window, app));
        (list.build(), made)
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::design::{ladder, tick_box};
    use crate::testing::TestAppContext;
    use crate::wire;

    const AS_LONG_AS_IT_IS: &str = "what somebody wrote of the boat, which has no end";

    #[derive(Default, Serialize, Deserialize)]
    struct Boats {
        names: Vec<String>,
        ticked: Vec<String>,
        opened: Vec<String>,
        is_sending: bool,
        #[serde(skip)]
        stand: Stand,
    }

    impl View for Boats {
        const NAME: &'static str = "Boats";
    }

    impl Render for Boats {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::light();
            let ladder = ladder(window.touch());
            let held = self.names.iter().map(|name| {
                let (ticks, opens) = (name.clone(), name.clone());
                let tick = cx.listener(move |boats: &mut Self, _: &ClickEvent, _, cx| {
                    boats.ticked.push(ticks.clone());
                    cx.notify();
                });
                let open = cx.listener(move |boats: &mut Self, _: &ClickEvent, _, cx| {
                    boats.opened.push(opens.clone());
                    cx.notify();
                });
                let held = Presses::of(name.clone());
                match self.is_sending {
                    true => held.idle().lead(open),
                    false => held.press(tick).lead(open),
                }
            });
            let moved = cx.processor(|boats: &mut Self, stand: Stand, _, cx| {
                boats.stand = stand;
                cx.notify();
            });
            let (list, made) = rows("boats", "Boats", &self.stand, held.collect(), moved);
            let drawn = self.names.iter().enumerate().map(|(at, name)| {
                let on = self.ticked.contains(name);
                let label = format!("Tick {name}");
                let is_idle = !self.is_sending;
                let click = made.click(at, 0);
                let id = format!("tick-{name}");
                let tick = tick_box(id, label, on, is_idle, &ladder, &theme, click);
                let open = div()
                    .id(format!("open-{name}"))
                    .aria_label(format!("Open {name}"))
                    .aria_description(AS_LONG_AS_IT_IS)
                    .child(name.clone())
                    .child(AS_LONG_AS_IT_IS);
                let row = div()
                    .id(format!("row-{name}"))
                    .when(made.is_lit(at), |row| row.bg(theme.hover))
                    .child(made.made(at, 0, tick, Role::CheckBox))
                    .child(made.press(at, 1, open, Role::Button));
                made.row(at, name.clone(), row)
            });
            let drawn: Vec<_> = drawn.collect();
            let after = div()
                .id("after")
                .role(Role::Button)
                .focusable()
                .on_click(|_, _, _| {})
                .child("After");
            div().child(list.children(drawn)).child(after)
        }
    }

    fn boats() -> (TestAppContext, Entity<Boats>) {
        let mut cx = TestAppContext::new();
        let boats = cx.open::<Boats>();
        cx.update(&boats, |boats, _, cx| {
            boats.names = ["Heron", "Teal", "Wren"].map(String::from).to_vec();
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_tab(true);
        (cx, boats)
    }

    fn keys(cx: &mut TestAppContext, pressed: &[&str]) {
        for key in pressed {
            cx.simulate_key_down("boats", key);
            cx.run_until_parked();
        }
    }

    fn holds_the_keys(cx: &TestAppContext) -> Option<&str> {
        cx.focused()?.key()
    }

    fn is_met(cx: &TestAppContext, key: &str) -> bool {
        cx.interactivity(key).aria.active_descendant
    }

    #[test]
    fn a_row_and_its_cells_are_named_and_not_by_all_they_draw() {
        let (cx, _) = boats();
        let name = |node: &wire::Node| {
            let label = node.interactivity()?.aria.label.as_ref()?;
            Some(label.to_string())
        };
        let row = cx.node("row-Heron");
        assert_eq!(name(row).as_deref(), Some("Heron"));
        let cells: Vec<_> = row.children().iter().map(name).collect();
        let named = ["Tick Heron", "Open Heron"].map(|name| Some(name.to_owned()));
        assert_eq!(cells, named);
    }

    #[test]
    fn a_list_is_one_tab_stop_however_many_rows_it_has() {
        let (mut cx, _) = boats();
        cx.simulate_focus("boats");
        cx.simulate_tab(true);
        assert_eq!(holds_the_keys(&cx), Some("after"));
        cx.simulate_tab(false);
        assert_eq!(holds_the_keys(&cx), Some("boats"));
    }

    #[test]
    fn the_arrows_walk_the_rows_and_their_presses_and_enter_presses_the_one_they_are_at() {
        let (mut cx, boats) = boats();
        assert!(is_met(&cx, "open-Heron"), "the press that leads");
        keys(&mut cx, &["down", "enter"]);
        keys(&mut cx, &["left", "space", "down", "space"]);
        keys(&mut cx, &["right", "enter"]);
        let (opened, ticked) = cx.update(&boats, |boats, _, _| {
            (boats.opened.clone(), boats.ticked.clone())
        });
        assert_eq!(opened, ["Teal", "Wren"]);
        assert_eq!(ticked, ["Teal", "Wren"]);
    }

    #[test]
    fn a_click_does_its_press_once_and_the_arrows_go_on_from_there() {
        let (mut cx, boats) = boats();
        cx.simulate_click("tick-Teal");
        cx.run_until_parked();
        assert!(is_met(&cx, "tick-Teal"));
        let ticked = cx.update(&boats, |boats, _, _| boats.ticked.clone());
        assert_eq!(ticked, ["Teal"]);
        keys(&mut cx, &["down"]);
        assert!(is_met(&cx, "tick-Wren"));
    }

    #[test]
    fn who_stands_on_a_row_goes_with_it_and_to_the_one_that_took_its_place_once_it_is_gone() {
        let (mut cx, boats) = boats();
        keys(&mut cx, &["down"]);
        let named = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let names = named(&["Teal", "Heron", "Wren"]);
        cx.update(&boats, |boats, _, cx| {
            boats.names = names;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(is_met(&cx, "open-Teal"));
        keys(&mut cx, &["down"]);
        let names = named(&["Teal", "Wren"]);
        cx.update(&boats, |boats, _, cx| {
            boats.names = names;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(is_met(&cx, "open-Wren"));
    }

    #[test]
    fn who_pressed_a_row_by_a_key_stands_on_it_though_no_arrow_took_them_there() {
        let (mut cx, boats) = boats();
        keys(&mut cx, &["enter"]);
        cx.update(&boats, |boats, _, cx| {
            boats.names = ["Teal", "Heron", "Wren"].map(String::from).to_vec();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(is_met(&cx, "open-Heron"));
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Harbours {
        picked: Option<String>,
        goes_on: bool,
        #[serde(skip)]
        stand: Stand,
    }

    impl View for Harbours {
        const NAME: &'static str = "Harbours";
    }

    impl Render for Harbours {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let names = ["East", "West"];
            let held = names.map(|name| {
                let pick = cx.listener(move |harbours: &mut Self, _: &ClickEvent, _, cx| {
                    harbours.picked = Some(name.to_owned());
                    cx.notify();
                });
                Presses::of(name).press(pick)
            });
            let moved = cx.processor(|harbours: &mut Self, stand: Stand, _, cx| {
                harbours.stand = stand;
                cx.notify();
            });
            let list = options("harbours", "Harbours", &self.stand, held.into(), moved);
            let (list, made) = partly(list, self.goes_on);
            let drawn = names.into_iter().enumerate().map(|(at, name)| {
                let (id, made) = (format!("harbour-{name}"), made.clone());
                let is_picked = self.picked.as_deref() == Some(name);
                let deps = (is_picked, made.kept(at));
                cx.memo(id.clone(), deps, move |_, _, _| {
                    made.option(at, div().id(id.clone()).child(name), is_picked)
                })
            });
            let drawn: Vec<_> = drawn.collect();
            list.children(drawn)
        }
    }

    #[test]
    fn a_list_of_one_press_rows_is_walked_by_the_arrows_and_says_the_picked_one() {
        let mut cx = TestAppContext::new();
        cx.open::<Harbours>();
        cx.run_until_parked();
        cx.simulate_focus("harbours");
        for key in ["down", "enter"] {
            cx.simulate_key_down("harbours", key);
            cx.run_until_parked();
        }
        assert!(is_met(&cx, "harbour-West"));
        let is_picked = |cx: &TestAppContext, key: &str| cx.interactivity(key).aria.selected;
        assert_eq!(is_picked(&cx, "harbour-West"), Some(true));
        assert_eq!(is_picked(&cx, "harbour-East"), Some(false));
        cx.simulate_click("harbour-East");
        cx.run_until_parked();
        assert_eq!(is_picked(&cx, "harbour-East"), Some(true));
        assert!(is_met(&cx, "harbour-East"));
    }

    #[test]
    fn a_row_of_one_press_says_which_of_how_many_it_is() {
        let mut cx = TestAppContext::new();
        let harbours = cx.open::<Harbours>();
        cx.run_until_parked();
        let place = |cx: &TestAppContext| {
            let aria = &cx.interactivity("harbour-West").aria;
            (aria.position_in_set, aria.size_of_set)
        };
        assert_eq!(place(&cx), (Some(2), Some(2)));
        cx.update(&harbours, |harbours, _, cx| {
            harbours.goes_on = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(place(&cx), (Some(2), None), "how many is not read yet");
    }

    #[test]
    fn a_press_that_does_nothing_now_is_reached_and_says_so() {
        let (mut cx, boats) = boats();
        cx.update(&boats, |boats, _, cx| {
            boats.is_sending = true;
            cx.notify();
        });
        cx.run_until_parked();
        keys(&mut cx, &["left", "space"]);
        assert!(is_met(&cx, "tick-Heron"));
        assert_eq!(cx.interactivity("tick-Heron").aria.disabled, Some(true));
        assert!(cx.update(&boats, |boats, _, _| boats.ticked.is_empty()));
    }
}
