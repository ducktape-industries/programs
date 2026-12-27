//! A row carried to another place in its list, by the pointer or by keys: its place stays faint, one
//! line shows where it would land and no other row moves until it is let go. The pointer has it on a
//! ground of its own and lands nowhere off the list; the keys go from place to place, each said.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

use super::motion::faded;
use super::{CHANGE, Said, Told, stands};
use crate::motion::{Enter, Motion, Pose};
use crate::prelude::*;
use crate::wire::{Action, ActionData, Curve, Timing};
use crate::{Div, KeyDownEvent, Point, Sensor, Stateful, particle};
use gpui::{AnchoredPositionMode, StyleRefinement, point};

const LIFTS: Timing = Timing {
    duration_ms: 320,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.8),
        steps: None,
    },
};
const SETTLES: Timing = Timing {
    duration_ms: 360,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.9),
        steps: None,
    },
};
const LEFT_BEHIND: f32 = 0.32;
const GROUND: f32 = 0.07;
const LINE: Pixels = px(2.);

const A_CLICK_STRAYS: f32 = 2.;

/// Where a carried row would land on the row it is over: on an edge of it, or inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lands {
    Above,
    Inside,
    Below,
}

impl Lands {
    /// On a row that takes others in: its top quarter is above it, its bottom quarter below, and what
    /// is between them inside.
    pub fn on_a_holder(share_down: f32) -> Lands {
        match share_down {
            down if down < 0.25 => Lands::Above,
            down if down <= 0.75 => Lands::Inside,
            _ => Lands::Below,
        }
    }
}

pub fn lands_by(over: &str, lands: Lands) -> String {
    match lands {
        Lands::Above => says!(format!("Above {over}"), format!("{over} 위로")),
        Lands::Inside => says!(format!("Inside {over}"), format!("{over} 안으로")),
        Lands::Below => says!(format!("Below {over}"), format!("{over} 아래로")),
    }
}

/// A row let go over another: what a view is told once.
#[derive(Clone, Debug, PartialEq)]
pub struct LetGo<Row> {
    pub row: Row,
    pub over: Row,
    pub lands: Lands,
    pub at: Point<Pixels>,
}

/// A view with rows to carry: which of them, where each may land, and what a landing does. `lands`
/// is told the row under the pointer and answers the row whose edge or inside is landed on, that
/// one or the last of those it moves with. `new_place` is the place a landing is, the same for every
/// landing that leaves the row there (right below a row and right above the next are one), and none
/// where it stands already. `is_open` says that what a row holds stands under it, so that the places
/// inside it are by those. `called` is the row's name, and `in_words` where a landing puts it. The row is
/// still carried as `let_go` hears where it landed.
pub trait Carries: Sized + 'static {
    type Row: Clone + Eq + Hash + 'static;
    type Place: PartialEq;

    fn carrying(&self) -> &Carrying<Self::Row>;
    fn carrying_mut(&mut self) -> &mut Carrying<Self::Row>;
    fn carries(&self, row: &Self::Row) -> bool;
    fn carried_of(&self, rows: &[Self::Row]) -> HashSet<Self::Row> {
        rows.iter()
            .filter(|row| self.carries(row))
            .cloned()
            .collect()
    }
    fn lands(
        &self,
        row: &Self::Row,
        over: &Self::Row,
        share_down: f32,
    ) -> Option<(Self::Row, Lands)>;
    fn new_place(&self, row: &Self::Row, to: &(Self::Row, Lands)) -> Option<Self::Place>;
    fn is_open(&self, _: &Self::Row) -> bool {
        false
    }
    fn called(&self, row: &Self::Row) -> String;
    fn in_words(&self, _: &Self::Row, (over, lands): &(Self::Row, Lands)) -> String {
        lands_by(&self.called(over), *lands)
    }
    fn let_go(
        &mut self,
        carried: LetGo<Self::Row>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    );
}

struct Drawn {
    at: Bounds<Pixels>,
    heard: u64,
}

struct Carry<Row> {
    row: Row,
    pressed: Point<Pixels>,
    down_the_row: Pixels,
    pointer: Point<Pixels>,
    lifted: bool,
    list: Option<Bounds<Pixels>>,
    seen: Option<Bounds<Pixels>>,
    felt: Option<(Row, Lands)>,
}

impl<Row> Carry<Row> {
    fn is_over_its_list(&self) -> bool {
        [self.list, self.seen]
            .iter()
            .all(|at| at.is_some_and(|at| at.contains(&self.pointer)))
    }
}

struct CarriedByKeys<Row> {
    row: Row,
    onto: (Row, Lands),
}

/// Where a view's rows are drawn, the row being carried and the one last let go.
pub struct Carrying<Row> {
    drawn: HashMap<Row, Drawn>,
    lists: RefCell<HashMap<Row, Rc<[Row]>>>,
    heard: u64,
    held: Option<Carry<Row>>,
    by_keys: Option<CarriedByKeys<Row>>,
    said: Option<Said>,
    said_so_far: u64,
    told: Told,
    settled: Option<Row>,
}

impl<Row> Default for Carrying<Row> {
    fn default() -> Self {
        Self {
            drawn: HashMap::new(),
            lists: RefCell::default(),
            heard: 0,
            held: None,
            by_keys: None,
            said: None,
            said_so_far: 0,
            told: Told::default(),
            settled: None,
        }
    }
}

struct Aloft<Row> {
    row: Row,
    at: Bounds<Pixels>,
}

impl<Row: Clone + Eq + Hash> Carrying<Row> {
    pub fn drawn(&self, row: &Row) -> Option<Bounds<Pixels>> {
        self.drawn.get(row).map(|drawn| drawn.at)
    }

    /// A list's rows as they are drawn now. A row is kept from an earlier drawing, so what it does
    /// with the rows around it reads them here as it is asked, and `CarriedRows` says them itself.
    pub fn stands_in(&self, rows: &Rc<[Row]>) {
        let mut lists = self.lists.borrow_mut();
        let stood = rows.iter().find_map(|row| lists.get(row)).cloned();
        if stood.as_ref() == Some(rows) {
            return;
        }
        if let Some(stood) = stood {
            lists.retain(|_, list| !Rc::ptr_eq(list, &stood));
        }
        lists.extend(rows.iter().map(|row| (row.clone(), rows.clone())));
    }

    fn list_of(&self, row: &Row) -> Rc<[Row]> {
        let lists = self.lists.borrow();
        lists.get(row).cloned().unwrap_or_default()
    }

    pub fn carried(&self) -> Option<&Row> {
        let by_keys = self.by_keys.as_ref().map(|carried| &carried.row);
        by_keys.or_else(|| self.under_the_pointer())
    }

    pub fn carried_onto(&self) -> Option<&Row> {
        self.by_keys.as_ref().map(|carried| &carried.onto.0)
    }

    fn under_the_pointer(&self) -> Option<&Row> {
        let held = self.held.as_ref().filter(|held| held.lifted)?;
        Some(&held.row)
    }

    pub fn put_back(&mut self) -> bool {
        match self.held.take() {
            Some(held) if held.lifted => {
                self.settled = Some(held.row);
                true
            }
            _ => false,
        }
    }

    pub fn rest(&mut self) {
        (self.held, self.by_keys, self.settled) = (None, None, None);
    }

    fn say(&mut self, words: String) {
        self.said_so_far += 1;
        self.said = Some(Said::polite(words).numbered(self.said_so_far));
    }

    fn hear(&mut self, row: Row, at: Bounds<Pixels>) {
        self.heard += 1;
        let heard = self.heard;
        self.drawn.insert(row, Drawn { at, heard });
    }

    fn pressed(&self, rows: &[Row], at: Point<Pixels>) -> Option<(Row, Bounds<Pixels>)> {
        (rows.iter())
            .filter_map(|row| Some((row, self.drawn.get(row)?)))
            .filter(|(_, drawn)| drawn.at.contains(&at))
            .max_by_key(|(_, drawn)| drawn.heard)
            .map(|(row, drawn)| (row.clone(), drawn.at))
    }

    fn over(&self, rows: &[Row], y: Pixels) -> Option<(Row, f32)> {
        let away = |at: Bounds<Pixels>| {
            let above = f32::from(at.origin.y - y);
            let below = f32::from(y - at.origin.y - at.size.height);
            above.max(below).max(0.)
        };
        let (row, at) = (rows.iter())
            .filter_map(|row| Some((row, self.drawn.get(row)?)))
            .min_by(|(_, a), (_, b)| {
                let nearer = away(a.at).total_cmp(&away(b.at));
                nearer.then(b.heard.cmp(&a.heard))
            })
            .map(|(row, drawn)| (row.clone(), drawn.at))?;
        let down = f32::from(y - at.origin.y) / f32::from(at.size.height);
        Some((row, down.clamp(0., 1.)))
    }

    fn hold(&mut self, row: Row, drawn: Bounds<Pixels>, at: Point<Pixels>, lifted: bool) {
        (self.settled, self.by_keys, self.said) = (None, None, None);
        self.held = Some(Carry {
            row,
            pressed: at,
            down_the_row: at.y - drawn.origin.y,
            pointer: at,
            lifted,
            list: None,
            seen: None,
            felt: None,
        });
    }

    fn aloft(&self, rows: &[Row]) -> Option<Aloft<Row>> {
        let held = self.held.as_ref().filter(|held| held.lifted)?;
        let (place, list, seen) = (self.drawn(&held.row)?, held.list?, held.seen?);
        if !rows.contains(&held.row) {
            return None;
        }
        let highest = list.top().max(seen.top());
        let lowest = (list.bottom().min(seen.bottom()) - place.size.height).max(highest);
        let top = (held.pointer.y - held.down_the_row)
            .max(highest)
            .min(lowest);
        let at = point(place.origin.x - list.origin.x, top - list.origin.y);
        Some(Aloft {
            row: held.row.clone(),
            at: Bounds::new(at, place.size),
        })
    }

    fn slide(&self, row: &Row) -> Option<Timing> {
        match &self.settled {
            Some(settled) if settled == row => Some(SETTLES),
            Some(_) => Some(CHANGE),
            None => self.carried().map(|_| CHANGE),
        }
    }
}

fn landing<V: Carries>(view: &V, rows: &[V::Row]) -> Option<(V::Row, Lands)> {
    let carrying = view.carrying();
    let held = carrying.held.as_ref().filter(|held| held.lifted)?;
    if !held.is_over_its_list() | !rows.contains(&held.row) {
        return None;
    }
    let (over, down) =
        (carrying.over(rows, held.pointer.y)).filter(|(over, _)| *over != held.row)?;
    view.lands(&held.row, &over, down)
}

/// A list's rows as they are drawn: each heard where it stands, the one carried drawn over them.
pub struct CarriedRows<'a, V: Carries> {
    view: &'a V,
    rows: Rc<[V::Row]>,
    movable: HashSet<V::Row>,
    ground: Hsla,
    theme: &'a Theme,
    aloft: Option<Aloft<V::Row>>,
    onto: Option<(V::Row, Lands)>,
    children: Vec<AnyElement>,
    over_them: Option<AnyElement>,
}

impl<'a, V: Carries> CarriedRows<'a, V> {
    pub fn new(view: &'a V, rows: Rc<[V::Row]>, ground: Hsla, theme: &'a Theme) -> Self {
        view.carrying().stands_in(&rows);
        let aloft = view.carrying().aloft(&rows);
        let by_keys = (view.carrying().by_keys.as_ref()).map(|carried| carried.onto.clone());
        let onto = by_keys.or_else(|| landing(view, &rows));
        let movable = view.carried_of(&rows);
        Self {
            view,
            rows,
            movable,
            ground,
            theme,
            aloft,
            onto,
            children: Vec::new(),
            over_them: None,
        }
    }

    pub fn child(&mut self, child: impl IntoElement) {
        self.children.push(child.into_any_element());
    }

    pub fn row<S: PartialEq + 'static>(
        &mut self,
        row: &V::Row,
        id: &str,
        shows: S,
        cx: &mut Context<'_, V>,
        draw: impl Fn(&V, &S, &mut Context<'_, V>) -> Stateful<Div> + 'static,
    ) {
        let shows = Rc::new(shows);
        if let Some(aloft) = self.aloft.take_if(|aloft| aloft.row == *row) {
            let lifted = draw(self.view, &shows, cx);
            self.over_them = Some(self.lifted(place_id(id), lifted, aloft.at));
            let left = format!("{id}-left");
            let place = place_id(&left);
            let stays = left_behind(left, draw(self.view, &shows, cx)).relative();
            self.children
                .push(heard(row.clone(), place, stays, cx).into_any_element());
            return;
        }
        let carrying = self.view.carrying();
        let by_keys = carrying.by_keys.as_ref();
        let stands = Stands {
            is_movable: self.movable.contains(row),
            is_carried_by_keys: by_keys.is_some_and(|by_keys| by_keys.row == *row),
            slides: carrying.slide(row),
            was_let_go: carrying.settled.as_ref() == Some(row),
            lands: (self.onto.as_ref())
                .filter(|(over, _)| over == row)
                .map(|(_, lands)| *lands),
        };
        let (key, place) = (row.clone(), place_id(id));
        let (ground, theme) = (self.ground, *self.theme);
        let kept = cx.memo(
            place.clone(),
            (shows.clone(), stands.clone()),
            move |view, _, cx| {
                let drawn = stands.dressing(draw(view, &shows, cx), ground, &theme);
                let drawn = match stands.is_movable {
                    true => moves_by_action(key.clone(), drawn, cx),
                    false => drawn,
                };
                heard(key.clone(), place.clone(), drawn, cx)
            },
        );
        self.children.push(kept.into_any_element());
    }

    pub fn still(self, list: Stateful<Div>) -> Stateful<Div> {
        list.child(column(self.children))
    }

    pub fn on(self, list: Stateful<Div>, touch: bool, cx: &mut Context<'_, V>) -> Stateful<Div> {
        let lifted_here =
            (self.view.carrying().under_the_pointer()).is_some_and(|row| self.rows.contains(row));
        let place = lifted_here.then(|| {
            let placed = cx.listener(|view: &mut V, at: &Bounds<Pixels>, _, cx| {
                let held = view.carrying_mut().held.as_mut();
                if let Some(held) = held.filter(|held| held.list != Some(*at)) {
                    held.list = Some(*at);
                    cx.notify();
                }
            });
            sensor("carried-over", div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(placed)
        });
        let hears_everywhere = (lifted_here & !touch).then(|| everywhere(self.rows.clone(), cx));
        let body = column(self.children)
            .children(place)
            .children(self.over_them)
            .children(hears_everywhere);
        let list = list
            .child(body)
            .on_mouse_move(moves(self.rows.clone(), cx))
            .on_mouse_up(MouseButton::Left, lets_go(self.rows.clone(), cx));
        let rows = self.rows;
        match touch {
            true => {
                let lifts = cx.listener(move |view: &mut V, press: &ClickEvent, _, cx| {
                    takes_up(view, &rows, press.position(), true, cx)
                });
                let cancelled = cx.listener(|view: &mut V, _: &(), _, cx| puts_back(view, cx));
                list.on_aux_click(lifts).on_press_cancel(cancelled)
            }
            false => {
                let holds = cx.listener(move |view: &mut V, press: &MouseDownEvent, _, cx| {
                    takes_up(view, &rows, press.position, false, cx)
                });
                list.on_mouse_down(MouseButton::Left, holds)
            }
        }
    }

    fn lifted(&self, place: ElementId, mut row: Stateful<Div>, at: Bounds<Pixels>) -> AnyElement {
        row.style().margin = Default::default();
        let row = row
            .motion(stands())
            .relative()
            .behind(plate(true, self.ground, self.theme));
        div()
            .absolute()
            .left(at.origin.x)
            .top(at.origin.y)
            .w(at.size.width)
            .child(sensor(place, row))
            .into_any_element()
    }
}

#[derive(Clone, PartialEq)]
struct Stands {
    is_movable: bool,
    is_carried_by_keys: bool,
    slides: Option<Timing>,
    was_let_go: bool,
    lands: Option<Lands>,
}

impl Stands {
    fn dressing(&self, mut row: Stateful<Div>, ground: Hsla, theme: &Theme) -> Stateful<Div> {
        if let Some(slides) = &self.slides {
            let motion = &mut row.interactivity().interactions().motion;
            let moves = &mut motion.get_or_insert_default().moves;
            let moves = moves.get_or_insert_default();
            moves.timing = slides.clone();
            moves.slides = true;
        }
        let row = row.when(self.is_carried_by_keys, |row| row.opacity(LEFT_BEHIND));
        let row = match self.was_let_go {
            true => row.behind(plate(false, ground, theme)),
            false => row,
        };
        row.relative()
            .children(self.lands.map(|lands| line(lands, theme)))
    }
}

pub fn carried_within<V: Carries>(
    view: &V,
    mut scroller: Stateful<Div>,
    cx: &mut Context<'_, V>,
) -> Div {
    let id = format!("{}-seen", named(&mut scroller));
    let seen = view.carrying().under_the_pointer().map(|_| {
        let placed = cx.listener(|view: &mut V, at: &Bounds<Pixels>, _, cx| {
            let held = view.carrying_mut().held.as_mut();
            if let Some(held) = held.filter(|held| at.contains(&held.pressed)) {
                held.seen = Some(*at);
                cx.notify();
            }
        });
        sensor(ElementId::Name(id.into()), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    });
    div()
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .child(scroller)
        .children(seen)
}

fn column(rows: Vec<AnyElement>) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .children(rows)
}

fn takes_up<V: Carries>(
    view: &mut V,
    rows: &[V::Row],
    at: Point<Pixels>,
    lifted: bool,
    cx: &mut Context<'_, V>,
) {
    let pressed = view.carrying().pressed(rows, at);
    let held = view.carrying().held.is_some();
    let taken_from_the_keys = view.carrying_mut().by_keys.take().is_some();
    match pressed.filter(|(row, _)| view.carries(row)) {
        Some((row, drawn)) => view.carrying_mut().hold(row, drawn, at, lifted),
        None => view.carrying_mut().held = None,
    }
    let is_drawn_anew = lifted && (held || view.carrying().held.is_some());
    if taken_from_the_keys | is_drawn_anew {
        cx.notify();
    }
}

fn moves<V: Carries>(
    rows: Rc<[V::Row]>,
    cx: &mut Context<'_, V>,
) -> impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static + use<V> {
    cx.listener(
        move |view: &mut V, moved: &MouseMoveEvent, _, cx| match moved.pressed_button {
            Some(MouseButton::Left) => carried_to(view, &rows, moved.position, cx),
            _ => puts_back(view, cx),
        },
    )
}

fn carried_to<V: Carries>(
    view: &mut V,
    rows: &[V::Row],
    at: Point<Pixels>,
    cx: &mut Context<'_, V>,
) {
    let carrying = view.carrying();
    let Some(held) = carrying.held.as_ref() else {
        return;
    };
    let moved = f32::from(at.x - held.pressed.x).hypot(f32::from(at.y - held.pressed.y));
    let lifted = held.lifted | (moved > A_CLICK_STRAYS);
    if !lifted | !rows.contains(&held.row) {
        return;
    }
    if let Some(held) = view.carrying_mut().held.as_mut() {
        (held.pointer, held.lifted) = (at, true);
    }
    ticks(view, rows, cx);
    cx.notify();
}

fn ticks<V: Carries>(view: &mut V, rows: &[V::Row], cx: &mut Context<'_, V>) {
    let onto = landing(view, rows);
    let Some(held) = view.carrying().held.as_ref() else {
        return;
    };
    if held.felt == onto {
        return;
    }
    let place = |to: Option<&(V::Row, Lands)>| to.and_then(|to| view.new_place(&held.row, to));
    let to = place(onto.as_ref());
    let is_new = to.is_some() && to != place(held.felt.as_ref());
    if is_new {
        cx.haptic(Haptic::Tick);
    }
    if let Some(held) = view.carrying_mut().held.as_mut() {
        held.felt = onto;
    }
}

fn lets_go<V: Carries>(
    rows: Rc<[V::Row]>,
    cx: &mut Context<'_, V>,
) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static + use<V> {
    cx.listener(move |view: &mut V, up: &MouseUpEvent, window, cx| {
        let held = view.carrying_mut().held.as_mut();
        let Some(held) = held.filter(|held| held.lifted) else {
            view.carrying_mut().held = None;
            return;
        };
        held.pointer = up.position;
        let row = held.row.clone();
        let landed = landing(view, &rows).map(|(over, lands)| LetGo {
            row: row.clone(),
            over,
            lands,
            at: up.position,
        });
        if let Some(landed) = landed {
            view.let_go(landed, window, cx);
        }
        let carrying = view.carrying_mut();
        (carrying.held, carrying.settled) = (None, Some(row));
        cx.notify();
    })
}

fn puts_back<V: Carries>(view: &mut V, cx: &mut Context<'_, V>) {
    if view.carrying_mut().put_back() {
        cx.notify();
    }
}

/// Which way a row goes past what stands next to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
}

/// No place is left that way.
struct NoFurther;

fn next_place<V: Carries>(
    view: &V,
    rows: &[V::Row],
    row: &V::Row,
    from: Option<&(V::Row, Lands)>,
    way: Way,
    goes_into_the_shut: bool,
) -> Result<Option<(V::Row, Lands)>, NoFurther> {
    let mut stops: Vec<Option<(&V::Row, Lands)>> = Vec::new();
    for over in rows {
        if over == row {
            stops.push(None);
            continue;
        }
        stops.push(Some((over, Lands::Above)));
        if goes_into_the_shut & !view.is_open(over) {
            stops.push(Some((over, Lands::Inside)));
        }
        stops.push(Some((over, Lands::Below)));
    }
    let home = stops.iter().position(Option::is_none).ok_or(NoFurther)?;
    let at = from
        .and_then(|(over, lands)| (stops.iter()).position(|stop| *stop == Some((over, *lands))));
    let at = at.unwrap_or(home);
    let was = from.and_then(|from| view.new_place(row, from));
    let on_the_way: Vec<_> = match way {
        Way::Up => stops[..at].iter().rev().collect(),
        Way::Down => stops[at + 1..].iter().collect(),
    };
    for stop in on_the_way {
        let Some((over, lands)) = stop else {
            return Ok(None);
        };
        let share_down = match lands {
            Lands::Above => 0.,
            Lands::Inside => 0.5,
            Lands::Below => 1.,
        };
        let Some(to) = view.lands(row, over, share_down) else {
            continue;
        };
        let place = view.new_place(row, &to);
        let is_another = place.is_some() & (place != was);
        if is_another {
            return Ok(Some(to));
        }
    }
    Err(NoFurther)
}

fn stays<V: Carries>(view: &V, row: &V::Row) -> String {
    let row = view.called(row);
    says!(
        format!("{row} stays where it was"),
        format!("{} 원래 자리에 있습니다", particle::topic(&row))
    )
}

fn no_other<V: Carries>(view: &V, row: &V::Row) -> String {
    let row = view.called(row);
    says!(
        format!("No other place for {row} that way"),
        format!(
            "그쪽에는 {} 놓을 다른 자리가 없습니다",
            particle::object(&row)
        )
    )
}

pub fn carried_by_keys<V: Carries>(
    view: &mut V,
    rows: &[V::Row],
    row: Option<&V::Row>,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<'_, V>,
) -> bool {
    let modifiers = event.keystroke.modifiers;
    let others = modifiers.control | modifiers.shift | modifiers.platform | modifiers.function;
    let (is_plain, is_alt) = (!modifiers.modified(), modifiers.alt & !others);
    let way = match event.keystroke.key.as_str() {
        "up" => Some(Way::Up),
        "down" => Some(Way::Down),
        _ => None,
    };
    let lets_go = is_plain & matches!(event.keystroke.key.as_str(), "enter" | "space");
    let Some(carried) = view.carrying_mut().by_keys.take() else {
        let taken = row.filter(|row| is_alt & view.carries(row)).cloned();
        let Some((way, row)) = way.zip(taken) else {
            return false;
        };
        let onto = next_place(view, rows, &row, None, way, true);
        let said = match &onto {
            Ok(Some(to)) => {
                let (called, onto) = (view.called(&row), view.in_words(&row, to));
                says!(
                    format!("Moving {called}. {onto}. Enter puts it there, Escape leaves it"),
                    format!(
                        "{called} 옮기는 중. {onto}. Enter로 이 위치에 놓고, Escape로 이동을 취소합니다"
                    )
                )
            }
            Ok(None) | Err(NoFurther) => no_other(view, &row),
        };
        let carrying = view.carrying_mut();
        (carrying.held, carrying.settled) = (None, None);
        carrying.by_keys = onto.ok().flatten().map(|onto| CarriedByKeys { row, onto });
        carrying.say(said);
        cx.notify();
        return true;
    };
    cx.notify();
    let CarriedByKeys { row, onto } = carried;
    if let Some(way) = way.filter(|_| is_plain | is_alt) {
        let next = next_place(view, rows, &row, Some(&onto), way, true);
        let onto = match next {
            Ok(None) => {
                let said = stays(view, &row);
                view.carrying_mut().say(said);
                return true;
            }
            Ok(Some(next)) => next,
            Err(NoFurther) => onto,
        };
        let said = view.in_words(&row, &onto);
        let carrying = view.carrying_mut();
        carrying.say(said);
        carrying.by_keys = Some(CarriedByKeys { row, onto });
        return true;
    }
    if lets_go {
        view.carrying_mut().by_keys = Some(CarriedByKeys {
            row: row.clone(),
            onto: onto.clone(),
        });
        lets_go_onto(view, row, onto, window, cx);
        return true;
    }
    let said = stays(view, &row);
    view.carrying_mut().say(said);
    event.keystroke.key == "escape"
}

fn lets_go_onto<V: Carries>(
    view: &mut V,
    row: V::Row,
    onto: (V::Row, Lands),
    window: &mut Window,
    cx: &mut Context<'_, V>,
) {
    let said = format!("{}: {}", view.called(&row), view.in_words(&row, &onto));
    let (over, lands) = onto;
    let at = (view.carrying().drawn(&over)).map_or_else(Point::default, |at| at.bottom_left());
    let landed = LetGo {
        row: row.clone(),
        over,
        lands,
        at,
    };
    view.let_go(landed, window, cx);
    let carrying = view.carrying_mut();
    (carrying.by_keys, carrying.settled) = (None, Some(row));
    carrying.say(said);
    cx.notify();
}

/// The place next to a row that way, for the two lines of its menu that move it: past a row that
/// holds others and stands shut, since what goes in there goes out of sight.
pub fn place_beside<V: Carries>(view: &V, row: &V::Row, way: Way) -> Option<(V::Row, Lands)> {
    let rows = view.carrying().list_of(row);
    let is_carried = view.carries(row);
    let beside = is_carried.then(|| next_place(view, &rows, row, None, way, false).ok());
    beside.flatten().flatten()
}

/// Moves a row to its [`place_beside`], as a line of its menu does, and says where it went.
pub fn moves_beside<V: Carries>(
    view: &mut V,
    row: V::Row,
    way: Way,
    window: &mut Window,
    cx: &mut Context<'_, V>,
) {
    if let Some(onto) = place_beside(view, &row, way) {
        lets_go_onto(view, row, onto, window, cx);
    }
}

const MOVE_UP: i32 = 1;
const MOVE_DOWN: i32 = 2;

pub fn moves_by_action<V: Carries>(
    row: V::Row,
    drawn: Stateful<Div>,
    cx: &mut Context<'_, V>,
) -> Stateful<Div> {
    let steps = cx.listener(move |view: &mut V, way: &Way, window, cx| {
        let rows = view.carrying().list_of(&row);
        match next_place(view, &rows, &row, None, *way, true) {
            Ok(Some(onto)) => lets_go_onto(view, row.clone(), onto, window, cx),
            Ok(None) | Err(NoFurther) => {
                let said = no_other(view, &row);
                view.carrying_mut().say(said);
                cx.notify();
            }
        }
    });
    drawn
        .custom_action(MOVE_UP, says!("Move up", "위로 옮기기"))
        .custom_action(MOVE_DOWN, says!("Move down", "아래로 옮기기"))
        .on_a11y_action(
            Action::CustomAction,
            move |asked: Option<&ActionData>, window: &mut Window, app: &mut App| match asked {
                Some(ActionData::CustomAction(MOVE_UP)) => steps(&Way::Up, window, app),
                Some(ActionData::CustomAction(MOVE_DOWN)) => steps(&Way::Down, window, app),
                _ => {}
            },
        )
}

pub fn carried_said<V: Carries>(view: &V, cx: &App) -> Stateful<Div> {
    let carrying = view.carrying();
    carrying
        .told
        .tells("carried-said", carrying.said.clone(), cx)
}

fn everywhere<V: Carries>(
    rows: Rc<[V::Row]>,
    cx: &mut Context<'_, V>,
) -> impl IntoElement + use<V> {
    let view = cx.measure(|size| size);
    let over = div()
        .id("carried-everywhere")
        .w(view.width)
        .h(view.height)
        .cursor_grabbing()
        .block_mouse_except_scroll()
        .on_mouse_move(moves(rows.clone(), cx))
        .on_mouse_up(MouseButton::Left, lets_go(rows.clone(), cx))
        .on_mouse_up_out(MouseButton::Left, lets_go(rows, cx));
    let whole = anchored()
        .position(point(px(0.), px(0.)))
        .position_mode(AnchoredPositionMode::Window)
        .child(over);
    deferred(whole)
}

fn heard<V: Carries>(
    key: V::Row,
    place: ElementId,
    mut row: Stateful<Div>,
    cx: &mut Context<'_, V>,
) -> Sensor {
    let heard = cx.listener(move |view: &mut V, at: &Bounds<Pixels>, _, _| {
        view.carrying_mut().hear(key.clone(), *at)
    });
    let between = std::mem::take(&mut row.style().margin);
    let mut place = sensor(place, row).flex_none().on_bounds(heard);
    place.style().margin = between;
    place
}

fn named(row: &mut Stateful<Div>) -> String {
    let id = row.interactivity().id.as_ref();
    id.map(ToString::to_string).unwrap_or_default()
}

fn place_id(id: &str) -> ElementId {
    ElementId::Name(format!("bounds-{id}").into())
}

fn left_behind(id: String, mut row: Stateful<Div>) -> Stateful<Div> {
    row.interactivity().interactions = None;
    let whole = Pose {
        style: Some(StyleRefinement {
            opacity: Some(1.),
            ..Default::default()
        }),
        ..Default::default()
    };
    let fades = Motion {
        enter: Some(Enter {
            pose: whole,
            timing: LIFTS,
            ..Default::default()
        }),
        ..Default::default()
    };
    let Stateful { element } = row;
    (element.id(ElementId::Name(id.into())))
        .opacity(LEFT_BEHIND)
        .motion(fades)
}

fn plate(lifted: bool, ground: Hsla, theme: &Theme) -> Stateful<Div> {
    let (opacity, timing) = match lifted {
        true => (1., LIFTS),
        false => (0., SETTLES),
    };
    let motion = Motion {
        enter: Some(Enter {
            pose: faded(0.),
            timing: timing.clone(),
            ..Default::default()
        }),
        change: Some(timing),
        ..Default::default()
    };
    div()
        .id("carried")
        .absolute()
        .inset_0()
        .bg(ground.blend(theme.foreground.opacity(GROUND)))
        .border_1()
        .border_color(theme.border_strong)
        .opacity(opacity)
        .motion(motion)
}

fn line(lands: Lands, theme: &Theme) -> Div {
    let edge = || {
        div()
            .absolute()
            .left_0()
            .right_0()
            .h(LINE)
            .rounded(px(1.))
            .bg(theme.accent)
    };
    match lands {
        Lands::Above => edge().top_0(),
        Lands::Below => edge().bottom_0(),
        Lands::Inside => div()
            .absolute()
            .inset_0()
            .border_2()
            .border_color(theme.accent),
    }
}

#[cfg(test)]
#[path = "carried_tests.rs"]
mod tests;
