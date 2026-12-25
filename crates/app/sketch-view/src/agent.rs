//! Freeze the subject at compose time. A later receipt can resolve a name but not replace the
//! subject. Whom to ask is chosen from harness's first page, or found by name where more answer.
use crate::{
    Panel, Place, Sketches,
    pending::{Basis, Settlement},
    scene::Selection,
};
use harness_contract::{AskableAgent, PageRequest, ask};
use quickchat_ask::{Asked, Asking};

use view::prelude::*;

const SELECTION_LOST: &str =
    "The selection wasn't saved. Select the objects again; your question is still here.";

#[derive(Default)]
pub struct Question {
    pub note: TextField,
    pub agents: Vec<AskableAgent>,
    pub goes_on: bool,
    pub typed: TextField,
    pub found: Option<Result<Vec<AskableAgent>, String>>,
    pub finding: Option<Task<()>>,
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
}
impl Question {
    pub fn can_send(&self) -> bool {
        let written = !self.note.text().trim().is_empty();
        let ready = !self.basis.failed && self.chosen.is_some() && written;
        !self.busy() && (ready || self.asking.question().is_some())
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
        self.busy() || self.asking.question().is_some()
    }
    pub fn to_choose_from(&self) -> Result<&[AskableAgent], &String> {
        match &self.found {
            Some(found) => found.as_deref(),
            None => Ok(&self.agents),
        }
    }
    pub fn agent(&self) -> Option<&AskableAgent> {
        self.agents.iter().find(|a| Some(a.agent) == self.chosen)
    }
    pub fn choose(&mut self, agent: AskableAgent) {
        self.chosen = Some(agent.agent);
        self.choosing = false;
        self.finding = None;
        self.found = None;
        self.typed.reset("");
        if self.agent().is_none() {
            self.agents.push(agent);
        }
    }
    fn offers(&mut self, first: Vec<AskableAgent>, goes_on: bool) {
        let chosen = self.agent().cloned().filter(|_| goes_on);
        self.agents = first;
        self.goes_on = goes_on;
        let further = chosen.filter(|_| self.agent().is_none());
        self.agents.extend(further);
        if self.agent().is_none() {
            self.chosen = self.agents.first().map(|a| a.agent);
        }
        if self.agents.is_empty() {
            self.fault = Some("No agent answers you here yet. Set one up in Agents.".into());
        }
    }
}

impl Sketches {
    pub fn compose(&mut self, cx: &mut Context<Self>) {
        let Some(place) = self.editor.place.filter(|place| self.seated(*place)) else {
            return;
        };
        let account = place.0;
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
                        crate::said::kind(o.kind).to_owned()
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
            agents: std::mem::take(&mut q.agents),
            chosen: q.chosen,
            selected,
            basis,
            subject,
            ..Question::default()
        };
        let host = cx.host();
        let page = PageRequest {
            after: None,
            limit: None,
        };
        let read = async move { host.query(ask::Askable { account, page }).await };
        q.loading = Some(cx.land(read, move |v, first, cx| {
            let Some(e) = v.at(place) else {
                return;
            };
            let q = &mut e.question;
            q.loading = None;
            match first {
                Ok(first) => q.offers(first.items, first.next.is_some()),
                Err(e) => q.fault = Some(design::sentence(&e)),
            }
            cx.notify();
        }));
        cx.notify();
    }
    pub fn find_agent(&mut self, cx: &mut Context<Self>) {
        let Some(place) = self.editor.place else {
            return;
        };
        let q = &mut self.editor.question;
        let starts = q.typed.text().trim().to_owned();
        q.finding = None;
        cx.notify();
        if starts.is_empty() {
            q.found = None;
            return;
        }
        let asked = ask::AskableNamed {
            account: place.0,
            starts,
            page: PageRequest {
                after: None,
                limit: None,
            },
        };
        let host = cx.host();
        let read = async move { host.query(asked).await };
        q.finding = Some(cx.land(read, move |v, found, cx| {
            let Some(e) = v.at(place) else {
                return;
            };
            let q = &mut e.question;
            q.finding = None;
            q.found = Some(match found {
                Ok(found) => Ok(found.items),
                Err(e) => Err(design::sentence(&e)),
            });
            cx.notify();
        }));
    }
    pub fn queue_question(&mut self, cx: &mut Context<Self>) {
        let q = &mut self.editor.question;
        if !q.can_send() {
            return;
        }
        q.queued = true;
        if let Some(place) = self.editor.place {
            self.send_when_ready(place, cx);
        }
        cx.notify();
    }
    /// Sends the question of `place` once its selection is saved; one in doubt goes as it was.
    pub fn send_when_ready(&mut self, place: Place, cx: &mut Context<Self>) {
        if !self.seated(place) {
            return;
        }
        let Some(link) = self.session.link(place.1) else {
            return;
        };
        let Some(e) = self.at(place) else {
            return;
        };
        let q = &mut e.question;
        if !q.queued {
            return;
        }
        let asking = asking_of(place);
        let landed = move |v: &mut Self, _: &str, asked: Asked, cx: &mut Context<Self>| {
            v.asked(place, asked, cx)
        };
        if q.asking.question().is_some() {
            q.queued = false;
            return quickchat_ask::again(self, asking, landed, cx);
        }
        let ready = !q.basis.failed && q.basis.waiting.is_empty();
        let Some(agent) = q.chosen.filter(|_| ready) else {
            return;
        };
        let guards = q.basis.guards(&e.paper.scene);
        let text = request(
            q.note.text().trim(),
            &link,
            q.basis.since,
            &q.selected,
            &guards,
        );
        q.queued = false;
        q.fault = None;
        quickchat_ask::ask(self, asking, agent, text, landed, cx);
        cx.notify();
    }
    /// Looks whether the question in doubt on `place` was posted.
    pub fn look(&mut self, place: Place, cx: &mut Context<Self>) {
        let asking = asking_of(place);
        let landed = move |v: &mut Self, _: &str, asked: Asked, cx: &mut Context<Self>| {
            v.asked(place, asked, cx)
        };
        quickchat_ask::look(self, asking, landed, cx);
    }
    fn asked(&mut self, place: Place, asked: Asked, cx: &mut Context<Self>) {
        let Some(e) = self.at(place) else {
            return;
        };
        match asked {
            Asked::Opened(n) => {
                e.question.opened = Some(n);
                e.question.note.reset("");
                if matches!(e.panel, Panel::Ask) {
                    e.panel = Panel::None;
                }
            }
            Asked::Refused(why) => {
                e.question.fault = Some(why.clone());
                self.say_elsewhere(place, &why);
            }
            Asked::InDoubt => self.look(place, cx),
        }
        self.let_go(place);
        cx.notify();
    }
    pub fn open_chat(&mut self, cx: &mut Context<Self>) {
        let Some(n) = self.editor.question.opened else {
            return;
        };
        if let Some(link) = ducklink::mint(
            &self.session.chain,
            quickchat_contract::PROGRAM,
            &[&n.to_string()],
        ) {
            cx.host().visit(Visit::to(link, LinkPlace::Window));
        }
    }
}

fn asking_of(place: Place) -> impl Fn(&mut Sketches) -> Option<&mut Asking> + Copy + 'static {
    move |view| view.at(place).map(|e| &mut e.question.asking)
}

fn request(
    note: &str,
    link: &str,
    since: u64,
    selected: &Selection,
    guards: &[sketch_contract::Guard],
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

fn guard_json(guard: &sketch_contract::Guard) -> String {
    let fields: Vec<String> = guard.fields.iter().map(field_json).collect();
    let fields = fields.join(",");
    let (object, since) = (guard.object, guard.since);
    format!("{{\"object\":{object},\"since\":{since},\"fields\":[{fields}]}}")
}

fn field_json(field: &sketch_contract::Field) -> String {
    format!("\"{field:?}\"").to_lowercase()
}
