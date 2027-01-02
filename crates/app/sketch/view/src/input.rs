//! Input ownership starts at the drawing, never its paper-coloured surroundings.
use crate::{gesture, scene::between, *};
use design::{spacing, width};
use view::wire::gpui::KeyboardButton;
use view::{CursorStyle, Div, Stateful};

pub fn styled(field: Field) -> bool {
    matches!(
        field,
        Field::Color
            | Field::Fill
            | Field::Shade
            | Field::Dash
            | Field::Weight
            | Field::Size
            | Field::Font
    )
}

impl Editor {
    pub fn default_size(&self) -> [u32; 2] {
        [width::COLUMN as u32, width::NUMBER as u32]
    }
    pub fn choose(&mut self, id: u64, add: bool) {
        let group = self.paper.scene.group(id);
        if add {
            self.selected = self
                .selected
                .symmetric_difference(&group)
                .copied()
                .collect();
        } else if !self.selected.contains(&id) {
            self.selected = group;
        }
    }
    pub fn select_tool(&mut self, tool: Tool) {
        self.hand.tool = tool;
        self.hand.join = None;
        self.hand.gesture = None;
        self.panel = Panel::None;
        if tool != Tool::Select {
            self.selected.clear();
        }
    }
    pub fn cursor(&self) -> CursorStyle {
        match self.hand.gesture.as_ref().map(|g| &g.drag) {
            Some(Drag::Pan(_)) => return CursorStyle::ClosedHand,
            Some(Drag::Resize(..)) => return CursorStyle::ResizeUpLeftDownRight,
            Some(Drag::Rotate(..)) => return CursorStyle::PointingHand,
            Some(Drag::Next(_)) => return CursorStyle::Crosshair,
            _ => {}
        }
        match self.hand.tool {
            _ if self.hand.space => CursorStyle::OpenHand,
            _ if self.hand.dot.is_some() => CursorStyle::PointingHand,
            Tool::Hand => CursorStyle::OpenHand,
            Tool::Draw(_) | Tool::Erase => CursorStyle::Crosshair,
            Tool::Select => self.hand.grip.unwrap_or(CursorStyle::Arrow),
        }
    }
    fn aim(&mut self, local: [f32; 2]) -> bool {
        let p = self.lens.camera.paper(local);
        let r = self.lens.tolerance();
        let selecting = self.hand.tool == Tool::Select && !self.hand.space;
        let scene = &self.paper.scene;
        let hover = selecting.then(|| scene.hit(p, r)).flatten();
        let grip = selecting
            .then(|| gesture::handle(scene, &self.selected, p, r))
            .flatten()
            .map(|drag| match drag {
                Drag::Rotate(..) => CursorStyle::PointingHand,
                Drag::Reconnect(..) => CursorStyle::Crosshair,
                _ => CursorStyle::ResizeUpLeftDownRight,
            });
        let hand = &self.hand;
        let was = (hand.hover, hand.grip, hand.near, hand.dot);
        self.hand.near = selecting.then(|| self.nearest(p)).flatten();
        self.hand.dot = self.dot_at(local).filter(|_| grip.is_none());
        self.hand.hover = hover.filter(|_| self.hand.dot.is_none());
        self.hand.grip = grip;
        let hand = &self.hand;
        was != (hand.hover, hand.grip, hand.near, hand.dot)
    }
    pub fn cancel(&mut self) {
        if let Some(Gesture {
            drag: Drag::Pan(camera),
            ..
        }) = self.hand.gesture.take()
        {
            self.lens.camera = camera;
        }
        self.hand.join = None;
        self.hand.space = false;
        self.hand.leaves();
    }
    fn motion(&mut self, local: [f32; 2]) {
        let r = self.lens.tolerance();
        let Some(g) = &self.hand.gesture else {
            return;
        };
        let p = self.goes_to(g, self.lens.camera.paper(local));
        let Some(g) = &mut self.hand.gesture else {
            return;
        };
        if let Drag::Pan(initial) = g.drag {
            let start = initial.screen(g.start);
            self.lens.camera.pan = std::array::from_fn(|i| initial.pan[i] + local[i] - start[i]);
        } else {
            g.motion(p, &self.paper.scene, r);
        }
    }
}
impl Sketches {
    pub fn start(&mut self, local: [f32; 2], extend: bool, double: bool, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        self.is_worked_on = true;
        let has_made = std::mem::take(&mut self.editor.hand.has_made);
        if has_made & double {
            return self.types_again(cx);
        }
        let e = &mut self.editor;
        let p = e.lens.camera.paper(local);
        let dot = e.dot_at(local);
        self.finish_text(cx);
        let e = &mut self.editor;
        if !matches!(e.panel, Panel::None | Panel::Ask) {
            e.panel = Panel::None;
        }
        e.hand.leaves();
        let r = e.lens.tolerance();
        let add = e.hand.multi || extend;
        let tool = if e.hand.space {
            Tool::Hand
        } else {
            e.hand.tool
        };
        if tool == Tool::Select {
            e.hand.near = e.nearest(p);
        }
        let hit = e.paper.scene.hit(p, r);
        let typing = double && tool == Tool::Select;
        if typing {
            self.label(hit.map(Label::Object).unwrap_or(Label::New(p)), cx);
            return;
        }
        let drag = match tool {
            Tool::Hand => Drag::Pan(e.lens.camera),
            Tool::Erase => Drag::Erase(hit.into_iter().collect()),
            Tool::Draw(Kind::Stroke) => Drag::Ink(vec![p]),
            Tool::Draw(kind) if kind.connector() => {
                if let Some(mut g) = e.hand.join.take() {
                    g.at = p;
                    e.hand.gesture = Some(g);
                    cx.notify();
                    return;
                }
                Drag::Join(kind, e.paper.scene.end_at(p, p))
            }
            Tool::Draw(kind) => Drag::Box(kind),
            Tool::Select => {
                if let Some(handle) = gesture::handle(&e.paper.scene, &e.selected, p, r) {
                    handle
                } else if let Some(dot) = dot {
                    Drag::Next(dot)
                } else if let Some(id) = hit {
                    e.choose(id, add);
                    Drag::Move(e.selected.clone())
                } else {
                    if !add {
                        e.selected.clear();
                    }
                    Drag::Marquee(e.selected.clone())
                }
            }
        };
        e.hand.gesture = Some(Gesture {
            drag,
            since: e.number(),
            start: p,
            at: p,
        });
        cx.notify();
    }
    pub fn release(&mut self, local: [f32; 2], cx: &mut Context<Self>) {
        let e = &mut self.editor;
        e.motion(local);
        let Some(g) = e.hand.gesture.take() else {
            return;
        };
        cx.notify();
        match &g.drag {
            Drag::Marquee(initial) => {
                let scene = &e.paper.scene;
                let ids = scene.with_their_groups(scene.within(between(g.start, g.at)));
                e.selected = initial.symmetric_difference(&ids).copied().collect();
                return;
            }
            Drag::Join(..) if !g.has_moved() => {
                e.hand.join = Some(g);
                return;
            }
            Drag::Reconnect(..) if !g.has_moved() => return,
            Drag::Next(dot) => return self.leads(*dot, &g, cx),
            _ => {}
        }
        self.let_go_of(g, cx);
    }
    fn lifted(&mut self, up: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        let ends = self.editor.hand.gesture.is_some() & (up.button == MouseButton::Left);
        if ends {
            self.release(self.editor.lens.local(up.position), cx);
            self.focus_editor(w);
        }
    }
    pub fn let_go_of(&mut self, g: Gesture, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        if matches!(g.drag, Drag::Box(Kind::Text)) & !g.has_moved() {
            if !e.hand.locked {
                e.hand.tool = Tool::Select;
            }
            return self.label(Label::New(g.start), cx);
        }
        let is_a_box = matches!(g.drag, Drag::Box(_));
        let once = !e.hand.locked && matches!(g.drag, Drag::Box(_) | Drag::Join(..));
        if once {
            e.hand.tool = Tool::Select;
        }
        let batch = g.release(&e.paper.scene, &e.style, e.default_size());
        self.commit(batch, cx);
        if is_a_box {
            return self.types_into_what_was_made(cx);
        }
        let e = &mut self.editor;
        if e.hand.tool != Tool::Select {
            e.selected.clear();
        }
    }
    pub fn move_by(&mut self, delta: Point, cx: &mut Context<Self>) {
        let e = &self.editor;
        self.commit(Batch::move_by(&e.paper.scene, &e.selected, delta), cx);
    }
    pub fn erase(&mut self, cx: &mut Context<Self>) {
        self.commit(
            Batch::delete(&self.editor.selected, self.editor.number()),
            cx,
        );
        self.editor.selected.clear();
        cx.notify();
    }
    pub fn copy(&mut self) {
        let e = &mut self.editor;
        let offset = spacing::BLOCK as i32;
        let batch = gesture::duplicate(
            &e.paper.scene,
            &e.selected,
            Point {
                x: offset,
                y: offset,
            },
            &self.session.request(),
        );
        e.copy = Some(batch);
    }
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(batch) = self.editor.copy.clone() {
            self.commit(batch, cx);
            self.copy();
        }
    }
    pub fn style(&mut self, values: Vec<Value>, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let fill_given = values.iter().any(|v| v.field() == Field::Fill);
        let refill = values.iter().find_map(|v| match v {
            Value::Color(c) if !fill_given => Some(*c),
            _ => None,
        });
        for value in values.iter().filter(|v| styled(v.field())) {
            e.style.retain(|v| v.field() != value.field());
            e.style.push(value.clone());
        }
        if let Some(c) = refill {
            for v in &mut e.style {
                if let Value::Fill(Some(fill)) = v {
                    *fill = c;
                }
            }
        }
        let mut batch = Batch::default();
        for &id in &e.selected {
            let Some(o) = e.paper.scene.objects.get(&id) else {
                continue;
            };
            let mut changed: Vec<Value> =
                values.iter().filter(|v| o.kind.takes(v)).cloned().collect();
            if let (Some(c), Some(Value::Fill(Some(_)))) = (refill, o.value(Field::Fill)) {
                changed.push(Value::Fill(Some(c)));
            }
            batch.put(&e.paper.scene, id, changed);
        }
        cx.notify();
        self.commit(batch, cx);
    }
    pub fn align(&mut self, left: bool, cx: &mut Context<Self>) {
        let e = &self.editor;
        let scene = &e.paper.scene;
        let Some(all) = scene.covering(&e.selected) else {
            return;
        };
        let mut batch = Batch::default();
        for &id in &e.selected {
            let Some(a) = scene.area(id) else { continue };
            let delta = Point {
                x: if left {
                    all.origin.x.saturating_sub(a.origin.x)
                } else {
                    0
                },
                y: if left {
                    0
                } else {
                    all.origin.y.saturating_sub(a.origin.y)
                },
            };
            let moved = Batch::move_by(scene, &Selection::from([id]), delta);
            batch.actions.extend(moved.actions);
        }
        self.commit(batch, cx);
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        let m = stroke.modifiers;
        if key == "escape" {
            let e = &mut self.editor;
            if !e.panel.is_none() {
                self.close();
            } else if e.hand.gesture.as_ref().or(e.hand.join.as_ref()).is_some() {
                e.cancel();
            } else if !e.selected.is_empty() {
                e.selected.clear();
            } else {
                e.select_tool(Tool::Select);
            }
            window.focus("paper");
            cx.notify();
            return;
        }
        let owns_keys = !window.key_from_inside() && self.editor.panel.is_none() && self.editable();
        if !owns_keys {
            return;
        }
        let e = &mut self.editor;
        if window.secondary_held(m) {
            match key {
                "z" => self.reverse(m.shift, cx),
                "c" => self.copy(),
                "v" => self.paste(cx),
                "a" => e.selected = e.paper.scene.objects.keys().copied().collect(),
                _ => return,
            }
        } else {
            match key {
                "space" => e.hand.space = true,
                "backspace" | "delete" => self.erase(cx),
                "left" | "right" | "up" | "down" => self.arrow(key, m, cx),
                _ => return,
            }
        }
        cx.notify();
    }
    /// Whether the paper needs no frame for anybody to know that it has the keys: it is worked on, or what
    /// is chosen or the tool in hand shows it.
    fn shows_where_keys_go(&self) -> bool {
        let e = &self.editor;
        self.is_worked_on | !e.selected.is_empty() | (e.hand.tool != Tool::Select)
    }
    pub fn interactive(
        &self,
        paper: Stateful<Div>,
        touch: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if !self.editable() {
            return paper;
        }
        let mut paper = self
            .hears_shortcuts(paper, cx)
            .consumes_click()
            .focusable()
            .tab_index(0)
            .when(self.shows_where_keys_go(), |paper| {
                paper.focus_visible(|style| style)
            })
            .on_focus_within(cx.listener(|v, has_the_keys: &bool, _, cx| {
                if !has_the_keys & v.is_worked_on {
                    v.is_worked_on = false;
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(|v, _: &KeyDownEvent, _, cx| {
                if !v.is_worked_on {
                    v.is_worked_on = true;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(move |v, event: &KeyDownEvent, w, cx| {
                let is_space = event.keystroke.key.as_str() == "space";
                if touch & is_space {
                    return;
                }
                let was_shut = v.editor.panel.is_none();
                v.key(event, w, cx);
                if was_shut & !v.editor.panel.is_none() {
                    v.keys_follow(w);
                }
            }))
            .capture_key_up(cx.listener(|v, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key.as_str() == "space" {
                    v.editor.hand.space = false;
                    cx.notify();
                }
            }));
        if !self.session.inline {
            paper = paper
                .on_scroll_wheel(cx.listener(|v, event: &ScrollEvent, w, cx| {
                    let e = &mut v.editor;
                    if e.hand.gesture.is_some() {
                        return;
                    }
                    let delta = event.delta.pixel_delta(w.rem_size());
                    let zoom = w.secondary_held(event.modifiers) || event.modifiers.control;
                    if zoom {
                        let factor = (f32::from(delta.y) / e.lens.sheet.size[1].max(1.)).exp();
                        e.lens.camera.zoom(e.lens.local(event.position), factor);
                    } else {
                        e.lens.camera.pan[0] += f32::from(delta.x);
                        e.lens.camera.pan[1] += f32::from(delta.y);
                    }
                    cx.notify();
                }))
                .on_pinch(cx.listener(|v, event: &PinchEvent, _, cx| {
                    let e = &mut v.editor;
                    e.lens
                        .camera
                        .zoom(e.lens.local(event.position), 1. + event.delta);
                    cx.notify();
                }));
        }
        if touch {
            paper = paper.on_click(cx.listener(|v, event: &ClickEvent, w, cx| {
                w.focus("paper");
                if matches!(event, ClickEvent::Keyboard(_)) {
                    v.enters(cx);
                    return v.keys_follow(w);
                }
                let local = v.editor.lens.local(event.position());
                v.start(local, false, event.click_count() == 2, cx);
                v.release(local, cx);
                v.focus_editor(w);
            }));
            if !self.session.cancel {
                return paper;
            }
            paper = paper
                .on_aux_click(cx.listener(|v, event: &ClickEvent, w, cx| {
                    w.focus("paper");
                    v.start(v.editor.lens.local(event.position()), false, false, cx);
                }))
                .on_press_cancel(cx.listener(|v, _, _, cx| {
                    v.editor.cancel();
                    cx.notify();
                }));
        } else {
            paper = paper.on_hover(cx.listener(|v, is_over: &bool, _, cx| {
                let hand = &mut v.editor.hand;
                let is_shown = hand.hover.is_some() | hand.near.is_some();
                if !is_over & is_shown {
                    hand.leaves();
                    cx.notify();
                }
            }));
            paper = paper.on_click(cx.listener(|v, event: &ClickEvent, w, cx| {
                let ClickEvent::Keyboard(press) = event else {
                    return;
                };
                if matches!(press.button, KeyboardButton::Enter) {
                    v.enters(cx);
                    v.keys_follow(w);
                }
            }));
            paper = paper
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, event: &MouseDownEvent, w, cx| {
                        w.focus("paper");
                        v.start(
                            v.editor.lens.local(event.position),
                            event.modifiers.shift,
                            event.click_count == 2,
                            cx,
                        );
                        v.focus_editor(w);
                    }),
                )
                .capture_any_mouse_up(cx.listener(Self::lifted));
        }
        paper
            .on_mouse_move(cx.listener(|v, event: &MouseMoveEvent, _, cx| {
                let e = &mut v.editor;
                let local = e.lens.local(event.position);
                if e.hand.gesture.is_some() {
                    e.motion(local);
                    cx.notify();
                } else if e.aim(local) {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::lifted))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::lifted))
    }
}
