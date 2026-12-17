//! Context controls, naming, Quickchat and the history of this board.
use super::*;
use sketch::Color;

impl Sketches {
    pub(super) fn panel(&self, k: &Kit, cx: Cx) -> AnyElement {
        let e = &self.editor;
        let name = match e.panel {
            Panel::Ask => "Ask an agent",
            Panel::Style => "Properties",
            Panel::History => "Changes",
            Panel::Text => "Edit text",
            Panel::More => "More",
            Panel::Objects => "Find an object",
            Panel::None => "",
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
        let body = match e.panel {
            Panel::Ask => self.question_panel(k, cx),
            Panel::Style => self.properties(k, cx),
            Panel::History => self.changes(k, cx),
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
            Panel::Text => column()
                .child(design::field(
                    Textarea::new("label", &e.text, "Text"),
                    &k.l,
                    &k.t,
                ))
                .child(k.button("done", "Done", true, cx, Self::finish_text)),
            Panel::None => column(),
        };
        div()
            .id("properties")
            .on_mouse_down_out(cx.listener(|v: &mut Self, _, _, cx| {
                if v.editor.panel == Panel::Text {
                    v.finish_text(cx);
                }
            }))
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
            .rounded_md()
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
        e.editing = None;
        e.question.queued = false;
        e.panel = Panel::None;
    }
    fn more(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let has = !e.selected.is_empty();
        let mut pane = column();
        if k.compact {
            pane = pane
                .child(k.tools(e, true, cx))
                .child(k.button("history", "Changes", true, cx, |v, cx| v.history(true, cx)))
                .child(k.button("link", "Copy board link", true, cx, Self::share));
        }
        pane.child(k.button(
            "multi",
            if e.multi {
                "Finish selecting"
            } else {
                "Select multiple"
            },
            true,
            cx,
            |v, _| {
                v.editor.multi = !v.editor.multi;
                v.editor.select_tool(Tool::Select);
            },
        ))
        .child(k.button(
            "find",
            "Find an object",
            !e.paper.scene.objects.is_empty(),
            cx,
            |v, _| v.editor.panel = Panel::Objects,
        ))
        .child(k.button("focus", "Fit selection", has, cx, |v, _| {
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
        }))
        .child(k.button("duplicate", "Duplicate", has, cx, |v, cx| {
            v.copy();
            v.paste(cx);
            v.close();
        }))
        .child(k.button("delete", "Delete", has, cx, |v, cx| {
            v.erase(cx);
            v.close();
        }))
    }
    fn properties(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let scene = &e.paper.scene;
        let single = e.selected.len() == 1;
        let affects = |test: fn(Kind) -> bool| match e.tool {
            Tool::Draw(kind) => test(kind),
            _ => e
                .selected
                .iter()
                .any(|id| scene.objects.get(id).is_some_and(|o| test(o.kind))),
        };
        let mut pane = column();
        let mut colors = row().flex_wrap().gap(space::XXS);
        let mut fills = row().flex_wrap().gap(space::XXS);
        for c in [
            Color::Ink,
            Color::Gray,
            Color::Purple,
            Color::Red,
            Color::Green,
            Color::Ochre,
        ] {
            colors = colors.child(k.button(
                format!("color-{c:?}"),
                format!("{c:?}"),
                true,
                cx,
                move |v, cx| v.style(Value::Color(c), cx),
            ));
            fills = fills.child(k.button(
                format!("fill-{c:?}"),
                format!("{c:?}"),
                true,
                cx,
                move |v, cx| v.style(Value::Fill(Some(c)), cx),
            ));
        }
        pane = pane.child("Color").child(colors);
        if affects(|kind| kind.anchor() && kind != Kind::Text) {
            pane = pane.child("Fill").child(fills.child(k.button(
                "clear",
                "None",
                true,
                cx,
                |v, cx| v.style(Value::Fill(None), cx),
            )));
        }
        if affects(|kind| kind != Kind::Text) {
            pane = pane
                .child("Weight")
                .child(row().children([1, 2, 3].map(|n| {
                    k.button(
                        format!("weight-{n}"),
                        n.to_string(),
                        true,
                        cx,
                        move |v, cx| v.style(Value::Weight(n), cx),
                    )
                })));
        }
        if affects(|kind| !matches!(kind, Kind::Text | Kind::Stroke | Kind::Ellipse)) {
            pane = pane.child(
                row()
                    .child(k.button("rough", "Sketch", true, cx, |v, cx| {
                        v.style(Value::Rough(true), cx)
                    }))
                    .child(k.button("straight", "Straight", true, cx, |v, cx| {
                        v.style(Value::Rough(false), cx)
                    })),
            );
        }
        if affects(|kind| kind != Kind::Stroke) {
            pane = pane
                .child("Text size")
                .child(row().children([1, 2, 3].map(|n| {
                    k.button(
                        format!("size-{n}"),
                        format!("{n}×"),
                        true,
                        cx,
                        move |v, cx| v.style(Value::Size(n), cx),
                    )
                })));
        }
        if let Some(&id) = e.selected.first().filter(|_| single) {
            pane = pane.child(k.button("edit-name", "Edit text", true, cx, move |v, cx| {
                v.label(Label::Object(id), cx)
            }));
        }
        if !e.selected.is_empty() {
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
                    .child(k.button("front", "To front", true, cx, move |v, cx| {
                        v.style(Value::Layer(front), cx)
                    }))
                    .child(k.button("back", "To back", true, cx, move |v, cx| {
                        v.style(Value::Layer(back), cx)
                    })),
            );
            if !single {
                pane = pane
                    .child(
                        row()
                            .flex_wrap()
                            .child(
                                k.button("left", "Align left", true, cx, |v, cx| v.align(true, cx)),
                            )
                            .child(
                                k.button("top", "Align top", true, cx, |v, cx| v.align(false, cx)),
                            ),
                    )
                    .child(k.button("group", "Group", true, cx, |v, cx| {
                        let id = v.session.request();
                        v.style(Value::Group(Some(id)), cx)
                    }));
            }
            if e.selected
                .iter()
                .any(|id| scene.objects.get(id).and_then(|o| o.group()).is_some())
            {
                pane = pane.child(k.button("ungroup", "Ungroup", true, cx, |v, cx| {
                    v.style(Value::Group(None), cx)
                }));
            }
        }
        pane
    }
    fn question_panel(&self, k: &Kit, cx: Cx) -> Div {
        let q = &self.editor.question;
        let mut body = column().child(div().text_color(k.t.agent).child(q.subject.clone()));
        if q.loading.is_some() {
            body = body.child("Finding agents…");
        }
        if !q.basis.waiting.is_empty() {
            body = body.child("Saving selection…");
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
        let label = if q.asking.kept_id().is_some() {
            "Check conversation"
        } else if q.queued {
            "Waiting for selection…"
        } else if q.asking.sending() {
            "Sending…"
        } else {
            "Send"
        };
        body.child(k.button("send", label, q.can_send(), cx, Self::queue_question))
    }
    fn changes(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let mut pane = column();
        if e.number() > e.through {
            pane = pane.child(
                k.button("refresh", "Show newer changes", true, cx, |v, cx| {
                    v.history(true, cx)
                }),
            );
        }
        for row in &e.history.items {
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
        if e.through == 0 {
            pane = pane.child("No changes yet");
        }
        if e.history.next.is_some() {
            pane = pane.child(k.button(
                "more-changes",
                "Older changes",
                e.history.reading.is_none(),
                cx,
                |v, cx| v.history(false, cx),
            ));
        }
        pane
    }
}
