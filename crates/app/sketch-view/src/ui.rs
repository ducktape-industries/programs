//! The board fills the view and its controls float over it where tldraw keeps them. The same paper
//! is framed in Pages and in a window; only the explicit inline editor takes input.
use crate::{drawing::ink, gesture::TOOLS, *};
use design::{Nav, WidthClass, space, spacing, widths};
use sketch_contract::Color;
use view::Div;

#[derive(Clone, Copy)]
struct Kit {
    t: Theme,
    l: design::Ladder,
    compact: bool,
    pick: Hsla,
}
type Cx<'a, 'b> = &'a mut Context<'b, Sketches>;
#[derive(Clone, Copy)]
enum Press {
    Choice(bool),
    Act(bool),
}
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
            v.finish_text(cx);
            act(v, cx);
            v.focus_editor(w);
            cx.notify();
        });
        design::button(id.into(), name.into(), &self.l, &self.t, tap)
            .enabled(enabled)
            .small()
            .into_any_element()
    }
    fn press(
        &self,
        id: String,
        glyph: impl IntoElement,
        name: &str,
        press: Press,
        cx: Cx,
        act: impl Fn(&mut Sketches, Cx) + 'static,
    ) -> AnyElement {
        let tap = cx.listener(move |v: &mut Sketches, _: &ClickEvent, w, cx| {
            v.finish_text(cx);
            act(v, cx);
            v.focus_editor(w);
            cx.notify();
        });
        let enabled = match press {
            Press::Choice(_) => true,
            Press::Act(enabled) => enabled,
        };
        let b = design::icon_button(id, glyph, name.to_owned(), &self.l, &self.t, tap)
            .enabled(enabled)
            .rounded_md();
        match press {
            Press::Choice(true) => b.toggled(true).bg(self.t.accent_soft).into_any_element(),
            Press::Choice(false) => b.toggled(false).into_any_element(),
            Press::Act(_) => b.into_any_element(),
        }
    }
    fn icon(
        &self,
        id: &str,
        name: &str,
        enabled: bool,
        cx: Cx,
        act: impl Fn(&mut Sketches, Cx) + 'static,
    ) -> AnyElement {
        let glyph = design::icon(id, self.l.icon);
        self.press(
            format!("control-{id}"),
            glyph,
            name,
            Press::Act(enabled),
            cx,
            act,
        )
    }
    fn tools(&self, e: &Editor, more: bool, cx: Cx) -> Div {
        let mut strip = row().gap(space::XXS).justify_center();
        if more {
            strip = strip.flex_wrap();
        }
        for &(tool, icon, name, key) in TOOLS {
            let primary = matches!(
                tool,
                Tool::Select | Tool::Erase | Tool::Draw(Kind::Stroke | Kind::Arrow | Kind::Text)
            );
            let overflow = self.compact && !primary;
            if overflow != more {
                continue;
            }
            let tap = cx.listener(move |v: &mut Sketches, _: &ClickEvent, w, cx| {
                v.finish_text(cx);
                v.editor.select_tool(tool);
                w.focus("paper");
                cx.notify();
            });
            let name = if key.is_empty() {
                name.to_owned()
            } else {
                format!("{name} ({})", key.to_uppercase())
            };
            let button = design::icon_button(
                format!("tool-{icon}"),
                design::icon(icon, self.l.icon),
                name,
                &self.l,
                &self.t,
                tap,
            )
            .rounded_md();
            strip = strip.child(if e.tool == tool {
                button
                    .toggled(true)
                    .bg(self.pick)
                    .text_color(self.t.background)
                    .into_any_element()
            } else {
                button.into_any_element()
            });
        }
        strip
    }
}
const MY_BOARDS: &str = "My boards";

fn row() -> Div {
    div().flex().items_center()
}
fn column() -> Div {
    div().flex().flex_col().gap(space::SM)
}
fn island(t: &Theme) -> Div {
    row()
        .gap(space::XXS)
        .p(space::XXS)
        .bg(t.background)
        .border_1()
        .border_color(t.border)
        .rounded_md()
}
impl Render for Sketches {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        view::unsent::Slots::settle(self, cx);
        self.showing(cx);
        let fills_a_phone = w.touch() && !self.session.inline;
        if !fills_a_phone {
            return self.pane(w, cx).into_any_element();
        }
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(true);
        let pane = self.pane(w, cx);
        if self.session.route.board.is_none() {
            return design::page("sketch-page", MY_BOARDS, Nav::Child, &ladder, &theme)
                .child(pane)
                .into_any_element();
        }
        let board = self.editor.head.as_ref().map(|head| title(&head.board));
        let name = board.unwrap_or_else(|| Self::NAME.to_owned());
        let back = cx.listener(|v: &mut Sketches, _: &ClickEvent, _, cx| v.leave_board(cx));
        let rename = self.editable().then(|| {
            let start =
                cx.listener(|v: &mut Sketches, _: &ClickEvent, _, cx| v.label(Label::Title, cx));
            let glyph = design::icon("pencil", ladder.icon);
            design::icon_button("title", glyph, "Rename board", &ladder, &theme, start)
        });
        design::page("sketch-page", name, Nav::back(1, back), &ladder, &theme)
            .when_some(rename, |page, rename| page.trailing(rename))
            .child(pane)
            .into_any_element()
    }
}
impl Sketches {
    fn pane(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = *cx.global::<Theme>();
        let rem = w.rem_size();
        let compact =
            cx.measure(move |size| design::width_class(size.width, rem) == WidthClass::Compact);
        let k = Kit {
            t,
            l: design::ladder(w.touch()),
            compact,
            pick: ink(&t, Color::Blue),
        };
        let root = div()
            .size_full()
            .relative()
            .bg(t.background)
            .text_color(t.foreground)
            .text_size(design::text::BODY)
            .overflow_hidden();
        if self.session.route.board.is_none() {
            return root.child(self.shelf(&k, cx));
        }
        let unopened = self.editor.head.is_none();
        let nothing_drawn = self.editor.paper.scene.objects.is_empty();
        if unopened & nothing_drawn {
            let name = if self.editor.missing {
                "Board not found"
            } else {
                self.editor.failed.as_deref().unwrap_or("Opening drawing")
            };
            let opening = !self.editor.missing && self.editor.failed.is_none();
            let said = div().id("opening").child(name.to_owned());
            let said = match opening {
                true => design::spinner_after(said, name.to_owned(), &k.t),
                false => said,
            };
            let mut empty = column().p(space::BLOCK).child(said);
            if self.editor.failed.is_some() {
                empty =
                    empty.child(k.button("retry", "Retry", true, cx, |v, cx| v.refresh_here(cx)));
            }
            let inaccessible = self.editor.missing || self.editor.failed.is_some();
            if inaccessible {
                empty =
                    empty.child(k.button("list", "My boards", true, cx, |v, cx| v.leave_board(cx)));
            }
            return root.child(empty);
        }
        let readonly = !self.editable();
        let e = &mut self.editor;
        let ready_to_fit = e.fit && e.size.iter().all(|s| *s > 0.);
        if ready_to_fit {
            let area = e.target.take().or_else(|| e.paper.scene.whole());
            e.camera = area
                .map(|a| Camera::fit(a, e.size, spacing::XL as f32 * 2.))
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
            .cursor(e.cursor())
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
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_bounds(measured);
        let root = root.child(paper);
        if readonly {
            let mut body = root;
            let can_edit = self.session.inline
                && !self.session.still
                && self.session.account.is_some()
                && !self.session.seed.is_empty();
            if can_edit {
                body = body.child(div().absolute().right(space::SM).bottom(space::SM).child(
                    k.button("edit", "Edit here", true, cx, |v, _| {
                        v.editor.inline_edit = true
                    }),
                ));
            }
            return body.children(self.notice(&k, cx).map(|strip| {
                div()
                    .absolute()
                    .left(space::SM)
                    .bottom(space::SM)
                    .child(strip)
            }));
        }
        let mut root = root
            .child(self.menu(&k, cx))
            .child(self.corner(&k, cx))
            .child(self.bottom(&k, cx))
            .children(self.text_editor(&k, cx));
        if !compact {
            root = root.children(self.notice(&k, cx).map(|strip| {
                div()
                    .absolute()
                    .top(space::SM)
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(strip)
            }));
        }
        let side_panel = match self.editor.panel {
            Panel::None | Panel::Text => false,
            Panel::Style => compact,
            _ => true,
        };
        if side_panel {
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
            root = root.child(side.child(panel));
        }
        root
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
            .children((!k.l.touch).then(|| {
                div()
                    .text_size(design::text::TITLE)
                    .font_weight(k.t.strong)
                    .child(MY_BOARDS)
            }))
            .child(
                div()
                    .text_color(k.t.muted)
                    .child("Anyone on this network can see and edit these boards."),
            );
        pane = pane.child(k.button("create", "New board", self.can_create(), cx, Self::create));
        let mine = self.mine.as_ref();
        let refused = mine
            .and_then(Paged::failed)
            .map(|refused| refused.message.clone());
        if let Some(error) = self.editor.failed.clone().or(refused) {
            pane = pane
                .child(error)
                .child(k.button("retry", "Retry", true, cx, |v, cx| {
                    v.editor.failed = None;
                    if v.session.seed.is_empty() {
                        v.seed(cx);
                    }
                    v.list(cx)
                }));
        }
        if let Some((_, text)) = &self.elsewhere {
            pane = pane.child(self.elsewhere_line(text, k, cx));
        }
        for board in mine.map_or(&[][..], Paged::rows) {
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
        if let Some(mine) = mine.filter(|mine| mine.goes_on()) {
            pane = pane.child(k.button(
                "more-boards",
                "More boards",
                !mine.is_reading_more(),
                cx,
                |v, cx| {
                    if let Some(mine) = &mut v.mine {
                        mine.more(cx);
                    }
                },
            ));
        }
        pane
    }
    fn actions(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let has = !e.selected.is_empty();
        row()
            .gap(space::XXS)
            .child(k.icon(
                "undo-2",
                "Undo (⌘Z)",
                e.can_reverse(false),
                cx,
                |v, cx| v.reverse(false, cx),
            ))
            .child(k.icon(
                "redo-2",
                "Redo (⌘⇧Z)",
                e.can_reverse(true),
                cx,
                |v, cx| v.reverse(true, cx),
            ))
            .child(k.icon("trash", "Delete", has, cx, |v, cx| v.erase(cx)))
            .child(k.icon("copy", "Duplicate (⌘D)", has, cx, |v, cx| {
                v.copy();
                v.paste(cx);
            }))
            .child(k.icon("ellipsis", "More", true, cx, |v, _| {
                v.editor.panel = Panel::More
            }))
    }
    fn menu(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let mut bar = island(&k.t);
        if self.session.inline {
            bar = bar.child(k.button("finish", "Finish editing", true, cx, |v, _| {
                let e = &mut v.editor;
                e.cancel();
                e.inline_edit = false;
                e.fit = true;
                e.panel = Panel::None;
            }));
        } else if !k.l.touch {
            bar = bar.child(k.icon("chevron-left", MY_BOARDS, true, cx, |v, cx| {
                v.leave_board(cx)
            }));
        }
        let renaming = matches!(e.editing, Some((Label::Title, _))) && e.panel == Panel::Text;
        let shows_a_bar = renaming || self.session.inline || !k.l.touch;
        if renaming {
            bar = bar.child(div().w(widths::SIDE).child(design::field(
                Textarea::new("label", &e.text, "Board name"),
                &k.l,
                &k.t,
            )));
        } else if self.session.inline || !k.l.touch {
            let name = e.head.as_ref().map(|h| title(&h.board)).unwrap_or_default();
            bar = bar.child(div().max_w(widths::SIDE).overflow_hidden().child(k.button(
                "title",
                name,
                true,
                cx,
                |v, cx| v.label(Label::Title, cx),
            )));
        }
        let mut top = div()
            .absolute()
            .top(space::SM)
            .left(space::SM)
            .flex()
            .flex_col()
            .items_start()
            .gap(space::XXS)
            .children(shows_a_bar.then_some(bar));
        if !k.compact {
            top = top.child(island(&k.t).child(self.actions(k, cx)));
        }
        top
    }
    fn corner(&self, k: &Kit, cx: Cx) -> Div {
        let here = self.session.link_here();
        let copied = here.is_some() && self.copied == here;
        let share = k.press(
            "control-link".into(),
            design::done_icon("link", copied, k.l.icon, &k.t),
            match copied {
                true => "Board link copied",
                false => "Copy board link",
            },
            Press::Act(true),
            cx,
            Self::share,
        );
        let ask = self.quickchat.runs().then(|| {
            div().bg(k.t.agent_soft).rounded_md().child(k.button(
                "ask",
                "Ask agent",
                true,
                cx,
                Self::compose,
            ))
        });
        let mut corner = div()
            .absolute()
            .top(space::SM)
            .right(space::SM)
            .flex()
            .flex_col()
            .items_end()
            .gap(space::XXS)
            .child(row().gap(space::XXS).child(share).children(ask));
        if !k.compact {
            corner = corner.child(self.styles(k, cx));
        }
        corner
    }
    fn share(&mut self, cx: Cx) {
        if let Some(link) = self.session.link_here() {
            cx.host().notify::<ClipboardWrite>(link.clone());
            self.copied = Some(link);
            cx.notify();
        }
    }
    fn bottom(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let mut tools = k.tools(e, false, cx);
        if k.compact {
            tools = tools.child(k.icon("palette", "Styles", true, cx, |v, _| {
                v.editor.panel = if v.editor.panel == Panel::Style {
                    Panel::None
                } else {
                    Panel::Style
                }
            }));
        }
        let toolbar = row().justify_center().child(island(&k.t).child(tools));
        let mut dock = div()
            .absolute()
            .bottom(space::SM)
            .left(space::SM)
            .right(space::SM)
            .flex()
            .flex_col()
            .gap(space::XXS);
        if k.compact {
            dock = dock
                .children(self.notice(k, cx))
                .child(row().child(island(&k.t).child(self.actions(k, cx))));
            return dock.child(toolbar);
        }
        let zoom = island(&k.t)
            .child(k.icon("zoom-out", "Zoom out (⌘-)", true, cx, |v, _| {
                v.editor.zoom(0.5)
            }))
            .child(k.button(
                "scale",
                format!("{:.0}%", e.camera.scale * 100.),
                true,
                cx,
                |v, _| v.editor.zoom(v.editor.camera.scale.recip()),
            ))
            .child(k.icon("zoom-in", "Zoom in (⌘+)", true, cx, |v, _| {
                v.editor.zoom(2.)
            }))
            .child(k.icon("maximize", "Zoom to fit (⇧1)", true, cx, |v, _| {
                v.editor.fit_to(None)
            }));
        dock.child(
            div()
                .relative()
                .flex()
                .items_end()
                .justify_center()
                .child(div().absolute().left_0().bottom_0().child(zoom))
                .child(toolbar),
        )
    }
    fn text_editor(&self, k: &Kit, cx: Cx) -> Option<AnyElement> {
        let e = &self.editor;
        if e.panel != Panel::Text {
            return None;
        }
        let s = e.camera.scale;
        let (area, obj) = match e.editing? {
            (Label::Title, _) => return None,
            (Label::Object(id), _) => (e.paper.scene.area(id)?, e.paper.scene.objects.get(&id)),
            (Label::New(at), _) => (
                sketch_contract::Area {
                    origin: at,
                    width: e.default_size()[0],
                    height: e.default_size()[1],
                },
                None,
            ),
        };
        let size = obj.map_or(design::ink::TEXT[0] as f32, drawing::text_size) * s;
        let kind = obj.map_or(Kind::Text, |o| o.kind);
        let pen = match obj {
            Some(o) => drawing::words(&k.t, o, k.t.foreground),
            None => k.t.foreground,
        };
        let field = Textarea::new("label", &e.text, "Text")
            .w_full()
            .text_size(px(size))
            .line_height(px(size * 1.35))
            .text_color(pen);
        let field = if kind == Kind::Text {
            field
        } else {
            field.text_center()
        };
        Some(
            e.text_box(kind, area)
                .id("text-editor")
                .role(Role::Group)
                .aria_label("Edit text")
                .on_mouse_down_out(cx.listener(|v: &mut Self, _, _, cx| v.finish_text(cx)))
                .on_key_down(cx.listener(|v: &mut Self, key: &KeyDownEvent, w, cx| {
                    if key.keystroke.key.as_str() == "escape" {
                        v.finish_text(cx);
                        w.focus("paper");
                    }
                }))
                .child(field)
                .into_any_element(),
        )
    }
    fn elsewhere_line(&self, text: &str, k: &Kit, cx: Cx) -> Div {
        row()
            .flex_wrap()
            .gap(space::SM)
            .child(div().text_color(k.t.danger).child(text.to_owned()))
            .child(k.icon("x", "Dismiss", true, cx, |v, _| v.elsewhere = None))
    }
    fn notice(&self, k: &Kit, cx: Cx) -> Option<Div> {
        let e = &self.editor;
        let mut strip = island(&k.t)
            .flex_wrap()
            .px(space::SM)
            .gap(space::SM)
            .text_size(design::text::CAPTION);
        let touch = k.l.touch && self.editable();
        let update = touch && !self.session.cancel;
        let hint = touch && matches!(e.tool, Tool::Draw(Kind::Stroke) | Tool::Hand | Tool::Erase);
        strip = if let Some((_, text)) = &self.elsewhere {
            strip.child(self.elsewhere_line(text, k, cx))
        } else if let Some(err) = &e.failed {
            strip
                .child(err.clone())
                .child(k.button("retry", "Retry", true, cx, |v, cx| v.refresh_here(cx)))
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
            strip.child(design::spinner_after(
                div().id("saving").child("Saving"),
                "Saving",
                &k.t,
            ))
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
        };
        Some(strip)
    }
}
mod panel;
