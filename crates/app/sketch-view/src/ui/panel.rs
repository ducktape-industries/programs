//! The style panel in tldraw's order, the More menu, Quickchat and the history of this board.
use super::*;
use crate::drawing::{dash_glyph, fill_glyph};
use design::fonts;
use sketch_contract::{Dash, Field, Font, Object, Shade};

const INKS: [(Color, &str); 12] = [
    (Color::Ink, "Black"),
    (Color::Gray, "Grey"),
    (Color::Purple, "Violet"),
    (Color::Red, "Red"),
    (Color::Green, "Green"),
    (Color::Ochre, "Yellow"),
    (Color::LightViolet, "Light violet"),
    (Color::Blue, "Blue"),
    (Color::LightBlue, "Light blue"),
    (Color::Orange, "Orange"),
    (Color::LightGreen, "Light green"),
    (Color::LightRed, "Light red"),
];
const FILLS: [(Option<Shade>, &str); 4] = [
    (None, "No fill"),
    (Some(Shade::Semi), "Semi fill"),
    (Some(Shade::Solid), "Solid fill"),
    (Some(Shade::Pattern), "Pattern fill"),
];
const DASHES: [(Dash, &str); 4] = [
    (Dash::Draw, "Draw"),
    (Dash::Dashed, "Dashed"),
    (Dash::Dotted, "Dotted"),
    (Dash::Solid, "Solid"),
];
const SIZES: [&str; 4] = ["S", "M", "L", "XL"];
const FONTS: [(Font, &str, &str); 2] = [
    (Font::Sans, "Sans", fonts::FAMILY_UI),
    (Font::Mono, "Mono", fonts::FAMILY_MONO),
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
                    name,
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
                    format!("fill-{name}"),
                    fill_glyph(&k.t, pen, choice),
                    name,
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
                    format!("dash-{name}"),
                    dash_glyph(k.t.foreground, choice),
                    name,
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
                &format!("Size {name}"),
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
                    format!("font-{name}"),
                    div().font_family(family).child("Aa"),
                    name,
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
            Panel::Ask => "Ask an agent",
            Panel::Style => "Styles",
            Panel::History(_) => "Changes",
            Panel::More => "More",
            Panel::Objects => "Find an object",
            Panel::Text(_) | Panel::None => "",
        };
        let close = cx.listener(|v: &mut Self, _: &ClickEvent, w, cx| {
            v.close();
            w.focus("paper");
            cx.notify();
        });
        let header = row()
            .justify_between()
            .child(
                div()
                    .font_weight(k.t.strong)
                    .text_size(design::text::TITLE)
                    .child(name),
            )
            .child(design::icon_button(
                "dismiss",
                design::icon("x", k.l.icon),
                "Close",
                &k.l,
                &k.t,
                close,
            ));
        let body = match &e.panel {
            Panel::Ask => self.question_panel(k, cx),
            Panel::Style => self.styles(k, cx),
            Panel::History(history) => self.changes(history, k, cx),
            Panel::More => self.more(k, cx),
            Panel::Objects => {
                let kit = *k;
                let draw =
                    cx.processor(move |v: &mut Self, range: std::ops::Range<usize>, _, cx| {
                        let scene = &v.editor.paper.scene;
                        range
                            .filter_map(|i| scene.order.get(i))
                            .map(|&id| {
                                let o = &scene.objects[&id];
                                kit.button(
                                    format!("find-{id}"),
                                    format!("#{id} · {:?} {}", o.kind, o.text()),
                                    true,
                                    cx,
                                    move |v, _| {
                                        v.editor.selected = v.editor.paper.scene.group(id);
                                        v.editor.panel = Panel::None;
                                        v.editor.fit_to(v.editor.paper.scene.area(id));
                                    },
                                )
                            })
                            .collect::<Vec<_>>()
                    });
                column()
                    .h(widths::SIDE)
                    .child(uniform_list("objects", e.paper.scene.order.len(), draw).flex_1())
            }
            Panel::Text(_) | Panel::None => column(),
        };
        div()
            .id("properties")
            .role(Role::Group)
            .aria_label(name)
            .on_key_down(cx.listener(|v: &mut Self, key: &KeyDownEvent, w, cx| {
                if key.keystroke.key.as_str() == "escape" {
                    v.close();
                    w.focus("paper");
                    cx.notify();
                }
            }))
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
    fn close(&mut self) {
        let e = &mut self.editor;
        e.question.queued = false;
        e.panel = Panel::None;
    }
    fn more(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let scene = &e.paper.scene;
        let has = !e.selected.is_empty();
        let single = e.selected.len() == 1;
        let mut pane = column();
        if k.compact {
            pane = pane.child(k.tools(e, true, cx)).child(k.button(
                "link",
                "Copy board link",
                true,
                cx,
                Self::share,
            ));
        }
        pane = pane
            .child(k.button("history", "Changes", true, cx, |v, cx| v.history(cx)))
            .child(k.button(
                "lock",
                if e.hand.locked {
                    "Release tool after drawing (Q)"
                } else {
                    "Keep tool selected (Q)"
                },
                true,
                cx,
                |v, _| v.editor.hand.locked = !v.editor.hand.locked,
            ))
            .child(k.button(
                "multi",
                if e.hand.multi {
                    "Finish selecting"
                } else {
                    "Select multiple"
                },
                true,
                cx,
                |v, _| {
                    v.editor.hand.multi = !v.editor.hand.multi;
                    v.editor.select_tool(Tool::Select);
                },
            ))
            .child(k.button(
                "find",
                "Find an object",
                !scene.objects.is_empty(),
                cx,
                |v, _| v.editor.panel = Panel::Objects,
            ))
            .child(k.button("focus", "Zoom to selection", has, cx, |v, _| {
                let e = &mut v.editor;
                e.fit_to(e.paper.scene.covering(&e.selected));
                e.panel = Panel::None;
            }))
            .child(k.button("copy", "Copy", has, cx, |v, _| {
                v.copy();
                v.close();
            }))
            .child(k.button("paste", "Paste", e.copy.is_some(), cx, |v, cx| {
                v.paste(cx);
                v.close();
            }));
        if let Some(&id) = e.selected.first().filter(|_| single) {
            pane = pane.child(k.button("edit-name", "Edit text", true, cx, move |v, cx| {
                v.label(Label::Object(id), cx)
            }));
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
                .child(k.button("front", "Bring to front", true, cx, move |v, cx| {
                    v.style(vec![Value::Layer(front)], cx)
                }))
                .child(k.button("back", "Send to back", true, cx, move |v, cx| {
                    v.style(vec![Value::Layer(back)], cx)
                })),
        );
        if !single {
            pane = pane
                .child(
                    row()
                        .gap(space::XXS)
                        .child(k.button("left", "Align left", true, cx, |v, cx| v.align(true, cx)))
                        .child(k.button("top", "Align top", true, cx, |v, cx| v.align(false, cx))),
                )
                .child(k.button("group", "Group", true, cx, |v, cx| {
                    let id = v.session.request();
                    v.style(vec![Value::Group(Some(id))], cx)
                }));
        }
        if e.selected
            .iter()
            .any(|id| scene.objects.get(id).and_then(|o| o.group()).is_some())
        {
            pane = pane.child(k.button("ungroup", "Ungroup", true, cx, |v, cx| {
                v.style(vec![Value::Group(None)], cx)
            }));
        }
        pane
    }
    fn question_panel(&self, k: &Kit, cx: Cx) -> Div {
        let q = &self.editor.question;
        let mut body = column().child(div().text_color(k.t.agent).child(q.subject.clone()));
        if q.loading.is_some() {
            let line = div().id("finding-agents").child("Finding agents");
            body = body.child(design::spinner_after(line, "Finding agents", &k.t));
        }
        if !q.basis.waiting.is_empty() {
            let line = div().id("saving-selection").child("Saving selection");
            body = body.child(design::spinner_after(line, "Saving selection", &k.t));
        }
        if let Some(error) = &q.fault {
            body = body.child(div().text_color(k.t.danger).child(error.clone()));
        }
        if q.choosing {
            for agent in &q.agents {
                let id = agent.agent;
                body = body.child(k.button(
                    format!("agent-{id}"),
                    agent.name.clone(),
                    true,
                    cx,
                    move |v, _| {
                        let q = &mut v.editor.question;
                        q.chosen = Some(id);
                        q.choosing = false;
                    },
                ));
            }
            return body;
        }
        if let Some(agent) = q.agents.iter().find(|a| Some(a.agent) == q.chosen) {
            body = body.child(
                k.button("agent", agent.name.clone(), !q.locked(), cx, |v, _| {
                    v.editor.question.choosing = true
                }),
            );
        }
        if q.locked() {
            body = body.child(q.note.text().to_owned());
        } else {
            body = body.child(design::field(
                Textarea::new("question", &q.note, "Request").placeholder("What should change?"),
                &k.l,
                &k.t,
            ));
        }
        let (label, waits) = if q.asking.sending() {
            ("Sending", true)
        } else if q.asking.question().is_some() {
            ("Check conversation", false)
        } else if q.queued {
            ("Waiting for selection", true)
        } else {
            ("Send", false)
        };
        let send = k.button("send", label, q.can_send(), cx, Self::queue_question);
        match waits {
            true => {
                let line = div().id("send-waiting").child(send);
                body.child(design::spinner_after(line, label, &k.t))
            }
            false => body.child(send),
        }
    }
    fn changes(&self, history: &History, k: &Kit, cx: Cx) -> Div {
        let changes = &history.changes;
        let mut pane = column();
        if self.editor.number() > history.through {
            pane = pane.child(
                k.button("refresh", "Show newer changes", true, cx, |v, cx| {
                    v.history(cx)
                }),
            );
        }
        for row in changes.rows() {
            let n = row.number;
            let label = format!(
                "#{n} · account {} · {:?} · {} objects",
                row.by, row.reason, row.objects
            );
            pane = pane.child(
                k.button(format!("change-{n}"), label, true, cx, move |v, cx| {
                    v.locate(n, cx)
                }),
            );
        }
        if history.through == 0 {
            pane = pane.child("No changes yet");
        }
        if let Some(refused) = changes.failed().or(changes.refused()) {
            let again = k.button("retry-changes", "Retry", true, cx, |v, cx| {
                if let Some(history) = v.editor.panel.history() {
                    history.changes.reread(cx);
                }
            });
            return pane.child(refused.message.clone()).child(again);
        }
        if changes.goes_on() {
            pane = pane.child(k.button(
                "more-changes",
                "Older changes",
                !changes.is_reading_more(),
                cx,
                |v, cx| {
                    if let Some(history) = v.editor.panel.history() {
                        history.changes.more(cx);
                    }
                },
            ));
        }
        pane
    }
}
