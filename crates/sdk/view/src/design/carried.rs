//! A row carried to another place in its list: it follows the pointer down the list on a ground of
//! its own, its place stays faint behind it, and one line shows where it would land. No other row
//! moves until it is let go. Off its list it lands nowhere. Every list whose rows are carried is here.
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use super::motion::faded;
use super::{CHANGE, stands};
use crate::motion::{Enter, Motion, Pose};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Point, Sensor, Stateful};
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
/// one or the last of those it moves with. A new place is one where the row neither stands nor would have landed already: right below a row and
/// right above the next are one. The row is still carried as `let_go` hears where it landed.
pub trait Carries: Sized + 'static {
    type Row: Clone + Eq + Hash + 'static;

    fn carrying(&self) -> &Carrying<Self::Row>;
    fn carrying_mut(&mut self) -> &mut Carrying<Self::Row>;
    fn carries(&self, row: &Self::Row) -> bool;
    fn lands(
        &self,
        row: &Self::Row,
        over: &Self::Row,
        share_down: f32,
    ) -> Option<(Self::Row, Lands)>;
    fn is_a_new_place(
        &self,
        row: &Self::Row,
        was: Option<&(Self::Row, Lands)>,
        to: &(Self::Row, Lands),
    ) -> bool;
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

/// Where a view's rows are drawn, the row being carried and the one last let go.
pub struct Carrying<Row> {
    drawn: HashMap<Row, Drawn>,
    heard: u64,
    held: Option<Carry<Row>>,
    settled: Option<Row>,
}

impl<Row> Default for Carrying<Row> {
    fn default() -> Self {
        Self {
            drawn: HashMap::new(),
            heard: 0,
            held: None,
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

    pub fn carried(&self) -> Option<&Row> {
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
        (self.held, self.settled) = (None, None);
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
        self.settled = None;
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
    ground: Hsla,
    theme: &'a Theme,
    aloft: Option<Aloft<V::Row>>,
    onto: Option<(V::Row, Lands)>,
    children: Vec<AnyElement>,
    over_them: Option<AnyElement>,
}

impl<'a, V: Carries> CarriedRows<'a, V> {
    pub fn new(view: &'a V, rows: Rc<[V::Row]>, ground: Hsla, theme: &'a Theme) -> Self {
        let aloft = view.carrying().aloft(&rows);
        let onto = landing(view, &rows);
        Self {
            view,
            rows,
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

    pub fn row(
        &mut self,
        row: &V::Row,
        cx: &mut Context<'_, V>,
        draw: impl Fn(&mut Context<'_, V>) -> Stateful<Div>,
    ) {
        let drawn = draw(cx);
        let aloft = self.aloft.take_if(|aloft| aloft.row == *row);
        let stands = match aloft {
            Some(aloft) => {
                self.over_them = Some(self.lifted(drawn, aloft.at));
                left_behind(draw(cx))
            }
            None => self.settled(row, drawn),
        };
        let line = (self.onto.as_ref())
            .filter(|(over, _)| over == row)
            .map(|(_, lands)| line(*lands, self.theme));
        let stands = stands.relative().children(line);
        self.children
            .push(heard(row.clone(), stands, cx).into_any_element());
    }

    pub fn still(self, list: Stateful<Div>) -> Stateful<Div> {
        list.child(column(self.children))
    }

    pub fn on(self, list: Stateful<Div>, touch: bool, cx: &mut Context<'_, V>) -> Stateful<Div> {
        let lifted_here =
            (self.view.carrying().carried()).is_some_and(|row| self.rows.contains(row));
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

    fn lifted(&self, mut row: Stateful<Div>, at: Bounds<Pixels>) -> AnyElement {
        row.style().margin = Default::default();
        let place = place_id(&mut row);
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

    fn settled(&self, key: &V::Row, mut row: Stateful<Div>) -> Stateful<Div> {
        let carrying = self.view.carrying();
        if let Some(slide) = carrying.slide(key) {
            let motion = &mut row.interactivity().interactions().motion;
            let moves = &mut motion.get_or_insert_default().moves;
            let moves = moves.get_or_insert_default();
            moves.timing = slide;
            moves.slides = true;
        }
        match carrying.settled.as_ref() == Some(key) {
            true => row.behind(plate(false, self.ground, self.theme)),
            false => row,
        }
    }
}

pub fn carried_within<V: Carries>(
    view: &V,
    mut scroller: Stateful<Div>,
    cx: &mut Context<'_, V>,
) -> Div {
    let id = format!("{}-seen", named(&mut scroller));
    let seen = view.carrying().carried().map(|_| {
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
    match pressed.filter(|(row, _)| view.carries(row)) {
        Some((row, drawn)) => view.carrying_mut().hold(row, drawn, at, lifted),
        None => view.carrying_mut().held = None,
    }
    if lifted && (held || view.carrying().held.is_some()) {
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
    let is_new = (onto.as_ref())
        .is_some_and(|onto| view.is_a_new_place(&held.row, held.felt.as_ref(), onto));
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

fn heard<V: Carries>(key: V::Row, mut row: Stateful<Div>, cx: &mut Context<'_, V>) -> Sensor {
    let heard = cx.listener(move |view: &mut V, at: &Bounds<Pixels>, _, _| {
        view.carrying_mut().hear(key.clone(), *at)
    });
    let between = std::mem::take(&mut row.style().margin);
    let mut place = sensor(place_id(&mut row), row).flex_none().on_bounds(heard);
    place.style().margin = between;
    place
}

fn named(row: &mut Stateful<Div>) -> String {
    let id = row.interactivity().id.as_ref();
    id.map(ToString::to_string).unwrap_or_default()
}

fn place_id(row: &mut Stateful<Div>) -> ElementId {
    ElementId::Name(format!("bounds-{}", named(row)).into())
}

fn left_behind(mut row: Stateful<Div>) -> Stateful<Div> {
    let id = format!("{}-left", named(&mut row));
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
