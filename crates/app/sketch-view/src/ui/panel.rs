//! The style panel in tldraw's order, the More menu, Quickchat and the history of this board.
use super::*;
use crate::agent::AGENT;
use crate::drawing::{dash_glyph, fill_glyph};
use design::{PickerList, fonts};
use sketch_contract::{Dash, Field, Font, Object, Shade};

const INKS: [(Color, Words); 12] = [
    (Color::Ink, crate::sentences::black),
    (Color::Gray, crate::sentences::grey),
    (Color::Purple, crate::sentences::violet),
    (Color::Red, crate::sentences::red),
    (Color::Green, crate::sentences::green),
    (Color::Ochre, crate::sentences::yellow),
    (Color::LightViolet, crate::sentences::light_violet),
    (Color::Blue, crate::sentences::blue),
    (Color::LightBlue, crate::sentences::light_blue),
    (Color::Orange, crate::sentences::orange),
    (Color::LightGreen, crate::sentences::light_green),
    (Color::LightRed, crate::sentences::light_red),
];
const FILLS: [(Option<Shade>, Words); 4] = [
    (None, crate::sentences::no_fill),
    (Some(Shade::Semi), crate::sentences::semi_fill),
    (Some(Shade::Solid), crate::sentences::solid_fill),
    (Some(Shade::Pattern), crate::sentences::pattern_fill),
];
const DASHES: [(Dash, Words); 4] = [
    (Dash::Draw, crate::sentences::draw),
    (Dash::Dashed, crate::sentences::dashed),
    (Dash::Dotted, crate::sentences::dotted),
    (Dash::Solid, crate::sentences::solid),
];
const SIZES: [&str; 4] = ["S", "M", "L", "XL"];
const FONTS: [(Font, Words, &str); 2] = [
    (Font::Sans, crate::sentences::sans, fonts::FAMILY_UI),
    (Font::Mono, crate::sentences::mono, fonts::FAMILY_MONO),
];

impl Sketches {
    fn first(&self) -> Option<&Object> {
        let e = &self.editor;
        e.selected
            .iter()
            .find_map(|id| e.paper.scene.objects.get(id))
    }
    fn current(&self, field: Field) -> Option<Value> {
        if let Some(o) = self.first() {
            return match field {
                Field::Dash => Some(Value::Dash(o.dash())),
                _ => o.value(field).cloned(),
            };
        }
        self.editor
            .style
            .iter()
            .find(|v| v.field() == field)
            .cloned()
    }
    pub(super) fn styles(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let scene = &e.paper.scene;
        let affects = |test: fn(Kind) -> bool| match e.hand.tool {
            Tool::Draw(kind) => test(kind),
            _ if e.selected.is_empty() => true,
            _ => e
                .selected
                .iter()
                .any(|id| scene.objects.get(id).is_some_and(|o| test(o.kind))),
        };
        let color = match self.current(Field::Color) {
            Some(Value::Color(c)) => c,
            _ => Color::Ink,
        };
        let mut grid = div().flex().flex_col().gap(space::XXS);
        for four in INKS.chunks(4) {
            let mut line = row().gap(space::XXS);
            for &(c, name) in four {
                let dot = div().size(k.l.icon).rounded_full().bg(ink(&k.t, c));
                line = line.child(k.press(
                    format!("color-{c:?}"),
                    dot,
                    name.said(),
                    Press::Choice(c == color),
                    cx,
                    move |v, cx| v.style(vec![Value::Color(c)], cx),
                ));
            }
            grid = grid.child(line);
        }
        let mut pane = div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .p(space::XXS)
            .bg(k.t.background)
            .border_1()
            .border_color(k.t.border)
            .rounded(design::rem(5.))
            .child(grid);
        let pen = ink(&k.t, color);
        if affects(|kind| kind.anchor() && kind != Kind::Text) {
            let shade = match (self.current(Field::Fill), self.current(Field::Shade)) {
                (Some(Value::Fill(Some(_))), Some(Value::Shade(s))) => Some(s),
                (Some(Value::Fill(Some(_))), _) => Some(Shade::Semi),
                _ => None,
            };
            let mut fills = row().gap(space::XXS);
            for (choice, name) in FILLS {
                let values = match choice {
                    None => vec![Value::Fill(None)],
                    Some(s) => vec![Value::Fill(Some(color)), Value::Shade(s)],
                };
                fills = fills.child(k.press(
                    format!("fill-{}", name.english()),
                    fill_glyph(&k.t, pen, choice),
                    name.said(),
                    Press::Choice(choice == shade),
                    cx,
                    move |v, cx| v.style(values.clone(), cx),
                ));
            }
            pane = pane.child(fills);
        }
        if affects(|kind| kind != Kind::Text) {
            let dash = match self.current(Field::Dash) {
                Some(Value::Dash(d)) => d,
                _ => Dash::Draw,
            };
            let mut dashes = row().gap(space::XXS);
            for (choice, name) in DASHES {
                dashes = dashes.child(k.press(
                    format!("dash-{}", name.english()),
                    dash_glyph(k.t.foreground, choice),
                    name.said(),
                    Press::Choice(choice == dash),
                    cx,
                    move |v, cx| v.style(vec![Value::Dash(choice)], cx),
                ));
            }
            pane = pane.child(dashes);
        }
        let step = match self.current(Field::Weight) {
            Some(Value::Weight(n)) => n.clamp(1, 4),
            _ => 1,
        };
        let mut sizes = row().gap(space::XXS);
        for (i, name) in SIZES.iter().enumerate() {
            let n = i as u32 + 1;
            sizes = sizes.child(k.press(
                format!("size-{name}"),
                div().font_weight(k.t.strong).child(*name),
                &say!(size_name, name),
                Press::Choice(n == step),
                cx,
                move |v, cx| v.style(vec![Value::Weight(n), Value::Size(n)], cx),
            ));
        }
        pane = pane.child(sizes);
        if affects(|kind| kind != Kind::Stroke) {
            let font = match self.current(Field::Font) {
                Some(Value::Font(Font::Mono)) => Font::Mono,
                _ => Font::Sans,
            };
            let mut faces = row().gap(space::XXS);
            for (choice, name, family) in FONTS {
                faces = faces.child(k.press(
                    format!("font-{}", name.english()),
                    div().font_family(family).child(say!(aa)),
                    name.said(),
                    Press::Choice(choice == font),
                    cx,
                    move |v, cx| v.style(vec![Value::Font(choice)], cx),
                ));
            }
            pane = pane.child(faces);
        }
        pane
    }
    pub(super) fn panel(&self, k: &Kit, cx: Cx) -> AnyElement {
        let e = &self.editor;
        let name = match e.panel {
            Panel::Ask => say!(ask_agent),
            Panel::Style => say!(styles),
            Panel::History(_) => say!(changes),
            Panel::More => say!(more),
            Panel::Objects => say!(find_object),
            Panel::Ends if e.hand.join.is_some() => say!(connect_to),
            Panel::Ends => say!(connect_from),
            Panel::Text(_) | Panel::None => "",
        };
        let close = cx.listener(|v: &mut Self, _: &ClickEvent, w, cx| {
            v.close();
            v.focus_editor(w);
            cx.notify();
        });
        let header = row()
            .flex_wrap()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .flex_basis(design::rem(128.))
                    .min_w_0()
                    .font_weight(k.t.strong)
                    .text_type(design::text::TITLE)
                    .child(name),
            )
            .child(design::icon_button(
                "dismiss",
                design::icon("x", k.l.icon),
                say!(close),
                &k.l,
                &k.t,
                close,
            ));
        let body = match &e.panel {
            Panel::Ask => self.question_panel(k, cx),
            Panel::Style => self.styles(k, cx),
            Panel::History(history) => self.changes(history, k, cx),
            Panel::More => self.more(k, cx),
            Panel::Objects | Panel::Ends => self.objects(name, k, cx),
            Panel::Text(_) | Panel::None => column(),
        };
        k.over_the_paper(div())
            .id("properties")
            .role(Role::Group)
            .aria_label(name)
            .on_key_down(cx.listener(|v: &mut Self, key: &KeyDownEvent, w, cx| {
                if key.keystroke.key.as_str() == "escape" {
                    v.close();
                    v.focus_editor(w);
                    cx.notify();
                }
            }))
            .min_h_0()
            .max_h_full()
            .flex()
            .flex_col()
            .p(space::BLOCK)
            .gap(space::SM)
            .bg(k.t.background)
            .border_1()
            .border_color(k.t.border)
            .rounded(design::rem(5.))
            .child(header)
            .child(
                div()
                    .id("panel-body")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .into_any_element()
    }
    fn objects(&self, name: &'static str, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let read = (
            name,
            e.paper.scene.last_change,
            e.joins_from(),
            e.selected.clone(),
            self.walks.objects.stand(),
        );
        let kit = *k;
        let list = cx.memo("objects", read, move |v, _, cx| {
            v.objects_listed(name, &kit, cx)
        });
        column().h(widths::SIDE).child(list)
    }
    fn objects_listed(&self, name: &'static str, k: &Kit, cx: Cx) -> view::Stateful<Div> {
        let ids = self.editor.listed();
        let walk = &self.walks.objects;
        let (list, made) = k.walked((keys::OBJECTS, name), walk, &ids, cx);
        let met = (0..ids.len()).find(|at| made.met(*at).is_some());
        let met = met.map(|at| ids[at]);
        let adds = cx.listener(move |v: &mut Self, event: &KeyDownEvent, _, cx| {
            let key = &event.keystroke;
            let is_a_press = matches!(key.key.as_str(), "enter" | "space");
            if let Some(id) = met.filter(|_| is_a_press & key.modifiers.shift) {
                v.adds(id, cx)
            }
        });
        let list = match self.editor.panel {
            Panel::Objects => list
                .on_key_down(adds)
                .aria_description(say!(enter_chooses_one_shift_and)),
            _ => list,
        };
        let (kit, count) = (*k, ids.len());
        let draw = cx.processor(move |v: &mut Self, range: std::ops::Range<usize>, _, _| {
            let e = &v.editor;
            let shown = range.filter_map(|at| Some((at, *ids.get(at)?)));
            let lines = shown.filter_map(|(at, id)| {
                let o = e.paper.scene.objects.get(&id)?;
                let words = kit.named(said::listed(o));
                let said = e.listed_said(id);
                let line = kit.line(&made, at, format!("find-{id}"), said, |row| {
                    row.px(space::SM).child(words)
                });
                Some(line)
            });
            lines.collect::<Vec<_>>()
        });
        let lines = uniform_list("objects-shown", count, draw);
        let list = list.flex_1().min_h_0().flex().flex_col();
        list.child(lines.flex_1().track_scroll(&walk.scroll))
    }
    pub(crate) fn close(&mut self) {
        let e = &mut self.editor;
        e.question.queued = false;
        if matches!(e.panel, Panel::Ends) {
            e.hand.join = None;
        }
        e.panel = Panel::None;
    }
    fn more(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let scene = &e.paper.scene;
        let has = !e.selected.is_empty();
        let single = e.selected.len() == 1;
        let fits = k.compact & !has & !scene.objects.is_empty();
        let zooms = match fits {
            true => say!(zoom_to_fit),
            false => say!(zoom_to_selection),
        };
        let mut pane = column();
        if k.compact {
            pane = pane.child(k.tools(e, true, cx));
        }
        pane = pane
            .child(k.button("history", say!(changes), true, cx, |v, cx| v.history(cx)))
            .child(k.switch(
                "lock",
                &shortcuts::KEEP.tip(say!(release_tool_after_drawing), cx),
                !e.hand.locked,
                cx,
                |v, _| v.editor.hand.locked = !v.editor.hand.locked,
            ))
            .child(
                k.switch("multi", say!(select_multiple), e.hand.multi, cx, |v, _| {
                    v.editor.hand.multi = !v.editor.hand.multi;
                    v.editor.select_tool(Tool::Select);
                }),
            )
            .child(k.button(
                "find",
                say!(find_object),
                !scene.objects.is_empty(),
                cx,
                |v, _| v.editor.panel = Panel::Objects,
            ))
            .child(k.button("focus", zooms, has | fits, cx, |v, _| {
                let e = &mut v.editor;
                e.fit_to(e.paper.scene.covering(&e.selected));
                e.panel = Panel::None;
            }))
            .child(k.copies(has, self.answers.of(COPY, cx), cx))
            .child(
                k.button("paste", say!(paste), e.copy.is_some(), cx, |v, cx| {
                    v.paste(cx);
                    v.close();
                }),
            );
        if let Some(&id) = e.selected.first().filter(|_| single) {
            pane = pane.child(
                k.button("edit-name", say!(edit_text), true, cx, move |v, cx| {
                    v.label(Label::Object(id), cx)
                }),
            );
        }
        if !has {
            return pane;
        }
        let front = scene
            .layers
            .last()
            .map(|p| p.0)
            .unwrap_or_default()
            .saturating_add(1);
        let back = scene
            .layers
            .first()
            .map(|p| p.0)
            .unwrap_or_default()
            .saturating_sub(1);
        pane = pane.child(
            row()
                .gap(space::XXS)
                .child(
                    k.button("front", say!(bring_to_front), true, cx, move |v, cx| {
                        v.style(vec![Value::Layer(front)], cx)
                    }),
                )
                .child(
                    k.button("back", say!(send_to_back), true, cx, move |v, cx| {
                        v.style(vec![Value::Layer(back)], cx)
                    }),
                ),
        );
        if !single {
            pane = pane
                .child(
                    row()
                        .gap(space::XXS)
                        .child(k.button("left", say!(align_left), true, cx, |v, cx| {
                            v.align(true, cx)
                        }))
                        .child(
                            k.button("top", say!(align_top), true, cx, |v, cx| v.align(false, cx)),
                        ),
                )
                .child(k.button("group", say!(group), true, cx, |v, cx| {
                    let id = v.session.request();
                    v.style(vec![Value::Group(Some(id))], cx)
                }));
        }
        if e.selected
            .iter()
            .any(|id| scene.objects.get(id).and_then(|o| o.group()).is_some())
        {
            pane = pane.child(k.button("ungroup", say!(ungroup), true, cx, |v, cx| {
                v.style(vec![Value::Group(None)], cx)
            }));
        }
        pane
    }
    fn question_panel(&self, k: &Kit, cx: Cx) -> Div {
        let q = &self.editor.question;
        let mut body = column().child(div().text_color(k.t.highlight).child(q.subject.clone()));
        if !q.basis.waiting.is_empty() {
            let line = div().id("saving-selection").child(say!(saving_selection));
            body = body.child(design::spinner_after(line, &k.t));
        }
        if let Some(error) = &q.fault {
            body = body.child(div().text_color(k.t.danger).child(error.clone()));
        }
        if q.locked() {
            body = body.child(q.note.text().to_owned());
        } else {
            body = body.child(design::field(
                Textarea::new("question", &q.note, say!(request))
                    .placeholder(say!(what_should_change)),
                &k.l,
                &k.t,
            ));
        }
        if q.loading.is_some() {
            let finding = design::reading("finding-agents", say!(finding_agents), &k.t);
            body = body.child(finding.h(k.l.control));
        }
        body = body.children(self.agent(k, cx));
        let (label, waits) = if q.asking.sending() {
            (say!(sending), true)
        } else if q.asking.question().is_some() {
            (say!(check_conversation), false)
        } else if q.queued {
            (say!(waiting_for_selection), true)
        } else {
            (say!(send), false)
        };
        let send = k.button("send", label, q.can_send(), cx, Self::queue_question);
        match waits {
            true => {
                let line = div().id("send-waiting").child(send);
                body.child(design::spinner_after(line, &k.t))
            }
            false => body.child(send),
        }
    }
    fn agent(&self, k: &Kit, cx: Cx) -> Option<AnyElement> {
        let q = &self.editor.question;
        let agent = q.agent()?;
        if q.locked() {
            return Some(div().child(agent.name.clone()).into_any_element());
        }
        let opens = cx.listener(|v: &mut Sketches, _: &(), _, cx| v.toggle_agents(cx));
        let opens = move |w: &mut Window, app: &mut App| opens(&(), w, app);
        let control = design::picker(AGENT, say!(agent), agent.name.clone(), &k.l, &k.t, opens)
            .open(q.choosing.is_some());
        let waits = q.choosing.as_ref().is_some_and(|open| open.over.is_none());
        let placed = cx.listener(|v: &mut Sketches, over: &Bounds<Pixels>, w, cx| {
            v.place_agents(*over, w, cx);
        });
        let anchor = sensor(
            SharedString::from(format!("{AGENT}-anchor")),
            div().size_full(),
        )
        .absolute()
        .inset_0()
        .on_bounds(placed);
        let held = design::picker_with(control, self.agents(k, cx));
        Some(held.children(waits.then_some(anchor)).into_any_element())
    }
    fn agents(&self, k: &Kit, cx: Cx) -> Option<PickerList> {
        let q = &self.editor.question;
        let open = q.choosing.as_ref()?;
        let over = open.over?;
        let moved = cx.processor(|v: &mut Sketches, active: usize, _, cx| {
            v.move_in_agents(active, cx);
        });
        let closed = cx.listener(|v: &mut Sketches, _: &(), _, cx| {
            v.editor.question.choosing = None;
            cx.notify();
        });
        let list = design::picker_list(
            AGENT,
            say!(agents),
            over,
            &open.typed,
            &open.scroll,
            &k.l,
            &k.t,
        )
        .placeholder(say!(find_agent))
        .active(open.active)
        .on_move(moved)
        .on_dismiss(move |w, app| closed(&(), w, app));
        let list = match q.goes_on {
            false => list,
            true => {
                let entered = cx.listener(|v: &mut Sketches, _: &(), _, cx| {
                    v.editor.question.enter();
                    cx.notify();
                });
                let again = cx.listener(|v: &mut Sketches, _: &ClickEvent, _, cx| {
                    v.find_agent(cx);
                });
                list.sought(open.is_answered(), move |w, app| entered(&(), w, app))
                    .refused(open.refused(), again)
            }
        };
        let choices = q.listed().iter().map(|agent| {
            let chosen = agent.clone();
            let picks = cx.listener(move |v: &mut Sketches, _: &(), _, cx| {
                v.editor.question.choose(chosen.clone());
                cx.notify();
            });
            let id = SharedString::from(format!("{AGENT}-{}", agent.agent));
            let picks = move |w: &mut Window, app: &mut App| picks(&(), w, app);
            design::picker_choice(id, agent.name.clone(), picks)
                .picked(q.chosen == Some(agent.agent))
        });
        Some(choices.fold(list, PickerList::choice))
    }
    fn changes(&self, history: &History, k: &Kit, cx: Cx) -> Div {
        let changes = &history.changes;
        let mut pane = column();
        if self.editor.number() > history.through {
            pane = pane.child(
                k.button("refresh", say!(show_newer_changes), true, cx, |v, cx| {
                    v.history(cx)
                }),
            );
        }
        if !changes.rows().is_empty() {
            let numbers: Vec<u64> = changes.rows().iter().map(|row| row.number).collect();
            let list = k.walked(
                ("changes", say!(changes)),
                &self.walks.changes,
                &numbers,
                cx,
            );
            let (list, made) = design::partly(list, changes.goes_on());
            let lines = changes.rows().iter().enumerate().map(|(at, row)| {
                let n = row.number;
                let said = said::change(row, self.accounts.names());
                let words = k.whole(said.clone());
                k.line(&made, at, format!("change-{n}"), said, |row| {
                    row.px(space::SM).child(words)
                })
            });
            pane = pane.child(list.flex().flex_col().children(lines));
        }
        if history.through == 0 {
            pane = pane.child(say!(no_changes_yet));
        }
        if let Some(refused) = changes.failed().or(changes.stale()) {
            let again = k.button("retry-changes", say!(retry), true, cx, |v, cx| {
                if let Some(history) = v.editor.panel.history() {
                    history.changes.reread(cx);
                }
            });
            return pane.child(design::sentence(refused)).child(again);
        }
        let more = k.more(
            changes.further(),
            ("more-changes", say!(changes_in_text)),
            cx,
            |v, cx| {
                if let Some(history) = v.editor.panel.history() {
                    history.changes.more(cx);
                }
            },
        );
        pane.children(more)
    }
}
