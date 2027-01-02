//! The board fills the view and its controls float over it where tldraw keeps them. The same paper
//! is framed in Pages and in a window; only the explicit inline editor takes input.
use crate::shortcuts::{DUPLICATE, WHOLE, ZOOM_IN, ZOOM_OUT};
use crate::{drawing::ink, gesture::TOOLS, *};
use design::{Further, Nav, WidthClass, fonts, space, widths};
use sketch_contract::Color;
use view::wire::{ElementIdWire, WidgetCommand};
use view::{Div, Rems, Stateful};

#[derive(Clone, Copy)]
struct Kit {
    t: Theme,
    l: design::Ladder,
    rem: Pixels,
    compact: bool,
    /// Whether the pane is too narrow for the toolbar beside what stands at its left.
    is_narrow: bool,
    pick: Hsla,
    is_drawing: bool,
}
type Cx<'a, 'b> = &'a mut Context<'b, Sketches>;
#[derive(Clone, Copy)]
enum Press {
    Choice(bool),
    Act(bool),
    Opens(bool),
    Drops(bool),
}
impl Kit {
    fn over_the_paper<E: InteractiveElement>(&self, control: E) -> E {
        match self.is_drawing {
            true => control,
            false => control.block_mouse_except_scroll(),
        }
    }
    fn island(&self) -> Div {
        self.over_the_paper(row())
            .gap(space::XXS)
            .p(space::XXS)
            .bg(self.t.background)
            .border_1()
            .border_color(self.t.border)
            .rounded(design::rem(5.))
    }
    /// How high an island of buttons is.
    fn tall(&self) -> Rems {
        self.l.hit + space::XXS * 2. + space::HAIR
    }
    /// How high what stands at the foot of a wide pane is.
    fn foot(&self) -> Rems {
        match self.is_narrow {
            true => self.tall() * 2. + space::XXS,
            false => self.tall(),
        }
    }
    fn covers_the_top(&self) -> Pixels {
        match self.compact {
            true => px(0.),
            false => (space::SM + self.tall() + space::XXS).to_pixels(self.rem),
        }
    }
    fn rule(&self) -> Div {
        div().w(px(1.)).h(self.l.icon).bg(self.t.border)
    }
    fn letters(&self, said: &'static str) -> AnyElement {
        let letters = div().font_weight(self.t.strong).child(said);
        letters.into_any_element()
    }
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
    fn switch(
        &self,
        id: &'static str,
        name: &str,
        on: bool,
        cx: Cx,
        turn: impl Fn(&mut Sketches, Cx) + 'static,
    ) -> AnyElement {
        let tap = cx.listener(move |v: &mut Sketches, pressed: &ClickEvent, w, cx| {
            v.presses(pressed, w, cx, &turn)
        });
        design::button(id, name.to_owned(), &self.l, &self.t, tap)
            .checked(on)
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
    fn copies(&self, answer: Option<design::Answered>, cx: Cx) -> AnyElement {
        let tap = cx.listener(|v: &mut Sketches, pressed: &ClickEvent, w, cx| {
            v.presses(pressed, w, cx, |v, cx| {
                v.copy();
                v.answers.give(COPY, cx);
            })
        });
        design::button(COPY, say!(copy), &self.l, &self.t, tap)
            .result(say!(copied), answer)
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
        let b = design::icon_button(id, glyph, name.to_owned(), &self.l, &self.t, tap)
            .told_on_hover()
            .rounded(design::rem(5.));
        let is_on = matches!(press, Press::Choice(true) | Press::Opens(true));
        let b = b.when(is_on, |b| b.bg(self.t.accent_soft));
        match press {
            Press::Choice(is_on) => b.toggled(is_on).into_any_element(),
            Press::Opens(is_open) => b.opened(is_open).into_any_element(),
            Press::Drops(is_open) => b.drops(is_open).into_any_element(),
            Press::Act(enabled) => b.enabled(enabled).into_any_element(),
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
        design::button("create", say!(new_board), &self.l, &self.t, tap)
            .enabled(view.can_create() | is_on_its_way)
            .busy(is_on_its_way)
            .small()
            .into_any_element()
    }
    fn retry(&self, what: Unread, cx: Cx) -> AnyElement {
        self.button("retry", say!(retry), true, cx, move |v, cx| {
            v.read_again(what, cx)
        })
    }
    fn tools(&self, e: &Editor, more: bool, cx: Cx) -> Div {
        let mut strip = row().gap(space::XXS).justify_center();
        if more {
            strip = strip.flex_wrap();
        }
        for &(tool, icon, shortcut) in TOOLS {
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
            let name = shortcut.tip(shortcut.called(), cx);
            let button = design::icon_button(
                format!("tool-{icon}"),
                design::icon(icon, self.l.icon),
                name,
                &self.l,
                &self.t,
                tap,
            )
            .told_on_hover()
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
const COPY_LINK: &str = "control-link";
const BOARD_MENU: &str = "control-ellipsis";
const ASK: &str = "message-circle";
const COPY: &str = "copy";

/// The narrowest pane that holds the toolbar beside what stands at its left.
const BOTH_BESIDE: f64 = 640.;

fn row() -> Div {
    div().flex().items_center()
}
fn column() -> Div {
    div().flex().flex_col().gap(space::SM)
}
/// `field`, which starts its words at its left, in the middle with them: as wide and as high as they
/// are, with room for the letter that is typed next.
#[expect(
    clippy::disallowed_methods,
    reason = "whoever draws on the board chooses how large its words are"
)]
fn around_its_words(words: &str, size: f32, field: Textarea) -> Div {
    let next = px(1.5 * size);
    let high = px(size * drawing::LINE);
    let lines = || {
        let lines = words.split('\n').map(|line| line.to_owned());
        lines.map(|line| div().min_h(high).child(line))
    };
    let wide = div().h(px(0.)).pr(next).whitespace_nowrap();
    let said = div().invisible().text_size(px(size)).line_height(high);
    let said = said.child(wide.children(lines())).children(lines());
    let field = div().absolute().inset_0().child(field);
    let held = div().relative().flex_none().max_w_full();
    let held = held.child(said).child(field);
    let middle = div().w_full().flex().justify_center();
    middle.child(div().w(next)).child(held)
}
fn slides(id: &'static str, tools: Div, k: &Kit) -> Stateful<Div> {
    k.island()
        .id(id)
        .max_w_full()
        .overflow_x_scroll()
        .child(tools.flex_none())
}
impl Render for Sketches {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.kit(w, cx);
        let page = self.page(&kit, w, cx);
        self.under_a_menu(page, &kit, cx)
    }
}
impl Sketches {
    fn kit(&self, w: &Window, cx: Cx) -> Kit {
        let t = *cx.global::<Theme>();
        let rem = w.rem_size();
        let (compact, is_narrow) = cx.measure(move |size| {
            let is_compact = design::width_class(size.width, rem) == WidthClass::Compact;
            (
                is_compact,
                size.width < design::rem(BOTH_BESIDE).to_pixels(rem),
            )
        });
        Kit {
            t,
            l: w.ladder(),
            rem,
            compact,
            is_narrow,
            pick: ink(&t, Color::Blue),
            is_drawing: self.editor.hand.gesture.is_some(),
        }
    }
    fn page(&self, kit: &Kit, w: &Window, cx: Cx) -> AnyElement {
        let pane = self.pane(kit, w, cx);
        let fills_a_phone = w.touch() && !self.session.inline;
        if !fills_a_phone {
            return pane.into_any_element();
        }
        let (theme, ladder) = (kit.t, kit.l);
        if self.session.route.board.is_none() {
            return design::page("sketch-page", say!(my_boards), Nav::Child, &ladder, &theme)
                .child(pane)
                .into_any_element();
        }
        let board = self.editor.head.as_ref().map(|head| title(&head.board));
        let name = board.unwrap_or_else(|| say!(sketch).to_owned());
        let back = cx.listener(|v: &mut Sketches, _: &ClickEvent, _, cx| v.leave_board(cx));
        let rename = self.editable().then(|| {
            let start = cx.listener(|v: &mut Sketches, pressed: &ClickEvent, w, cx| {
                v.presses(pressed, w, cx, |v, cx| v.label(Label::Title, cx))
            });
            let glyph = design::icon("pencil", ladder.icon);
            design::icon_button("title", glyph, say!(rename_board), &ladder, &theme, start)
        });
        let nav = match self.visits.landed_on(1) {
            true => {
                let show =
                    cx.listener(|v: &mut Sketches, _: &ClickEvent, _, cx| v.show_my_boards(cx));
                Nav::landed(1, back, say!(my_boards), show)
            }
            false => Nav::back(1, back),
        };
        design::page("sketch-page", name, nav, &ladder, &theme)
            .when_some(rename, |page, rename| page.trailing(rename))
            .child(pane)
            .into_any_element()
    }
    fn pane(&self, k: &Kit, w: &Window, cx: Cx) -> Stateful<Div> {
        let (t, compact) = (k.t, k.compact);
        let root = div()
            .id("sketch")
            .role(Role::Group)
            .aria_label(say!(sketch));
        let root = self
            .keys_owed
            .ends_at_an_act(root, |v| &mut v.keys_owed, cx)
            .size_full()
            .relative()
            .bg(t.background)
            .text_color(t.foreground)
            .text_type(design::text::BODY)
            .overflow_hidden();
        if self.session.route.board.is_none() {
            let told = self
                .told
                .shelf
                .tells("sketch-shelf-told", self.shelf_said(), cx);
            return root.child(self.shelf(k, cx)).child(told);
        }
        let notice = self.notice_said();
        let root = root.child(self.told.notice.tells("sketch-notice-told", notice, cx));
        let covered = k.covers_the_top();
        let measured = cx.listener(move |v: &mut Sketches, b: &Bounds<Pixels>, _, cx| {
            let e = &mut v.editor;
            let is_resized = e.lens.placed(Sheet::of(b).under(covered), &e.paper.scene);
            let reading = v.session.inline && !e.inline_edit;
            if is_resized && reading && e.lens.is_set() {
                e.fit_to(None);
            }
            if is_resized {
                cx.notify();
            }
        });
        let sheet = |paper: Stateful<Div>| {
            sensor("paper-bounds", paper)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_bounds(measured)
        };
        let unopened = self.editor.head.is_none();
        let nothing_drawn = self.editor.paper.scene.objects.is_empty();
        if unopened & (nothing_drawn | !self.editor.lens.is_set()) {
            let board = &self.editor.board;
            let is_refused = board.failed().is_some();
            let refusal = match board.is_missing() {
                true => Some(say!(board_not_found)),
                false => board.failed(),
            };
            let Some(why) = refusal else {
                let opening = design::reading("opening", say!(opening_drawing), &k.t);
                let middle = div().id("unopened").size_full().flex();
                let middle = middle.items_center().justify_center();
                return root.child(sheet(middle.child(opening)));
            };
            let mut empty = column()
                .id("unopened")
                .size_full()
                .p(space::BLOCK)
                .child(why.to_owned());
            if is_refused {
                empty = empty.child(k.retry(Unread::Board, cx));
            }
            let boards = k.button("list", say!(my_boards), true, cx, |v, cx| {
                v.show_my_boards(cx)
            });
            return root.child(sheet(empty.child(boards)));
        }
        let readonly = !self.editable();
        let e = &self.editor;
        let drawing = div()
            .id("paper")
            .role(Role::Group)
            .aria_label(e.paper_said())
            .aria_description(say!(enter_finds_object_or_edits))
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor(e.cursor())
            .children(e.paint(&t, cx));
        let root = root.child(sheet(self.interactive(drawing, w.touch(), cx)));
        if readonly {
            let mut body = root;
            if self.offers_editing() {
                body = body.child(div().absolute().right(space::SM).bottom(space::SM).child(
                    k.button("edit", say!(edit_here), true, cx, |v, _| {
                        v.editor.inline_edit = true
                    }),
                ));
            }
            return body.children(self.notice(k, cx).map(|strip| {
                div()
                    .absolute()
                    .left(space::SM)
                    .bottom(space::SM)
                    .child(strip)
            }));
        }
        let stands = Some(design::Said::polite(self.editor.stands_said()));
        let fault = self.editor.question.fault.clone().map(design::Said::alert);
        let hides_the_corner = compact & self.editor.panel.name().is_some();
        let shows_a_panel = match self.editor.panel {
            Panel::None | Panel::Text(_) => false,
            Panel::Style(_) | Panel::More(_) => compact,
            _ => true,
        };
        let panel = shows_a_panel.then(|| self.panel(k, cx));
        let beside = match compact {
            true => None,
            false => self.beside(k, cx),
        };
        let (over_the_tools, at_the_side) = match compact {
            true => (panel, None),
            false => (None, panel),
        };
        let mut root = root
            .child(self.told.stands.tells("sketch-stands-told", stands, cx))
            .child(self.told.question.tells("sketch-question-told", fault, cx))
            .children(beside)
            .children(self.bar(k, cx))
            .children((!hides_the_corner).then(|| self.corner(k, cx)))
            .child(self.bottom(over_the_tools, k, cx))
            .children(self.text_editor(k, cx));
        if !compact {
            root = root.children(self.notice(k, cx).map(|strip| {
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
        root.children(at_the_side.map(|panel| {
            div()
                .absolute()
                .top(space::SM)
                .bottom(space::SM)
                .right(space::SM)
                .w(widths::SIDE)
                .flex()
                .flex_col()
                .justify_center()
                .child(panel)
        }))
    }
}
impl Sketches {
    pub(super) fn focus_editor(&self, w: &mut Window) {
        let typing = !self.editor.question.locked() && self.editor.question.choosing.is_none();
        if self.editable() {
            match self.editor.panel {
                Panel::Text(ref typing) => {
                    w.focus("label");
                    if typing.is_a_name_as_it_stands() {
                        let target = vec![ElementIdWire::Name("label".into())];
                        w.dispatch(WidgetCommand::SelectAll { target });
                    }
                }
                Panel::Ask if typing => w.focus("question"),
                Panel::None => w.focus("paper"),
                _ => {}
            }
        }
    }
    fn reversals(&self, k: &Kit, cx: Cx) -> [AnyElement; 2] {
        let ways = [
            (false, "undo-2", cx.tip(say!(undo), "secondary-z")),
            (true, "redo-2", cx.tip(say!(redo), "secondary-shift-z")),
        ];
        ways.map(|(is_redo, glyph, name)| {
            let can = self.editor.can_reverse(is_redo);
            let reverses = move |v: &mut Self, cx: Cx| v.reverse(is_redo, cx);
            k.icon(glyph, &name, can, cx, reverses)
        })
    }
    fn actions(&self, k: &Kit, cx: Cx) -> Div {
        let has = !self.editor.selected.is_empty();
        row()
            .gap(space::XXS)
            .children(self.reversals(k, cx))
            .child(k.icon("trash", say!(delete), has, cx, |v, cx| v.erase(cx)))
            .child(k.icon(
                "copy",
                &DUPLICATE.tip(say!(duplicate), cx),
                has,
                cx,
                Self::duplicate,
            ))
            .child(self.drops(BOARD_MENU, Whose::Board, k, cx))
    }
    /// What stands at the top left: the way out of a board edited in a page, and its name while it is
    /// typed. A window says the name itself.
    fn bar(&self, k: &Kit, cx: Cx) -> Option<Div> {
        let e = &self.editor;
        let renaming = e.panel.name();
        let is_shown = renaming.is_some() | self.session.inline;
        if !is_shown {
            return None;
        }
        let mut bar = k.island();
        if self.session.inline {
            bar = bar.child(k.button("finish", say!(finish_editing), true, cx, |v, _| {
                let e = &mut v.editor;
                e.cancel();
                e.inline_edit = false;
                e.fit_to(None);
                e.panel = Panel::None;
            }));
        }
        if let Some(typing) = renaming {
            bar = bar.child(Self::name_field(typing, k, cx));
        } else {
            let name = e.head.as_ref().map(|h| title(&h.board)).unwrap_or_default();
            bar = bar.child(div().max_w(widths::SIDE).overflow_hidden().child(k.button(
                "title",
                name,
                true,
                cx,
                |v, cx| v.label(Label::Title, cx),
            )));
        }
        let top = div().absolute().top(space::SM).left(space::SM).flex();
        let top = top.when(k.compact, |top| top.right(space::SM));
        Some(top.child(bar))
    }
    fn corner(&self, k: &Kit, cx: Cx) -> Div {
        let answer = self.answers.of(COPY_LINK, cx);
        let stands_alone = self.session.inline | k.l.touch;
        let share = stands_alone.then(|| {
            k.press(
                COPY_LINK.into(),
                design::done_icon("link", say!(board_link_copied), answer, k.l.icon, &k.t),
                say!(copy_board_link),
                Press::Act(true),
                cx,
                Self::share,
            )
        });
        let ask = self.questions.program().is_some().then(|| {
            let opens = cx.listener(|v: &mut Self, pressed: &ClickEvent, w, cx| {
                v.presses(pressed, w, cx, Self::compose)
            });
            let is_open = matches!(self.editor.panel, Panel::Ask);
            design::header_action("ask", ASK, say!(ask_the_agent), &k.l, &k.t, opens)
                .keep_label()
                .opened(is_open)
        });
        let corner = k.over_the_paper(row()).gap(space::XXS);
        let corner = corner.bg(k.t.background).rounded(design::rem(5.));
        div()
            .absolute()
            .top(space::SM)
            .right(space::SM)
            .child(corner.children(share).children(ask))
    }
    fn share(&mut self, cx: Cx) {
        if let Some(link) = self.session.link_here() {
            design::copies(link, COPY_LINK, |view| &mut view.answers, cx);
        }
    }
    fn bottom(&self, panel: Option<AnyElement>, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let mut tools = k.tools(e, false, cx);
        if k.compact {
            tools = tools.child(k.icon("palette", say!(styles), true, cx, |v, _| {
                v.editor.panel = match v.editor.panel {
                    Panel::Style(_) => Panel::None,
                    _ => Panel::Style(Part::Color),
                }
            }));
        }
        let toolbar = slides("sketch-tools", tools, k);
        let toolbar = row().flex_none().justify_center().child(toolbar);
        let dock = div()
            .absolute()
            .bottom(space::SM)
            .left(space::SM)
            .right(space::SM)
            .flex()
            .flex_col()
            .gap(space::XXS);
        if k.compact {
            let actions = slides("sketch-actions", self.actions(k, cx), k);
            return dock
                .top(space::SM)
                .justify_end()
                .children(panel)
                .children(self.notice(k, cx).map(|notice| notice.flex_none()))
                .child(row().flex_none().child(actions))
                .child(toolbar);
        }
        let left = k
            .island()
            .children(self.reversals(k, cx))
            .child(k.rule())
            .child(k.icon(
                "zoom-out",
                &ZOOM_OUT.tip(say!(zoom_out), cx),
                true,
                cx,
                |v, _| v.editor.lens.zoom(0.5),
            ))
            .child(k.button(
                "scale",
                format!("{:.0}%", e.lens.camera.scale * 100.),
                true,
                cx,
                |v, _| v.editor.lens.zoom(v.editor.lens.camera.scale.recip()),
            ))
            .child(k.icon(
                "zoom-in",
                &ZOOM_IN.tip(say!(zoom_in), cx),
                true,
                cx,
                |v, _| v.editor.lens.zoom(2.),
            ))
            .child(k.icon(
                "maximize",
                &WHOLE.tip(say!(zoom_to_fit), cx),
                true,
                cx,
                |v, _| v.editor.fit_to(None),
            ))
            .child(self.drops(BOARD_MENU, Whose::Board, k, cx));
        if k.is_narrow {
            return dock.child(row().child(left)).child(toolbar);
        }
        let side = || div().flex_1().flex();
        let foot = row().gap(space::XXS).child(side().child(left));
        dock.child(foot.child(toolbar).child(side()))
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
                    height: e.default_size()[1].max(typing.high.unwrap_or_default()),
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
        #[expect(
            clippy::disallowed_methods,
            reason = "whoever draws on the board chooses how large its words are"
        )]
        let field = Textarea::new("label", &typing.words, say!(text))
            .caret_only()
            .w_full()
            .text_size(px(size))
            .line_height(px(size * drawing::LINE))
            .text_color(pen);
        let field = match kind {
            Kind::Text => field.into_any_element(),
            _ => around_its_words(&typing.words.text(), size, field).into_any_element(),
        };
        let measured = cx.listener(move |v: &mut Self, words: &Bounds<Pixels>, _, cx| {
            if v.editor.words_are(f32::from(words.size.height) / s) {
                cx.notify();
            }
        });
        let measure = design::lies("typed-words").on_bounds(measured);
        let field = div().relative().w_full().flex_none().child(field);
        let field = field.child(measure);
        let place = drawing::text_box(kind, e.lens.camera.screen(area.origin), area, s)
            .font_family(obj.map_or(fonts::FAMILY_UI, drawing::text_family));
        Some(
            k.over_the_paper(place)
                .id("text-editor")
                .role(Role::Group)
                .aria_label(say!(edit_text))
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
    fn name_field(typing: &Typing, k: &Kit, cx: Cx) -> Stateful<Div> {
        let named = cx.listener(|v: &mut Self, _: &(), w, cx| {
            v.finish_text(cx);
            w.focus("paper");
        });
        let leaves = cx.listener(|v: &mut Self, key: &KeyDownEvent, w, cx| {
            if key.keystroke.key.as_str() == "escape" {
                v.close();
                w.focus("paper");
                cx.notify();
            }
        });
        let field = Input::new("label", &typing.words, say!(board_name)).on_submit(named);
        div()
            .id("board-name")
            .role(Role::Group)
            .aria_label(say!(renaming_board))
            .on_key_down(leaves)
            .w(widths::SIDE)
            .min_w_0()
            .child(design::field(field, &k.l, &k.t))
    }
    /// A change that was not saved on a board that is not shown stays said: nothing else here tells
    /// of it.
    fn elsewhere_line(&self, (board, text): &Elsewhere, k: &Kit, cx: Cx) -> AnyElement {
        let line = row()
            .flex_wrap()
            .gap(space::SM)
            .child(div().text_color(k.t.danger).child(text.clone()))
            .child(k.icon("x", say!(dismiss), true, cx, |v, _| v.elsewhere = None));
        if board.is_some() {
            return line.into_any_element();
        }
        let goes = cx.listener(|v: &mut Sketches, _: &(), _, cx| {
            v.elsewhere = None;
            cx.notify();
        });
        design::goes_once_read(text.clone(), line, goes).into_any_element()
    }
    fn notice_line(&self, notice: &Notice, cx: Cx) -> AnyElement {
        let words = notice.words(self.accounts.names());
        match notice {
            Notice::Said(_) => {
                let goes = cx.listener(|v: &mut Sketches, _: &(), _, cx| {
                    v.editor.notice = None;
                    cx.notify();
                });
                design::goes_once_read(words.clone(), words, goes).into_any_element()
            }
            Notice::Change { .. } => words.into_any_element(),
        }
    }
    fn notice(&self, k: &Kit, cx: Cx) -> Option<Stateful<Div>> {
        let e = &self.editor;
        let mut strip = k
            .island()
            .id("sketch-notice")
            .max_w_full()
            .max_h(widths::LABEL)
            .overflow_y_scroll()
            .flex_wrap()
            .px(space::SM)
            .gap(space::SM)
            .text_type(design::text::SECONDARY);
        let touch = k.l.touch && self.editable();
        let update = touch && !self.session.cancel;
        let hint = touch
            && matches!(
                e.hand.tool,
                Tool::Draw(Kind::Stroke) | Tool::Hand | Tool::Erase
            );
        strip = if let Some(elsewhere) = &self.elsewhere {
            strip.child(self.elsewhere_line(elsewhere, k, cx))
        } else if let Some((what, why)) = self.unread() {
            strip.child(why).child(k.retry(what, cx))
        } else if let Some((_, err)) = e.rejected.last() {
            strip = strip.child(div().text_color(k.t.danger).child(err.clone()));
            if let Some((_, text)) = self.conflict() {
                strip = strip.child(text).child(k.button(
                    "reedit",
                    say!(edit_again),
                    self.editable(),
                    cx,
                    Self::reedit,
                ));
            }
            strip.child(k.button("discard", say!(discard), true, cx, |v, _| {
                v.editor.rejected.pop();
            }))
        } else if !e.paper.pending.is_empty() {
            strip.child(design::spinner_after(
                div().id("saving").child(say!(saving)),
                &k.t,
            ))
        } else if let Some(notice) = &e.notice {
            strip.child(self.notice_line(notice, cx)).child(k.icon(
                "x",
                say!(dismiss),
                true,
                cx,
                |v, _| v.editor.notice = None,
            ))
        } else if e.question.opened.is_some() {
            strip
                .child(k.button("chat", say!(open_conversation), true, cx, Self::open_chat))
                .child(k.icon("x", say!(dismiss), true, cx, |v, _| {
                    v.editor.question.opened = None
                }))
        } else if e.hand.join.is_some() {
            strip.child(say!(choose_other_end))
        } else if update {
            strip.child(say!(update_app_for_freehand_drawing))
        } else if hint {
            strip.child(say!(press_and_hold_then_drag))
        } else {
            return None;
        };
        Some(strip)
    }
}
mod acts;
mod beside;
mod panel;
mod shelf;
mod walk;
pub(crate) use acts::{Menu, Whose};
pub(crate) use beside::{CHOICES, Part};
pub(crate) use walk::Walks;

#[derive(Default)]
pub(crate) struct Aloud {
    notice: design::Told,
    stands: design::Told,
    question: design::Told,
    shelf: design::Told,
}
