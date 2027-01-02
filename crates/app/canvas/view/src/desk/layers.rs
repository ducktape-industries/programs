//! The layers of the scene beside the desk's paper, the topmost first: a press chooses one, a
//! chevron opens it, and one that is dragged goes where Grida's own rules let it.
use std::collections::HashSet;
use std::ops::Range;

use grida_editor::document::{Id, Mutation, NodeKind};
use grida_editor::ui::hierarchy::{
    DropIndicator, DropTarget, INDENT, ROW_H, TreeRow, dragged_ids, flatten, resolve_drop,
};
use view::{MouseButton, ScrollStrategy, UniformListScrollHandle, uniform_list};

use super::*;

const WIDTH: view::Rems = view::design::rem(224.);
/// Where the outermost layers begin.
const EDGE: f32 = 8.;
/// How far a pressed layer is dragged before it comes along.
const SLIP: f32 = 4.;

#[derive(Default)]
pub struct Layers {
    open: HashSet<Id>,
    /// What was chosen when the list last went to it.
    went_to: Vec<Id>,
    scroll: UniformListScrollHandle,
    drag: Option<Drag>,
}

/// A layer under a pressed button, and where it would go.
struct Drag {
    id: Id,
    from: view::Point<Pixels>,
    is_carried: bool,
    to: Option<DropTarget>,
}

/// Where on a row the pointer is, as Grida tells between beside and inside.
const ZONES: [(f32, f32, f32); 3] = [(0., 0.25, 0.1), (0.25, 0.5, 0.5), (0.75, 0.25, 0.9)];

fn icon_of(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame => "frame",
        NodeKind::Group => "group",
        NodeKind::Boolean => "combine",
        NodeKind::Rectangle => "square",
        NodeKind::Ellipse => "circle",
        NodeKind::Polygon => "triangle",
        NodeKind::Star => "star",
        NodeKind::Line => "minus",
        NodeKind::Text => "type",
        NodeKind::Vector => "pen-tool",
        NodeKind::Image => "image",
        NodeKind::Other => "box",
    }
}

impl Desk {
    /// The rows of the layers that are open. What is chosen elsewhere is opened up to and gone to.
    fn rows(&mut self) -> Rc<[TreeRow]> {
        let chosen = self.editing.editor.selection().to_vec();
        let is_another = self.layers.went_to != chosen;
        if is_another {
            let document = self.editing.editor.document();
            for id in &chosen {
                let mut above = document.node_parent(id).flatten();
                while let Some(id) = above {
                    above = document.node_parent(&id).flatten();
                    self.layers.open.insert(id);
                }
            }
        }
        let rows = flatten(&self.editing.editor, &self.layers.open);
        if is_another {
            let first = rows.iter().position(|row| chosen.first() == Some(&row.id));
            if let Some(first) = first {
                let scroll = &self.layers.scroll;
                scroll.scroll_to_item(first, ScrollStrategy::Nearest);
            }
            self.layers.went_to = chosen;
        }
        rows.into()
    }

    fn chooses_layer(&mut self, id: &Id, adds: bool) {
        self.takes_typed();
        self.editing.leaves();
        let mut chosen = self.editing.editor.selection().to_vec();
        match (adds, chosen.iter().position(|other| other == id)) {
            (true, Some(at)) => {
                chosen.remove(at);
            }
            (true, None) => chosen.push(id.clone()),
            (false, _) => chosen = vec![id.clone()],
        }
        self.layers.went_to.clone_from(&chosen);
        self.editing.editor.set_selection(chosen);
        self.editing.settle();
    }

    /// Where the dragged layer would go with the pointer `down` a row of this many and so far in.
    fn carries_over(&mut self, rows: &[TreeRow], down: f32, across: f32) {
        let Some(drag) = self.layers.drag.as_mut().filter(|drag| drag.is_carried) else {
            return;
        };
        let pressed = rows.iter().position(|row| row.id == drag.id);
        let moving = pressed.map(|pressed| dragged_ids(rows, pressed));
        let bounds = grida::math2::rect::Rectangle::from_xywh(0., 0., 0., 0.);
        let to = |moving: Vec<Id>| resolve_drop(rows, &moving, [across, down * ROW_H], bounds);
        drag.to = moving.and_then(to);
    }

    fn drops_layer(&mut self, rows: &[TreeRow]) {
        let Some(drag) = self.layers.drag.take() else {
            return;
        };
        let pressed = rows.iter().position(|row| row.id == drag.id);
        let (Some(to), Some(pressed)) = (drag.to, pressed) else {
            return;
        };
        let moves = Mutation::Move {
            ids: dragged_ids(rows, pressed),
            parent: to.parent,
            index: to.index,
        };
        self.editing.does(vec![moves], "hier.move");
        self.editing.settle();
    }
}

impl Canvas {
    pub fn layers(&mut self, ladder: &design::Ladder, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let ladder = *ladder;
        let Some(desk) = &mut self.desk else {
            return div().into_any_element();
        };
        let rows = desk.rows();
        let chosen = desk.editing.editor.selection().last();
        let at = rows.iter().position(|row| Some(&row.id) == chosen);
        let at = at.unwrap_or_default();
        let scroll = desk.layers.scroll.clone();
        let is_dragged = desk.layers.drag.is_some();
        let (went, pressed, keyed) = (Rc::clone(&rows), Rc::clone(&rows), Rc::clone(&rows));
        let list = design::composite("canvas/layers", Role::Tree, say!(layers))
            .active(at, rows.len())
            .track_scroll(&scroll)
            .on_move(cx.processor(move |view: &mut Canvas, to: usize, _, cx| {
                if let Some(row) = went.get(to) {
                    view.acts(cx, |desk, _| desk.chooses_layer(&row.id, false));
                }
            }))
            .on_press(
                cx.listener(move |view: &mut Canvas, press: &design::Press, _, cx| {
                    let held = press.click.modifiers();
                    let adds = held.shift || held.platform || held.control;
                    if let Some(row) = pressed.get(press.index) {
                        view.acts(cx, |desk, _| desk.chooses_layer(&row.id, adds));
                    }
                }),
            )
            .first(
                cx.processor(move |view: &mut Canvas, event: KeyDownEvent, window, cx| {
                    view.layer_keyed(keyed.get(at), &event, window, cx)
                }),
            );
        let items = list.items();
        let drawn = Rc::clone(&rows);
        let drawn = cx.processor(move |view: &mut Canvas, seen: Range<usize>, _, cx| {
            let rows = seen.filter(|at| *at < drawn.len());
            rows.map(|at| {
                let row = view.layer(&drawn, at, &ladder, &theme, cx);
                items.item(at, row, Role::TreeItem)
            })
            .collect::<Vec<_>>()
        });
        let drawn = uniform_list("canvas/layer-rows", rows.len(), drawn);
        let drawn = drawn.track_scroll(&scroll).flex_1().min_h_0();
        let list = list.build().flex().flex_col().flex_1().min_h_0();
        let list = list.child(drawn);
        let moves = cx.listener(|view: &mut Canvas, event: &MouseMoveEvent, _, cx| {
            let drag = view
                .desk
                .as_mut()
                .and_then(|desk| desk.layers.drag.as_mut());
            let Some(drag) = drag.filter(|drag| !drag.is_carried) else {
                return;
            };
            let [x, y] = [
                event.position.x - drag.from.x,
                event.position.y - drag.from.y,
            ];
            drag.is_carried = f32::from(x).hypot(f32::from(y)) > SLIP;
            if drag.is_carried {
                cx.notify();
            }
        });
        let (over, beside) = (Rc::clone(&rows), rows);
        let drops = cx.listener(move |view: &mut Canvas, _: &MouseUpEvent, _, cx| {
            view.acts(cx, |desk, _| desk.drops_layer(&over));
        });
        let gives_up = cx.listener(move |view: &mut Canvas, _: &MouseUpEvent, _, cx| {
            view.acts(cx, |desk, _| {
                if let Some(drag) = &mut desk.layers.drag {
                    drag.to = None;
                }
                desk.drops_layer(&beside);
            });
        });
        div()
            .flex_none()
            .w(WIDTH)
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(theme.border)
            .child(title(say!(layers), &theme))
            .child(list)
            .when(is_dragged, |panel| {
                panel
                    .on_mouse_move(moves)
                    .on_mouse_up(MouseButton::Left, drops)
                    .on_mouse_up_out(MouseButton::Left, gives_up)
            })
            .into_any_element()
    }

    fn turns_layer(&mut self, id: &Id, cx: &mut Context<Self>) {
        if let Some(desk) = &mut self.desk {
            let open = &mut desk.layers.open;
            if !open.remove(id) {
                open.insert(id.clone());
            }
            cx.notify();
        }
    }

    /// Takes a key over the layers: left and right close and open the one the arrows are on, those
    /// that go from one to the next are the list's, and any other is the canvas's.
    fn layer_keyed(
        &mut self,
        row: Option<&TreeRow>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_held = event.keystroke.modifiers.modified();
        let turns = match event.keystroke.key.as_str() {
            _ if is_held => None,
            "up" | "down" | "home" | "end" | "enter" | "space" | "tab" => return false,
            "left" => Some(true),
            "right" => Some(false),
            _ => None,
        };
        match (turns, row) {
            (Some(is_open), Some(row)) => {
                let has_children = row.is_container && row.child_count > 0;
                if has_children && row.expanded == is_open {
                    self.turns_layer(&row.id, cx);
                }
            }
            (Some(_), None) => {}
            (None, _) => self.keyed(event, window, cx),
        }
        true
    }

    fn layer(
        &self,
        rows: &Rc<[TreeRow]>,
        at: usize,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = &rows[at];
        let drag = self
            .desk
            .as_ref()
            .and_then(|desk| desk.layers.drag.as_ref());
        let drag = drag.filter(|drag| drag.is_carried);
        let to = drag
            .and_then(|drag| drag.to.as_ref())
            .map(|to| to.indicator);
        let ink = match row.active {
            true => theme.foreground,
            false => theme.muted,
        };
        let glyph = design::icon(icon_of(row.kind), ladder.icon_row).text_color(theme.muted);
        let chevron = div().flex_none().w(ladder.icon_row);
        let has_children = row.is_container && row.child_count > 0;
        let chevron = match has_children {
            true => {
                let id = row.id.clone();
                let turns = cx.listener(move |view: &mut Canvas, _: &ClickEvent, _, cx| {
                    view.turns_layer(&id, cx);
                });
                let mark = design::fold_mark(row.expanded, ladder.icon_row);
                chevron
                    .id(ElementId::Name(format!("canvas/turns:{}", row.id).into()))
                    .child(mark.text_color(theme.muted))
                    .role(Role::Button)
                    .focusable()
                    .aria_label(say!(layers_in, name = row.name))
                    .aria_expanded(row.expanded)
                    .on_click(turns)
                    .consumes_click()
            }
            false => chevron.id(ElementId::Name(format!("canvas/leaf:{}", row.id).into())),
        };
        let id = row.id.clone();
        let takes = cx.listener(move |view: &mut Canvas, event: &MouseDownEvent, _, cx| {
            if let Some(desk) = &mut view.desk {
                desk.layers.drag = Some(Drag {
                    id: id.clone(),
                    from: event.position,
                    is_carried: false,
                    to: None,
                });
                cx.notify();
            }
        });
        let zones = drag.map(|_| {
            let zones = ZONES.map(|(top, tall, down)| {
                let rows = Rc::clone(rows);
                let over = cx.listener(
                    move |view: &mut Canvas, event: &MouseMoveEvent, window, cx| {
                        // The layers end where the paper begins.
                        let [before_paper, _] = view.stage.on_paper(event.position);
                        let across = before_paper + WIDTH.0 * f32::from(window.rem_size());
                        if let Some(desk) = &mut view.desk {
                            desk.carries_over(&rows, at as f32 + down, across - EDGE);
                            cx.notify();
                        }
                    },
                );
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(view::relative(top))
                    .h(view::relative(tall))
                    .on_mouse_move(over)
            });
            div().absolute().inset_0().children(zones)
        });
        let line = || {
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(2.))
                .bg(theme.highlight)
        };
        let hovered = theme.surface;
        div()
            .id(ElementId::Name(format!("canvas/layer:{}", row.id).into()))
            .aria_label(row.name.clone())
            .aria_selected(row.selected)
            .when(has_children, |shown| shown.aria_expanded(row.expanded))
            .relative()
            .w_full()
            .h(ladder.hit)
            .flex()
            .items_center()
            .gap(design::space::XXS)
            .pl(px(row.depth as f32 * INDENT + EDGE))
            .pr(design::space::SM)
            .text_type(ladder.secondary)
            .text_color(ink)
            .hover(move |style| style.bg(hovered))
            .when(row.selected, |row| row.bg(theme.highlight_soft))
            .when(to == Some(DropIndicator::Into(at)), |row| {
                row.bg(theme.accent_soft)
            })
            .child(chevron)
            .child(glyph)
            .child(div().flex_1().min_w_0().truncate().child(row.name.clone()))
            .when(to == Some(DropIndicator::Gap(at)), |row| {
                row.child(line().top_0())
            })
            .when(
                to == Some(DropIndicator::Gap(at + 1)) && at + 1 == rows.len(),
                |row| row.child(line().bottom_0()),
            )
            .children(zones)
            .on_mouse_down(MouseButton::Left, takes)
            // The layer goes with the pointer, and its words are not selected.
            .consumes_click()
    }
}

/// What a side of the desk, or a part of it, is called.
pub fn title(name: &'static str, theme: &Theme) -> Div {
    div()
        .flex_none()
        .px(design::space::MD)
        .py(design::space::SM)
        .child(design::quiet(name, theme))
}
