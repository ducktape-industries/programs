//! Three rows carried about, by the pointer and by keys: what is drawn while one is over the others,
//! where it lands, what is said of it, and what a click, a press let go off the list and a list at
//! rest leave alone.
use serde::{Deserialize, Serialize};

use super::*;
use crate::design::{composite, item};
use crate::testing::TestAppContext;
use crate::wire::ElementIdWire;

const TALL: f32 = 30.;

#[test]
fn a_row_that_takes_others_in_takes_them_between_its_quarters() {
    let lands = [0., 0.24, 0.25, 0.75, 0.76, 1.].map(Lands::on_a_holder);
    let [above, inside, below] = [Lands::Above, Lands::Inside, Lands::Below];
    assert_eq!(lands, [above, above, inside, inside, below, below]);
}

#[derive(Default, Serialize, Deserialize)]
struct Shelf {
    rows: Vec<u64>,
    fixed: Option<u64>,
    unread: Option<u64>,
    picked: usize,
    #[serde(skip)]
    carrying: Carrying<u64>,
    #[serde(skip)]
    let_go: Vec<LetGo<u64>>,
}

impl Shelf {
    fn index(&self, row: u64, over: u64, lands: Lands) -> usize {
        let mut others = self.rows.iter().filter(|other| **other != row);
        let over = others.position(|other| *other == over);
        over.expect("a row of the shelf") + usize::from(lands == Lands::Below)
    }
}

impl View for Shelf {
    const NAME: &'static str = "Shelf";
    const CAPABILITIES: &'static [crate::methods::Capability] = &[crate::methods::Capability::Host];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            rows: vec![1, 2, 3],
            fixed: Some(2),
            ..Self::default()
        }
    }
}

impl Carries for Shelf {
    type Row = u64;
    type Place = usize;

    fn carrying(&self) -> &Carrying<u64> {
        &self.carrying
    }

    fn carrying_mut(&mut self) -> &mut Carrying<u64> {
        &mut self.carrying
    }

    fn carries(&self, row: &u64) -> bool {
        self.fixed != Some(*row)
    }

    fn lands(&self, _: &u64, over: &u64, share_down: f32) -> Option<(u64, Lands)> {
        let lands = match share_down < 0.5 {
            true => Lands::Above,
            false => Lands::Below,
        };
        Some((*over, lands))
    }

    fn new_place(&self, row: &u64, (over, lands): &(u64, Lands)) -> Option<usize> {
        let at = self.index(*row, *over, *lands);
        (self.rows.get(at) != Some(row)).then_some(at)
    }

    fn called(&self, row: &u64) -> String {
        format!("Row {row}")
    }

    fn let_go(&mut self, carried: LetGo<u64>, _: &mut Window, _: &mut Context<Self>) {
        let at = self.index(carried.row, carried.over, carried.lands);
        self.rows.retain(|row| *row != carried.row);
        self.rows.insert(at, carried.row);
        self.let_go.push(carried);
    }
}

impl Render for Shelf {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::light();
        let rows: Rc<[u64]> = self.rows.clone().into();
        let mut drawn = CarriedRows::new(self, rows.clone(), theme.background, &theme);
        let onto = self.carrying.carried_onto();
        let onto = onto.and_then(|onto| self.rows.iter().position(|row| row == onto));
        let active = onto.unwrap_or(self.picked);
        let keyed = rows.clone();
        let list = composite("shelf", Role::ListBox, "Shelf")
            .active(active, rows.len())
            .on_move(cx.processor(|shelf, index: usize, _, cx| {
                shelf.picked = index;
                cx.notify();
            }))
            .first(cx.processor(move |shelf, event: KeyDownEvent, window, cx| {
                let picked = keyed.get(shelf.picked);
                carried_by_keys(shelf, &keyed, picked, &event, window, cx)
            }));
        for (index, row) in rows.iter().enumerate() {
            let shows = (*row, self.unread == Some(*row), index == active);
            drawn.row(row, &format!("row-{row}"), shows, cx, |_, shows, _| {
                let (row, unread, is_active) = shows;
                let drawn = div()
                    .id(ElementId::Name(format!("row-{row}").into()))
                    .mt(px(4.))
                    .aria_selected(false)
                    .child(format!("Row {row}"))
                    .children(unread.then_some("unread"));
                item(drawn, Role::ListBoxOption, *is_active)
            });
        }
        let list = drawn.on(list.build().flex().flex_col(), window.touch(), cx);
        let scroller = div().id("shelves").overflow_y_scroll().child(list);
        carried_within(self, scroller, cx).child(carried_said(self, cx))
    }
}

fn shelf() -> (TestAppContext, Entity<Shelf>) {
    let mut cx = TestAppContext::new();
    let shelf = cx.open::<Shelf>();
    cx.run_until_parked();
    for row in 1..=3 {
        told(&mut cx, row, row - 1);
    }
    (cx, shelf)
}

fn told(cx: &mut TestAppContext, row: u64, place: u64) {
    let top = TALL * place as f32;
    cx.simulate_bounds(&format!("bounds-row-{row}"), (0., top), (200., TALL));
}

fn at(y: f32) -> Point<Pixels> {
    point(px(100.), px(y))
}

fn press(cx: &mut TestAppContext, row: &str, y: f32) {
    let press = MouseDownEvent {
        button: MouseButton::Left,
        position: at(y),
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(row, press);
    cx.run_until_parked();
}

fn moves_over(cx: &mut TestAppContext, over: &str, at: Point<Pixels>, held: bool) {
    let moved = MouseMoveEvent {
        position: at,
        pressed_button: held.then_some(MouseButton::Left),
        modifiers: Default::default(),
    };
    cx.simulate_mouse_move(over, moved);
    cx.run_until_parked();
}

fn move_to(cx: &mut TestAppContext, over: &str, y: f32, held: bool) {
    moves_over(cx, over, at(y), held);
}

fn releases_over(cx: &mut TestAppContext, over: &str, at: Point<Pixels>) {
    let release = MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Default::default(),
        click_count: 1,
    };
    cx.simulate_mouse_up(over, release);
    cx.run_until_parked();
}

fn release(cx: &mut TestAppContext, over: &str, y: f32) {
    releases_over(cx, over, at(y));
}

fn told_the_list(cx: &mut TestAppContext, seen: (f32, f32)) {
    cx.simulate_bounds("carried-over", (0., 0.), (200., 3. * TALL));
    cx.simulate_bounds("shelves-seen", (0., seen.0), (200., seen.1));
    cx.run_until_parked();
}

fn told_the_whole_list(cx: &mut TestAppContext) {
    told_the_list(cx, (0., 3. * TALL));
}

fn aloft(shelf: &Entity<Shelf>) -> Option<Bounds<Pixels>> {
    shelf.read(|shelf| shelf.carrying.aloft(&shelf.rows).map(|aloft| aloft.at))
}

fn would_land(shelf: &Entity<Shelf>) -> Option<(u64, Lands)> {
    shelf.read(|shelf| landing(shelf, &shelf.rows))
}

fn slides_over(cx: &TestAppContext, row: &str) -> Option<u32> {
    let motion = cx.interactivity(row).motion.as_ref()?;
    motion.moves.as_ref().map(|moves| moves.timing.duration_ms)
}

fn lowered_by(
    cx: &mut TestAppContext,
    shelf: &Entity<Shelf>,
    change: impl FnOnce(&mut Shelf),
) -> Vec<String> {
    cx.update(shelf, |shelf, _, cx| {
        change(shelf);
        cx.notify();
    });
    cx.run_until_parked();
    cx.memos_lowered()
}

#[test]
fn a_change_lowers_the_rows_that_show_it_and_no_other_however_many_there_are() {
    for many in [4, 60] {
        let (mut cx, shelf) = shelf();
        cx.memo_checks(false);
        let came = lowered_by(&mut cx, &shelf, |shelf| shelf.rows = (1..=many).collect());
        assert_eq!(came.len() as u64, many - 3, "the rows that came");
        let none: [&str; 0] = [];
        assert_eq!(lowered_by(&mut cx, &shelf, |_| ()), none, "of {many}");
        let two = lowered_by(&mut cx, &shelf, |shelf| shelf.unread = Some(2));
        assert_eq!(two, ["bounds-row-2"], "of {many}");
        let both = lowered_by(&mut cx, &shelf, |shelf| shelf.unread = Some(3));
        assert_eq!(both, ["bounds-row-2", "bounds-row-3"], "of {many}");
        let swapped = lowered_by(&mut cx, &shelf, |shelf| shelf.rows.swap(1, 3));
        assert_eq!(
            swapped, none,
            "a row that only changes its place is the row it was"
        );
    }
}

#[test]
fn a_press_that_does_not_move_lifts_nothing() {
    let (mut cx, shelf) = shelf();
    press(&mut cx, "row-1", 10.);
    move_to(&mut cx, "row-1", 11., true);
    assert!(cx.find("row-1-left").is_none());
    release(&mut cx, "row-1", 11.);
    assert!(shelf.read(|shelf| shelf.let_go.is_empty()));
    assert_eq!(slides_over(&cx, "row-1"), None, "and nothing slides after");
}

#[test]
fn a_carried_row_follows_the_pointer_and_no_other_moves_until_it_is_let_go() {
    let (mut cx, shelf) = shelf();
    press(&mut cx, "row-1", 10.);
    move_to(&mut cx, "row-3", 80., true);
    told_the_whole_list(&mut cx);
    assert_eq!(cx.style("row-1-left").opacity, Some(LEFT_BEHIND));
    assert!(
        cx.interactivity("row-1-left").role.is_none(),
        "what it left behind is no row"
    );
    assert_eq!(
        cx.texts(),
        ["Row 1", "Row 2", "Row 3", "Row 1"],
        "its place stays, and it is drawn over them all"
    );
    let first = aloft(&shelf).expect("it is carried");
    assert_eq!(
        first.origin,
        point(px(0.), px(60.)),
        "no lower than its list"
    );
    move_to(&mut cx, "carried-everywhere", 45., true);
    let second = aloft(&shelf).expect("it is still carried");
    assert_eq!(
        second.origin,
        point(px(0.), px(35.)),
        "held where it was pressed"
    );
    assert_eq!(second.size, first.size);
    move_to(&mut cx, "carried-everywhere", 80., true);
    assert_eq!(would_land(&shelf), Some((3, Lands::Below)));

    release(&mut cx, "carried-everywhere", 80.);
    assert_eq!(cx.texts(), ["Row 2", "Row 3", "Row 1"]);
    let heard = shelf.read(|shelf| shelf.let_go.clone());
    let let_go = LetGo {
        row: 1,
        over: 3,
        lands: Lands::Below,
        at: at(80.),
    };
    assert_eq!(heard, [let_go], "told once");
    assert_eq!(slides_over(&cx, "row-1"), Some(SETTLES.duration_ms));
    assert_eq!(slides_over(&cx, "row-2"), Some(CHANGE.duration_ms));
    assert!(
        cx.find("carried").is_some(),
        "its ground goes as it settles"
    );
}

#[test]
fn a_row_let_go_off_what_is_seen_of_its_list_goes_back_where_it_was() {
    let beside = point(px(500.), px(80.));
    let whole = (0., 3. * TALL);
    let its_second_row_is_the_last_seen = (0., 50.);
    let its_second_row_is_the_first_seen = (40., 50.);
    let off = [
        ("beside it", beside, whole, 60.),
        ("below it", at(500.), whole, 60.),
        ("above it", at(-20.), whole, 0.),
        (
            "scrolled out below",
            at(80.),
            its_second_row_is_the_last_seen,
            20.,
        ),
        (
            "scrolled out above",
            at(20.),
            its_second_row_is_the_first_seen,
            40.,
        ),
    ];
    for (where_it_is, pointer, seen, drawn_at) in off {
        let (mut cx, shelf) = shelf();
        cx.update(&shelf, |shelf, _, cx| {
            shelf.fixed = None;
            cx.notify();
        });
        press(&mut cx, "row-2", 45.);
        move_to(&mut cx, "row-3", 48., true);
        told_the_list(&mut cx, seen);
        moves_over(&mut cx, "carried-everywhere", pointer, true);
        assert_eq!(would_land(&shelf), None, "{where_it_is}");
        let carried = aloft(&shelf).expect("it is still carried");
        assert_eq!(carried.top(), px(drawn_at), "{where_it_is}");
        releases_over(&mut cx, "carried-everywhere", pointer);
        assert!(
            shelf.read(|shelf| shelf.let_go.is_empty()),
            "{where_it_is}, it is moved nowhere"
        );
        assert_eq!(cx.texts(), ["Row 1", "Row 2", "Row 3"], "{where_it_is}");
        assert_eq!(slides_over(&cx, "row-2"), Some(SETTLES.duration_ms));
    }
}

#[test]
fn a_carried_row_ticks_once_at_each_new_place_it_would_land_and_not_where_it_stands() {
    let (mut cx, _shelf) = shelf();
    press(&mut cx, "row-1", 15.);
    move_to(&mut cx, "row-1", 20., true);
    told_the_whole_list(&mut cx);
    let mut ticks_at = |x: f32, y: f32| {
        moves_over(&mut cx, "row-1", point(px(x), px(y)), true);
        cx.host().requests::<HostHaptic>().len()
    };
    assert_eq!(ticks_at(100., 35.), 0, "above row 2 is where row 1 stands");
    assert_eq!(ticks_at(100., 50.), 1, "below row 2");
    assert_eq!(ticks_at(100., 65.), 1, "above row 3 is below row 2");
    assert_eq!(ticks_at(100., 80.), 2, "below row 3");
    assert_eq!(ticks_at(600., 80.), 2, "off the list it lands nowhere");
    assert_eq!(ticks_at(100., 80.), 3, "and back on it, somewhere again");
    assert_eq!(ticks_at(100., 15.), 3, "over its own place");
}

#[test]
fn a_row_let_go_over_its_own_place_or_out_of_the_window_goes_back() {
    let (mut cx, shelf) = shelf();
    press(&mut cx, "row-1", 10.);
    move_to(&mut cx, "row-3", 80., true);
    told_the_whole_list(&mut cx);
    move_to(&mut cx, "row-1", 12., true);
    release(&mut cx, "row-1", 12.);
    press(&mut cx, "row-1", 10.);
    move_to(&mut cx, "row-3", 80., true);
    told_the_whole_list(&mut cx);
    assert!(cx.find("row-1-left").is_some());
    move_to(&mut cx, "row-3", 80., false);
    assert!(cx.find("row-1-left").is_none());
    release(&mut cx, "row-3", 80.);
    assert!(shelf.read(|shelf| shelf.let_go.is_empty()));
    assert_eq!(cx.texts(), ["Row 1", "Row 2", "Row 3"]);
}

#[test]
fn a_row_the_view_does_not_carry_stays_put() {
    let (mut cx, shelf) = shelf();
    press(&mut cx, "row-2", 40.);
    move_to(&mut cx, "row-3", 80., true);
    assert!(shelf.read(|shelf| shelf.carrying.carried().is_none()));
}

#[test]
fn under_a_finger_a_long_press_lifts_a_row_and_a_cancelled_one_puts_it_back() {
    let mut cx = TestAppContext::new();
    let shelf = cx.open::<Shelf>();
    cx.simulate_touch(true);
    cx.run_until_parked();
    told(&mut cx, 1, 0);
    told(&mut cx, 3, 2);
    press(&mut cx, "row-1", 10.);
    move_to(&mut cx, "row-3", 80., true);
    assert!(
        shelf.read(|shelf| shelf.carrying.carried().is_none()),
        "a finger that moves at once scrolls"
    );
    cx.simulate_aux_click("shelf");
    cx.run_until_parked();
    assert_eq!(
        shelf.read(|shelf| shelf.carrying.carried().copied()),
        Some(1)
    );
    assert!(cx.find("carried-everywhere").is_none());
    cx.simulate_press_cancel("shelf");
    cx.run_until_parked();
    assert!(shelf.read(|shelf| shelf.carrying.carried().is_none()));
}

#[test]
fn of_two_rows_told_one_place_the_one_told_last_is_there() {
    let (mut cx, shelf) = shelf();
    told(&mut cx, 3, 0);
    press(&mut cx, "row-3", 10.);
    move_to(&mut cx, "row-2", 40., true);
    let carried = shelf.read(|shelf| shelf.carrying.carried().copied());
    assert_eq!(carried, Some(3), "row 1 was scrolled out of its place");
}

#[test]
fn a_list_at_rest_slides_no_row_and_hears_nothing_of_what_is_seen_of_it() {
    let (mut cx, shelf) = shelf();
    assert!(cx.find("shelves-seen").is_none());
    press(&mut cx, "row-1", 10.);
    move_to(&mut cx, "row-3", 80., true);
    told_the_whole_list(&mut cx);
    release(&mut cx, "row-3", 80.);
    cx.update(&shelf, |shelf, _, cx| {
        shelf.carrying.rest();
        cx.notify();
    });
    cx.run_until_parked();
    for row in 1..=3 {
        assert_eq!(slides_over(&cx, &format!("row-{row}")), None);
    }
    for gone in ["carried", "shelves-seen"] {
        assert!(cx.find(gone).is_none(), "{gone}");
    }
}

#[test]
fn the_space_between_rows_is_no_part_of_the_row_that_is_told() {
    let (cx, _) = shelf();
    assert_eq!(cx.style("row-1").margin.top, None);
    assert_eq!(cx.style("bounds-row-1").margin.top, Some(px(4.).into()));
}

fn key(cx: &mut TestAppContext, key: &str) {
    cx.simulate_key_down("shelf", key);
    cx.run_until_parked();
}

fn said(cx: &TestAppContext) -> Option<(u64, String)> {
    let line = cx.node("carried-said").children().first()?;
    let Some(ElementIdWire::NamedInteger(_, times)) = line.identity() else {
        panic!("a line that is told says which time it is: {line:?}");
    };
    let words = line.interactivity()?.aria.label.as_ref()?;
    Some((*times, words.to_string()))
}

fn says(times: u64, words: &str) -> Option<(u64, String)> {
    Some((times, words.to_owned()))
}

fn shelf_with_the_keys() -> (TestAppContext, Entity<Shelf>) {
    let (mut cx, shelf) = shelf();
    cx.simulate_focus("shelf");
    (cx, shelf)
}

fn carried_to_by_keys(shelf: &Entity<Shelf>) -> Option<(u64, Lands)> {
    shelf.read(|shelf| shelf.carrying.by_keys.as_ref().map(|carried| carried.onto))
}

#[test]
fn keys_carry_the_picked_row_from_place_to_place_and_let_it_go() {
    let (mut cx, shelf) = shelf_with_the_keys();
    key(&mut cx, "alt-down");
    let moving = "Moving Row 1. Below Row 2. Enter puts it there, Escape leaves it";
    assert_eq!(
        said(&cx),
        says(1, moving),
        "above row 2 is where row 1 stands"
    );
    assert_eq!(cx.style("row-1").opacity, Some(LEFT_BEHIND));
    assert_eq!(cx.texts(), ["Row 1", "Row 2", "Row 3"], "none moves yet");
    key(&mut cx, "down");
    let last = says(2, "Below Row 3");
    assert_eq!(said(&cx), last, "above row 3 is below row 2");
    key(&mut cx, "down");
    let again = says(3, "Below Row 3");
    assert_eq!(said(&cx), again, "there is no place after the last");
    key(&mut cx, "up");
    assert_eq!(said(&cx), says(4, "Above Row 3"));
    assert!(shelf.read(|shelf| shelf.let_go.is_empty()));
    key(&mut cx, "enter");
    assert_eq!(cx.texts(), ["Row 2", "Row 1", "Row 3"]);
    assert_eq!(said(&cx), says(5, "Row 1: Above Row 3"));
    let landed = shelf.read(|shelf| shelf.let_go.clone());
    let landed: Vec<_> = (landed.iter())
        .map(|landed| (landed.row, landed.over, landed.lands))
        .collect();
    assert_eq!(landed, [(1, 3, Lands::Above)], "told once");
    assert_eq!(carried_to_by_keys(&shelf), None);
}

#[test]
fn a_row_the_keys_carry_back_or_leave_stays_and_the_next_key_is_the_lists() {
    for leaves in ["up", "escape", "end"] {
        let (mut cx, shelf) = shelf_with_the_keys();
        key(&mut cx, "alt-down");
        key(&mut cx, leaves);
        assert_eq!(carried_to_by_keys(&shelf), None, "{leaves}");
        assert_eq!(said(&cx), says(2, "Row 1 stays where it was"), "{leaves}");
        assert_eq!(cx.texts(), ["Row 1", "Row 2", "Row 3"], "{leaves}");
        let picked = shelf.read(|shelf| shelf.picked);
        assert_eq!(picked, if leaves == "end" { 2 } else { 0 }, "{leaves}");
        key(&mut cx, "home");
        key(&mut cx, "down");
        assert_eq!(shelf.read(|shelf| shelf.picked), 1, "{leaves}");
    }
}

#[test]
fn keys_carry_no_row_that_is_fixed_and_none_past_the_last_place() {
    let (mut cx, shelf) = shelf_with_the_keys();
    key(&mut cx, "down");
    key(&mut cx, "alt-down");
    assert_eq!(said(&cx), None, "row 2 is not carried");
    key(&mut cx, "down");
    key(&mut cx, "alt-down");
    assert_eq!(said(&cx), says(1, "No other place for Row 3 that way"));
    assert_eq!(carried_to_by_keys(&shelf), None);
}

#[test]
fn a_press_takes_the_list_from_the_keys() {
    let (mut cx, shelf) = shelf_with_the_keys();
    key(&mut cx, "alt-down");
    press(&mut cx, "row-3", 80.);
    assert_eq!(carried_to_by_keys(&shelf), None);
    release(&mut cx, "row-3", 80.);
    assert_eq!(cx.texts(), ["Row 1", "Row 2", "Row 3"]);
}

#[test]
fn a_line_of_a_rows_menu_is_there_while_there_is_a_place_that_way() {
    let (_cx, shelf) = shelf();
    let beside = |row, way| shelf.read(|shelf| place_beside(shelf, &row, way).is_some());
    assert!(beside(1, Way::Down) & !beside(1, Way::Up));
    assert!(beside(3, Way::Up) & !beside(3, Way::Down));
    assert!(!beside(2, Way::Down), "row 2 is not carried");
}

#[test]
fn a_readers_action_moves_a_row_one_place() {
    let (mut cx, _shelf) = shelf();
    let mut asks = |row: &str, way: i32| {
        let asked = Some(ActionData::CustomAction(way));
        cx.simulate_a11y_action(row, Action::CustomAction, asked);
        cx.run_until_parked();
        (cx.texts(), said(&cx))
    };
    let (texts, heard) = asks("row-1", MOVE_DOWN);
    assert_eq!(texts, ["Row 2", "Row 1", "Row 3"]);
    assert_eq!(heard, says(1, "Row 1: Below Row 2"));
    let (texts, _) = asks("row-1", MOVE_UP);
    assert_eq!(texts, ["Row 1", "Row 2", "Row 3"]);
    let (texts, heard) = asks("row-1", MOVE_UP);
    assert_eq!(texts, ["Row 1", "Row 2", "Row 3"]);
    assert_eq!(heard, says(3, "No other place for Row 1 that way"));
    let fixed = &cx.interactivity("row-2").aria.custom_actions;
    assert!(fixed.is_empty(), "row 2 is not carried");
}

#[test]
fn a_reader_moves_a_kept_row_among_the_rows_that_stand_around_it_now() {
    let (mut cx, shelf) = shelf();
    cx.memo_checks(false);
    let kept = lowered_by(&mut cx, &shelf, |shelf| shelf.rows = vec![1, 3, 2]);
    assert!(kept.is_empty(), "{kept:?}");
    let asked = Some(ActionData::CustomAction(MOVE_DOWN));
    cx.simulate_a11y_action("row-1", Action::CustomAction, asked);
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["Row 3", "Row 1", "Row 2"]);
    assert_eq!(said(&cx), says(1, "Row 1: Below Row 3"));
}
