//! Freeze the subject at compose time. A later receipt can resolve a name but not replace the
//! subject.
use crate::{
    Panel, Sketches,
    pending::{Basis, Settlement},
    scene::Selection,
};
use quickchat_ask::{Asked, Asking};

use view::prelude::*;

const SELECTION_LOST: &str =
    "The selection wasn't saved. Select the objects again; your question is still here.";

#[derive(Default)]
pub struct Question {
    pub note: TextField,
    pub agents: Vec<harness::AskableAgent>,
    pub chosen: Option<u64>,
    pub loading: Option<Task<()>>,
    pub fault: Option<String>,
    pub subject: String,
    pub basis: Basis,
    pub selected: Selection,
    pub queued: bool,
    pub asking: Asking,
    pub opened: Option<u64>,
    pub choosing: bool,
    frozen: Option<(u64, String)>,
}
impl Question {
    pub fn can_send(&self) -> bool {
        !self.busy()
            && !self.basis.failed
            && self.chosen.is_some()
            && !self.note.text().trim().is_empty()
    }
    pub fn settle(&mut self, s: &Settlement) {
        s.selection(&mut self.selected);
        self.basis.settle(s);
        if self.basis.failed {
            self.queued = false;
            self.fault = Some(SELECTION_LOST.into());
        }
    }
    pub fn busy(&self) -> bool {
        self.queued || self.asking.sending()
    }
    pub fn locked(&self) -> bool {
        self.busy() || self.frozen.is_some()
    }
}

impl Sketches {
    pub fn compose(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let e = &mut self.editor;
        e.panel = Panel::Ask;
        if e.question.locked() {
            cx.notify();
            return;
        }
        let selected = e.selected.clone();
        let scene = &e.paper.scene;
        let mut ids = selected.clone();
        let name = |id: &u64| {
            scene
                .objects
                .get(id)
                .map(|o| {
                    if o.text().is_empty() {
                        format!("{:?}", o.kind)
                    } else {
                        o.text().to_owned()
                    }
                })
                .unwrap_or_else(|| format!("#{id}"))
        };
        let mut names = Vec::new();
        for id in &selected {
            let Some(o) = scene.objects.get(id) else {
                return;
            };
            if o.kind.connector() {
                let mut ends = Vec::new();
                for end in o.ends() {
                    if let Some(anchor) = end.bound().filter(|k| scene.objects.contains_key(k)) {
                        ids.insert(anchor);
                        ends.push(name(&anchor));
                    } else {
                        ends.push("•".to_string());
                    }
                }
                names.push(format!("{} · {}", name(id), ends.join(" → ")));
            } else {
                names.push(name(id));
            }
        }
        let subject = if names.is_empty() {
            "Whole board".to_string()
        } else {
            names.join(", ")
        };
        let basis = e.paper.freeze(ids, e.number());
        let q = &mut e.question;
        *q = Question {
            note: q.note.clone(),
            chosen: q.chosen,
            selected,
            basis,
            subject,
            ..Question::default()
        };
        let host = cx.host();
        let read = async move {
            host.query_all(|after| harness::ask::Askable {
                account,
                page: harness::PageRequest { after, limit: None },
            })
            .await
        };
        q.loading = Some(cx.land(read, |v, agents, cx| {
            let q = &mut v.editor.question;
            q.loading = None;
            match agents {
                Ok(agents) => {
                    if !agents.iter().any(|a| Some(a.agent) == q.chosen) {
                        q.chosen = agents.first().map(|a| a.agent);
                    }
                    if agents.is_empty() {
                        q.fault = Some("No agent answers you on this network.".into());
                    }
                    q.agents = agents;
                }
                Err(e) => q.fault = Some(e.message),
            }
            cx.notify();
        }));
        cx.notify();
    }
    pub fn queue_question(&mut self, cx: &mut Context<Self>) {
        let q = &mut self.editor.question;
        if !q.can_send() {
            return;
        }
        q.queued = true;
        self.send_when_ready(cx);
        cx.notify();
    }
    pub fn send_when_ready(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.session.link_here() else {
            return;
        };
        let e = &mut self.editor;
        let q = &mut e.question;
        let ready = q.queued && !q.basis.failed && q.basis.waiting.is_empty();
        if !ready {
            return;
        }
        let Some(agent) = q.chosen else { return };
        let (agent, text) = match &q.frozen {
            Some(frozen) => frozen.clone(),
            None => {
                let guards = q.basis.guards(&e.paper.scene);
                let note = q.note.text();
                let text = request(note.trim(), &link, q.basis.since, &q.selected, &guards);
                q.frozen = Some((agent, text.clone()));
                (agent, text)
            }
        };
        let work = quickchat_ask::ask(cx.host(), agent, q.asking.kept_id(), text);
        q.queued = false;
        q.fault = None;
        let landing = cx.land(async move { Ok(work.await) }, |v, answer, cx| {
            let e = &mut v.editor;
            let q = &mut e.question;
            q.asking = match answer.unwrap_or_else(|e| Asked::Refused(e.message)) {
                Asked::Opened(n) => {
                    q.opened = Some(n);
                    q.note.reset("");
                    q.frozen = None;
                    e.panel = Panel::None;
                    Asking::Idle
                }
                Asked::InDoubt(id) => Asking::InDoubt(id),
                Asked::Refused(message) => {
                    q.frozen = None;
                    q.fault = Some(message);
                    Asking::Idle
                }
            };
            cx.notify();
        });
        q.asking = Asking::Sending { _landing: landing };
        cx.notify();
    }
    pub fn open_chat(&mut self, cx: &mut Context<Self>) {
        let Some(n) = self.editor.question.opened else {
            return;
        };
        if let Some(link) =
            ducklink::mint(&self.session.chain, quickchat::PROGRAM, &[&n.to_string()])
        {
            cx.host().notify::<LinkWindow>(link);
        }
    }
}

fn request(
    note: &str,
    link: &str,
    since: u64,
    selected: &Selection,
    guards: &[sketch::Guard],
) -> String {
    let guards: Vec<String> = guards.iter().map(guard_json).collect();
    let guards = guards.join(",");
    let selected = if selected.is_empty() {
        "whole board".to_owned()
    } else {
        format!("objects {:?}", selected.iter().collect::<Vec<_>>())
    };
    format!(
        "{note}\n\nSketch {link} · change {since} · {selected}\nUse ducktape-industries/sketch. \
         Read the selected objects and their neighbors with these guards on the very first \
         objects query and again on edit: [{guards}]. Keep only the fields you actually depend \
         on, including both ends of selected connections. If a guard fails, report the conflict \
         instead of advancing its baseline. Add guards for other fields read. Make one atomic \
         edit, then reply with {link}/change/<number>. To undo it later use reverse specific \
         with that number."
    )
}

fn guard_json(guard: &sketch::Guard) -> String {
    let fields: Vec<String> = guard.fields.iter().map(field_json).collect();
    let fields = fields.join(",");
    let (object, since) = (guard.object, guard.since);
    format!("{{\"object\":{object},\"since\":{since},\"fields\":[{fields}]}}")
}

fn field_json(field: &sketch::Field) -> String {
    format!("\"{field:?}\"").to_lowercase()
}
