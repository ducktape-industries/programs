//! The same paper is framed in Pages and in a window. Only the explicit inline editor takes input.
use crate::{gesture::TOOLS, *};
use design::{WidthClass, space, spacing, widths};
use view::Div;

#[derive(Clone, Copy)]
struct Kit {
    t: Theme,
    l: design::Ladder,
    compact: bool,
}
type Cx<'a, 'b> = &'a mut Context<'b, Sketches>;
impl Kit {
    fn button(
        &self,
        id: impl Into<String>,
        name: impl Into<String>,
        enabled: bool,
        cx: Cx,
        act: impl Fn(&mut Sketches, Cx) + 'static,
    ) -> AnyElement {
        let tap = cx.listener(move |v: &mut Sketches, _: &ClickEvent, w, cx| {
            act(v, cx);
            v.focus_editor(w);
            cx.notify();
        });
        design::button(id.into(), name.into(), &self.l, &self.t, tap)
            .enabled(enabled)
            .small()
            .into_any_element()
    }
    fn icon(
        &self,
        id: &str,
        name: &str,
        enabled: bool,
        cx: Cx,
        act: impl Fn(&mut Sketches, Cx) + 'static,
    ) -> AnyElement {
        let tap = cx.listener(move |v: &mut Sketches, _: &ClickEvent, w, cx| {
            act(v, cx);
            if v.editor.panel == Panel::None {
                w.focus("paper");
            }
            cx.notify();
        });
        design::icon_button(
            format!("control-{id}"),
            design::icon(id, self.l.icon),
            name.to_owned(),
            &self.l,
            &self.t,
            tap,
        )
        .enabled(enabled)
        .into_any_element()
    }
    fn tools(&self, e: &Editor, more: bool, cx: Cx) -> Div {
        let mut strip = row().gap(space::XXS).justify_center();
        if more {
            strip = strip.flex_wrap();
        }
        for &(tool, icon, name, key) in TOOLS {
            let primary = matches!(
                tool,
                Tool::Select
                    | Tool::Hand
                    | Tool::Draw(Kind::Stroke | Kind::Rectangle | Kind::Arrow | Kind::Text)
            );
            let overflow = self.compact && !primary;
            if overflow != more {
                continue;
            }
            let t = self.t;
            let tap = cx.listener(move |v: &mut Sketches, _: &ClickEvent, w, cx| {
                v.editor.select_tool(tool);
                w.focus("paper");
                cx.notify();
            });
            let button = design::icon_button(
                format!("tool-{key}"),
                design::icon(icon, self.l.icon),
                format!("{name} ({})", key.to_uppercase()),
                &self.l,
                &t,
                tap,
            );
            let tile = div().rounded_md().child(button);
            strip = strip.child(if e.tool == tool {
                tile.bg(t.accent_soft)
            } else {
                tile
            });
        }
        let show_lock = !self.compact || more;
        if show_lock {
            strip = strip.child(self.icon(
                if e.locked { "lock" } else { "lock-open" },
                "Keep using the tool",
                true,
                cx,
                |v, _| v.editor.locked = !v.editor.locked,
            ));
        }
        if !more {
            strip = strip.child(self.icon("ellipsis", "More tools", true, cx, |v, _| {
                v.editor.panel = Panel::More
            }));
        }
        strip
    }
}
fn row() -> Div {
    div().flex().items_center()
}
fn column() -> Div {
    div().flex().flex_col().gap(space::SM)
}
impl Render for Sketches {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.showing(cx);
        let t = *cx.global::<Theme>();
        let compact =
            design::width_class(w.viewport_size().width, w.rem_size()) == WidthClass::Compact;
        let k = Kit {
            t,
            l: design::ladder(w.touch()),
            compact,
        };
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .bg(t.background)
            .text_color(t.foreground)
            .text_size(design::text::BODY)
            .overflow_hidden();
        if self.session.route.board.is_none() {
            return root.child(self.shelf(&k, cx));
        }
        if self.editor.head.is_none() {
            let name = if self.editor.missing {
                "Board not found"
            } else {
                self.editor.failed.as_deref().unwrap_or("Opening drawing…")
            };
            let mut empty = column().p(space::BLOCK).child(name.to_owned());
            if self.editor.failed.is_some() {
                empty = empty.child(k.button("retry", "Retry", true, cx, |v, cx| v.refresh(cx)));
            }
            let inaccessible = self.editor.missing || self.editor.failed.is_some();
            if inaccessible {
                empty = empty.child(k.button("list", "My boards", true, cx, |v, cx| {
                    v.open(Route::default(), cx)
                }));
            }
            return root.child(empty);
        }
        let readonly = !self.editable();
        let e = &mut self.editor;
        let ready_to_fit = e.fit && e.size.iter().all(|s| *s > 0.);
        if ready_to_fit {
            let area = e.target.take().or_else(|| e.paper.scene.whole());
            e.camera = area
                .map(|a| Camera::fit(a, e.size, spacing::XL as f32))
                .unwrap_or_default();
            e.fit = false;
        }
        let drawing = div()
            .id("paper")
            .role(Role::Group)
            .aria_label("Drawing · Enter to find or edit an object")
            .relative()
            .size_full()
            .overflow_hidden()
            .children(e.paint(&t));
        let measured = cx.listener(|v: &mut Sketches, b: &Bounds<Pixels>, _, cx| {
            let e = &mut v.editor;
            e.origin = [b.origin.x.into(), b.origin.y.into()];
            let size = [b.size.width.into(), b.size.height.into()];
            if e.size != size {
                e.size = size;
                let reading = v.session.inline && !e.inline_edit;
                if reading {
                    e.fit = true;
                }
                cx.notify();
            }
        });
        let paper = sensor("paper-bounds", self.interactive(drawing, w.touch(), cx))
            .flex_1()
            .min_h_0()
            .w_full()
            .on_bounds(measured);
        if readonly {
            let mut body = root.child(paper);
            let can_edit = self.session.inline
                && !self.session.still
                && self.session.account.is_some()
                && !self.session.seed.is_empty();
            if can_edit {
                body = body.child(row().justify_end().p(space::SM).child(k.button(
                    "edit",
                    "Edit here",
                    true,
                    cx,
                    |v, _| v.editor.inline_edit = true,
                )));
            }
            return body.children(self.notice(&k, cx));
        }
        let root = root
            .child(self.header(&k, cx))
            .child(paper)
            .children(self.notice(&k, cx))
            .child(self.footer(&k, cx));
        if self.editor.panel == Panel::None {
            return root;
        }
        let panel = self.panel(&k, cx);
        let side = div()
            .absolute()
            .top(space::SM)
            .bottom(space::SM)
            .right(space::SM)
            .flex()
            .flex_col()
            .justify_center();
        let side = if compact {
            side.left(space::SM)
        } else {
            side.w(widths::SIDE)
        };
        root.child(side.child(panel))
    }
}
impl Sketches {
    pub(super) fn focus_editor(&self, w: &mut Window) {
        let typing = !self.editor.question.locked() && !self.editor.question.choosing;
        if self.editable() {
            match self.editor.panel {
                Panel::Text => w.focus("label"),
                Panel::Ask if typing => w.focus("question"),
                Panel::None => w.focus("paper"),
                _ => {}
            }
        }
    }
    fn shelf(&self, k: &Kit, cx: Cx) -> impl IntoElement + use<> {
        let mut pane = div()
            .id("boards")
            .size_full()
            .overflow_y_scroll()
            .p(space::BLOCK)
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(
                div()
                    .text_size(design::text::TITLE)
                    .font_weight(k.t.strong)
                    .child("My boards"),
            )
            .child(
                div()
                    .text_color(k.t.muted)
                    .child("Anyone on this network can see and edit these boards."),
            );
        pane = pane.child(k.button("create", "New board", self.can_create(), cx, Self::create));
        if let Some(error) = &self.editor.failed {
            pane =
                pane.child(error.clone())
                    .child(k.button("retry", "Retry", true, cx, |v, cx| {
                        v.editor.failed = None;
                        if v.session.seed.is_empty() {
                            v.seed(cx);
                        }
                        v.list(true, cx)
                    }));
        }
        for board in &self.mine.items {
            let n = board.id;
            pane = pane.child(k.button(
                format!("board-{n}"),
                title(board),
                true,
                cx,
                move |v, cx| {
                    v.open(
                        Route {
                            board: Some(n),
                            change: None,
                        },
                        cx,
                    )
                },
            ));
        }
        if self.mine.next.is_some() {
            pane = pane.child(k.button(
                "more-boards",
                "More boards",
                self.mine.reading.is_none(),
                cx,
                |v, cx| v.list(false, cx),
            ));
        }
        pane
    }
    fn header(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let mut bar = row()
            .gap(space::XXS)
            .p(space::SM)
            .border_b_1()
            .border_color(k.t.border);
        if self.session.inline {
            bar = bar.child(k.button(
                "finish",
                "Finish editing",
                e.paper.pending.is_empty(),
                cx,
                |v, _| {
                    let e = &mut v.editor;
                    e.cancel();
                    e.inline_edit = false;
                    e.fit = true;
                    e.panel = Panel::None;
                },
            ));
        } else {
            bar = bar.child(k.icon(
                "chevron-left",
                "My boards",
                e.paper.pending.is_empty(),
                cx,
                |v, cx| v.open(Route::default(), cx),
            ));
        }
        let name = e.head.as_ref().map(|h| title(&h.board)).unwrap_or_default();
        bar = bar.child(div().flex_1().min_w_0().overflow_hidden().child(k.button(
            "title",
            name,
            true,
            cx,
            |v, cx| v.label(Label::Title, cx),
        )));
        if !k.compact {
            bar = bar
                .child(k.icon("clock", "Changes", true, cx, |v, cx| v.history(true, cx)))
                .child(k.icon("link", "Copy board link", true, cx, Self::share));
        }
        bar.child(div().bg(k.t.agent_soft).rounded_md().child(k.button(
            "ask",
            "Ask agent",
            true,
            cx,
            Self::compose,
        )))
    }
    fn share(&mut self, cx: Cx) {
        if let Some(link) = self.session.link_here() {
            cx.host().notify::<ClipboardWrite>(link);
        }
    }
    fn footer(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let empty = e.paper.pending.is_empty();
        let cursor = e.head.as_ref().map(|h| h.cursor).unwrap_or_default();
        let mut strip = row()
            .gap(space::XXS)
            .child(k.icon("zoom-out", "Zoom out", true, cx, |v, _| v.editor.zoom(0.5)))
            .child(k.button(
                "scale",
                format!("{:.0}%", e.camera.scale * 100.),
                true,
                cx,
                |v, _| v.editor.zoom(v.editor.camera.scale.recip()),
            ))
            .child(k.icon("zoom-in", "Zoom in", true, cx, |v, _| v.editor.zoom(2.)))
            .child(k.icon("maximize", "Fit drawing", true, cx, |v, _| {
                v.editor.fit_to(None)
            }))
            .child(k.icon(
                "undo-2",
                "Undo my action",
                empty && cursor.undo.is_some(),
                cx,
                |v, cx| v.reverse(false, cx),
            ))
            .child(k.icon(
                "redo-2",
                "Redo my action",
                empty && cursor.redo.is_some(),
                cx,
                |v, cx| v.reverse(true, cx),
            ));
        let properties = !e.selected.is_empty() || matches!(e.tool, Tool::Draw(_));
        if properties {
            strip = strip.child(
                k.icon("sliders-horizontal", "Properties", true, cx, |v, _| {
                    v.editor.panel = Panel::Style
                }),
            );
        }
        column()
            .flex_none()
            .px(space::SM)
            .pb(space::SM)
            .child(strip)
            .child(
                row().justify_center().child(
                    k.tools(e, false, cx)
                        .border_1()
                        .border_color(k.t.border)
                        .rounded_md()
                        .p(space::XXS),
                ),
            )
    }
    fn notice(&self, k: &Kit, cx: Cx) -> Option<Div> {
        let e = &self.editor;
        let mut strip = row()
            .flex_wrap()
            .px(space::SM)
            .gap(space::SM)
            .text_size(design::text::CAPTION);
        let touch = k.l.touch && self.editable();
        let update = touch && !self.session.cancel;
        let hint = touch && matches!(e.tool, Tool::Draw(Kind::Stroke) | Tool::Hand | Tool::Erase);
        Some(if let Some(err) = &e.failed {
            strip
                .child(err.clone())
                .child(k.button("retry", "Retry", true, cx, |v, cx| v.refresh(cx)))
        } else if let Some((_, err)) = e.rejected.last() {
            strip = strip.child(div().text_color(k.t.danger).child(err.clone()));
            if let Some((label, text)) = self.conflict() {
                let enabled =
                    !matches!(label,Label::Object(id) if !e.paper.scene.objects.contains_key(&id));
                strip = strip.child(text).child(k.button(
                    "reedit",
                    "Edit again",
                    enabled,
                    cx,
                    Self::reedit,
                ));
            }
            strip.child(k.button("discard", "Discard", true, cx, |v, _| {
                v.editor.rejected.pop();
            }))
        } else if !e.paper.pending.is_empty() {
            strip.child("Saving…")
        } else if let Some(text) = &e.notice {
            strip
                .child(text.clone())
                .child(k.icon("x", "Dismiss", true, cx, |v, _| v.editor.notice = None))
        } else if e.question.opened.is_some() {
            strip
                .child(k.button("chat", "Open conversation", true, cx, Self::open_chat))
                .child(k.icon("x", "Dismiss", true, cx, |v, _| {
                    v.editor.question.opened = None
                }))
        } else if e.join.is_some() {
            strip.child("Choose the other end")
        } else if update {
            strip.child("Update the app for freehand drawing and dragging.")
        } else if hint {
            strip.child("Press and hold, then drag.")
        } else {
            return None;
        })
    }
}
mod panel;
