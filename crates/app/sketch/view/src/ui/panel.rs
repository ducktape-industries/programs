//! What opens at the side of the board, on a phone over its tools: a question to an agent, the objects to
//! pick from, the history of this board, and there its looks and its acts too.
use super::*;
use crate::agent::AGENT;
use design::PickerList;

impl Sketches {
    pub(super) fn panel(&self, k: &Kit, cx: Cx) -> AnyElement {
        let e = &self.editor;
        let name = match e.panel {
            Panel::Ask => say!(ask_agent),
            Panel::Style(_) => say!(styles),
            Panel::History(_) => say!(changes),
            Panel::More(_) => say!(more),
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
            Panel::Style(_) => self.styles(k, cx),
            Panel::History(history) => self.changes(history, k, cx),
            Panel::More(_) => self.more(k, cx),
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
