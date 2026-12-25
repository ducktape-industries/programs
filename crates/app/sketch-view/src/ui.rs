//! The board fills the view and its controls float over it where tldraw keeps them. The same paper
//! is framed in Pages and in a window; only the explicit inline editor takes input.
use crate::{drawing::ink, gesture::TOOLS, *};
use design::{Further, Nav, WidthClass, space, widths};
use sketch_contract::Color;
use view::{Div, Stateful};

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
        let tap = cx.listener(move |v: &mut Sketches, pressed: &ClickEvent, w, cx| {
            v.presses(pressed, w, cx, &act)
        });
        design::button(id.into(), name.into(), &self.l, &self.t, tap)
            .enabled(enabled)
            .small()
            .into_any_element()
    }
    fn more(
        &self,
        further: Further<'_>,
        names: (&str, &str),
        cx: Cx,
        act: impl Fn(&mut Sketches, Cx) + 'static,
    ) -> Option<Stateful<Div>> {
        let tap = cx.listener(move |v: &mut Sketches, pressed: &ClickEvent, w, cx| {
            v.presses(pressed, w, cx, &act)
        });
        design::show_more(further, names, &self.l, &self.t, tap).map(|more| more.px_0())
    }
    fn copies(&self, enabled: bool, answer: Option<u64>, cx: Cx) -> AnyElement {
        let tap = cx.listener(|v: &mut Sketches, pressed: &ClickEvent, w, cx| {
            v.presses(pressed, w, cx, |v, cx| {
                v.copy();
                v.answers.give(COPY, cx);
            })
        });
        design::button(COPY, "Copy", &self.l, &self.t, tap)
            .result("Copied", answer)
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
        let tap = cx.listener(move |v: &mut Sketches, pressed: &ClickEvent, w, cx| {
            v.presses(pressed, w, cx, &act)
        });
        let enabled = match press {
            Press::Choice(_) => true,
            Press::Act(enabled) => enabled,
        };
        let b = design::icon_button(id, glyph, name.to_owned(), &self.l, &self.t, tap)
            .enabled(enabled)
            .rounded(design::rem(5.));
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
    fn creates(&self, view: &Sketches, cx: Cx) -> AnyElement {
        let is_on_its_way = view.is_creating();
        let tap = cx.listener(|v: &mut Sketches, pressed: &ClickEvent, w, cx| {
            v.presses(pressed, w, cx, Sketches::create)
        });
        design::button("create", "New board", &self.l, &self.t, tap)
            .enabled(view.can_create() | is_on_its_way)
            .busy(is_on_its_way)
            .small()
            .into_any_element()
    }
    fn retry(&self, what: Unread, cx: Cx) -> AnyElement {
        self.button("retry", "Retry", true, cx, move |v, cx| {
            v.read_again(what, cx)
        })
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
            .rounded(design::rem(5.));
            strip = strip.child(if e.hand.tool == tool {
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
const COPY_LINK: &str = "control-link";
const COPY: &str = "copy";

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
        .rounded(design::rem(5.))
}
fn slides(id: &'static str, tools: Div, k: &Kit) -> Stateful<Div> {
    island(&k.t)
        .id(id)
        .max_w_full()
        .overflow_x_scroll()
        .child(tools.flex_none())
}
impl Render for Sketches {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fills_a_phone = w.touch() && !self.session.inline;
        if !fills_a_phone {
            return self.pane(w, cx).into_any_element();
        }
        let theme = *cx.global::<Theme>();
        let ladder = w.ladder();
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
        let nav = match self.visits.landed_on(1) {
            true => {
                let show =
                    cx.listener(|v: &mut Sketches, _: &ClickEvent, _, cx| v.show_my_boards(cx));
                Nav::landed(1, back, MY_BOARDS, show)
            }
            false => Nav::back(1, back),
        };
        design::page("sketch-page", name, nav, &ladder, &theme)
            .when_some(rename, |page, rename| page.trailing(rename))
            .child(pane)
            .into_any_element()
    }
}
impl Sketches {
    fn pane(&self, w: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = *cx.global::<Theme>();
        let rem = w.rem_size();
        let compact =
            cx.measure(move |size| design::width_class(size.width, rem) == WidthClass::Compact);
        let k = Kit {
            t,
            l: w.ladder(),
            compact,
            pick: ink(&t, Color::Blue),
        };
        let root = div().id("sketch").role(Role::Group).aria_label(Self::NAME);
        let root = self
            .keys_owed
            .ends_at_an_act(root, |v| &mut v.keys_owed, cx)
            .size_full()
            .relative()
            .bg(t.background)
            .text_color(t.foreground)
            .text_size(design::text::BODY)
            .overflow_hidden();
        if self.session.route.board.is_none() {
            let told = self
                .told
                .shelf
                .tells("sketch-shelf-told", self.shelf_said(), cx);
            return root.child(self.shelf(&k, cx)).child(told);
        }
        let notice = self.notice_said();
        let root = root.child(self.told.notice.tells("sketch-notice-told", notice, cx));
        let unopened = self.editor.head.is_none();
        let nothing_drawn = self.editor.paper.scene.objects.is_empty();
        if unopened & nothing_drawn {
            let board = &self.editor.board;
            let is_refused = board.failed().is_some();
            let name = if board.is_missing() {
                said::NOT_FOUND
            } else {
                board.failed().unwrap_or("Opening drawing")
            };
            let opening = !board.is_missing() && !is_refused;
            let said = div().id("opening").child(name.to_owned());
            let said = match opening {
                true => design::spinner_after(said, &k.t),
                false => said,
            };
            let mut empty = column().p(space::BLOCK).child(said);
            if is_refused {
                empty = empty.child(k.retry(Unread::Board, cx));
            }
            if !opening {
                empty = empty
                    .child(k.button("list", MY_BOARDS, true, cx, |v, cx| v.show_my_boards(cx)));
            }
            return root.child(empty);
        }
        let readonly = !self.editable();
        let e = &self.editor;
        let drawing = div()
            .id("paper")
            .role(Role::Group)
            .aria_label(e.paper_said())
            .aria_description("Enter finds an object, or edits the chosen one")
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor(e.cursor())
            .children(e.paint(&t, cx));
        let measured = cx.listener(|v: &mut Sketches, b: &Bounds<Pixels>, _, cx| {
            let e = &mut v.editor;
            let is_resized = e.lens.placed(Sheet::of(b), &e.paper.scene);
            let reading = v.session.inline && !e.inline_edit;
            if is_resized && reading {
                e.fit_to(None);
            }
            if is_resized {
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
            if self.offers_editing() {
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
        let stands = Some(design::Said::polite(self.editor.stands_said()));
        let fault = self.editor.question.fault.clone().map(design::Said::alert);
        let mut root = root
            .child(self.told.stands.tells("sketch-stands-told", stands, cx))
            .child(self.told.question.tells("sketch-question-told", fault, cx))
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
            Panel::None | Panel::Text(_) => false,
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
                Panel::Text(_) => w.focus("label"),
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
                    .id("boards-head")
                    .role(Role::Heading)
                    .aria_level(1)
                    .text_size(design::text::TITLE)
                    .font_weight(k.t.strong)
                    .child(MY_BOARDS)
            }))
            .child(
                div()
                    .text_color(k.t.muted)
                    .child("Anyone on this network can see and edit these boards."),
            );
        pane = pane.child(k.creates(self, cx));
        let mine = self.mine.as_ref();
        if let Creating::Refused(why) = &self.creating {
            pane = pane.child(why.clone());
        }
        if let Some(refused) = self.session.seed.failed() {
            let again = k.button("retry-seed", "Retry", true, cx, |v, cx| v.seed(cx));
            pane = pane.child(refused.message.clone()).child(again);
        }
        if let Some(refused) = mine.and_then(|mine| mine.failed().or(mine.stale())) {
            let again = k.button("retry", "Retry", true, cx, |v, cx| v.list(cx));
            pane = pane.child(refused.message.clone()).child(again);
        }
        if let Some((_, text)) = &self.elsewhere {
            pane = pane.child(self.elsewhere_line(text, k, cx));
        }
        let boards = mine.map_or(&[][..], Paged::rows);
        if !boards.is_empty() {
            let numbers: Vec<u64> = boards.iter().map(|board| board.id).collect();
            let list = k.walked(("boards-list", MY_BOARDS), &self.walks.boards, &numbers, cx);
            let (list, made) = design::partly(list, mine.is_some_and(Paged::goes_on));
            let lines = boards.iter().enumerate().map(|(at, board)| {
                let id = format!("board-{}", board.id);
                k.line(&made, at, id, title(board), None)
                    .when_some(self.session.link(board.id), |line, address| {
                        line.resource(address)
                    })
            });
            pane = pane.child(list.flex().flex_col().gap(space::SM).children(lines));
        }
        if mine.is_some_and(Paged::is_loading) {
            pane = pane.child(design::waiting(
                "boards-reading",
                "Reading your boards",
                &k.t,
            ));
        }
        let has_none = mine.is_some_and(|mine| {
            !mine.is_loading() & mine.failed().is_none() & mine.rows().is_empty()
        });
        if has_none {
            let none = design::quiet("You have made no board yet.", &k.t);
            pane = pane.child(none.id("boards-none"));
        }
        let further = mine.map_or(Further::Ended, Paged::further);
        let more = k.more(further, ("more-boards", "boards"), cx, |v, cx| {
            if let Some(mine) = &mut v.mine {
                mine.more(cx);
            }
        });
        pane.children(more)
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
                e.fit_to(None);
                e.panel = Panel::None;
            }));
        } else if !k.l.touch {
            bar = bar.child(k.icon("chevron-left", MY_BOARDS, true, cx, |v, cx| {
                v.show_my_boards(cx)
            }));
        }
        let typing = e.panel.typing();
        let renaming = typing.filter(|typing| matches!(typing.label, Label::Title));
        let shows_a_bar = renaming.is_some() || self.session.inline || !k.l.touch;
        if let Some(typing) = renaming {
            bar = bar.child(div().w(widths::SIDE).child(design::field(
                Textarea::new("label", &typing.words, "Board name"),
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
        let answer = self.answers.of(COPY_LINK, cx);
        let stands_alone = self.session.inline | k.l.touch;
        let share = stands_alone.then(|| {
            k.press(
                COPY_LINK.into(),
                design::done_icon("link", "Board link copied", answer, k.l.icon, &k.t),
                "Copy board link",
                Press::Act(true),
                cx,
                Self::share,
            )
        });
        let ask = self.quickchat.runs().then(|| {
            div()
                .bg(k.t.agent_soft)
                .rounded(design::rem(5.))
                .child(k.button("ask", "Ask agent", true, cx, Self::compose))
        });
        let mut corner = div()
            .absolute()
            .top(space::SM)
            .right(space::SM)
            .flex()
            .flex_col()
            .items_end()
            .gap(space::XXS)
            .child(row().gap(space::XXS).children(share).children(ask));
        if !k.compact {
            corner = corner.child(self.styles(k, cx));
        }
        corner
    }
    fn share(&mut self, cx: Cx) {
        if let Some(link) = self.session.link_here() {
            design::copies(link, COPY_LINK, |view| &mut view.answers, cx);
        }
    }
    fn bottom(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let mut tools = k.tools(e, false, cx);
        if k.compact {
            tools = tools.child(k.icon("palette", "Styles", true, cx, |v, _| {
                v.editor.panel = match v.editor.panel {
                    Panel::Style => Panel::None,
                    _ => Panel::Style,
                }
            }));
        }
        let toolbar = slides("sketch-tools", tools, k);
        let toolbar = row().justify_center().child(toolbar);
        let mut dock = div()
            .absolute()
            .bottom(space::SM)
            .left(space::SM)
            .right(space::SM)
            .flex()
            .flex_col()
            .gap(space::XXS);
        if k.compact {
            dock = dock.children(self.notice(k, cx)).child(row().child(slides(
                "sketch-actions",
                self.actions(k, cx),
                k,
            )));
            return dock.child(toolbar);
        }
        let zoom = island(&k.t)
            .child(k.icon("zoom-out", "Zoom out (⌘-)", true, cx, |v, _| {
                v.editor.lens.zoom(0.5)
            }))
            .child(k.button(
                "scale",
                format!("{:.0}%", e.lens.camera.scale * 100.),
                true,
                cx,
                |v, _| v.editor.lens.zoom(v.editor.lens.camera.scale.recip()),
            ))
            .child(k.icon("zoom-in", "Zoom in (⌘+)", true, cx, |v, _| {
                v.editor.lens.zoom(2.)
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
        let typing = e.panel.typing()?;
        let s = e.lens.camera.scale;
        let (area, obj) = match typing.label {
            Label::Title => return None,
            Label::Object(id) => (e.last_place(id), e.paper.scene.objects.get(&id)),
            Label::New(at) => (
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
        let field = Textarea::new("label", &typing.words, "Text")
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
            drawing::text_box(kind, e.lens.camera.screen(area.origin), area, s)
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
    fn notice(&self, k: &Kit, cx: Cx) -> Option<Stateful<Div>> {
        let e = &self.editor;
        let mut strip = island(&k.t)
            .id("sketch-notice")
            .max_w_full()
            .max_h(widths::LABEL)
            .overflow_y_scroll()
            .flex_wrap()
            .px(space::SM)
            .gap(space::SM)
            .text_size(design::text::CAPTION);
        let touch = k.l.touch && self.editable();
        let update = touch && !self.session.cancel;
        let hint = touch
            && matches!(
                e.hand.tool,
                Tool::Draw(Kind::Stroke) | Tool::Hand | Tool::Erase
            );
        strip = if let Some((_, text)) = &self.elsewhere {
            strip.child(self.elsewhere_line(text, k, cx))
        } else if let Some((what, why)) = self.unread() {
            strip.child(why.to_owned()).child(k.retry(what, cx))
        } else if let Some((_, err)) = e.rejected.last() {
            strip = strip.child(div().text_color(k.t.danger).child(err.clone()));
            if let Some((_, text)) = self.conflict() {
                strip = strip.child(text).child(k.button(
                    "reedit",
                    "Edit again",
                    self.editable(),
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
                &k.t,
            ))
        } else if let Some(notice) = &e.notice {
            strip
                .child(notice.words(self.accounts.names()))
                .child(k.icon("x", "Dismiss", true, cx, |v, _| v.editor.notice = None))
        } else if e.question.opened.is_some() {
            strip
                .child(k.button("chat", "Open conversation", true, cx, Self::open_chat))
                .child(k.icon("x", "Dismiss", true, cx, |v, _| {
                    v.editor.question.opened = None
                }))
        } else if e.hand.join.is_some() {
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
mod walk;
pub(crate) use walk::Walks;

#[derive(Default)]
pub(crate) struct Aloud {
    notice: design::Told,
    stands: design::Told,
    question: design::Told,
    shelf: design::Told,
}
