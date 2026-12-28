//! Freeze the subject at compose time. A later receipt can resolve a name but not replace the
//! subject. Whom to ask is chosen from harness's first page, or found by name where more answer.
use crate::{
    Panel, Place, Sketches,
    pending::{Basis, Settlement},
    scene::Selection,
};
use harness_contract::{AskableAgent, PageRequest, ask};
use quickchat_ask::{Asked, Asking};
use sketch_contract::Address;

use view::prelude::*;

/// The control that names the agent chosen, and the list it opens.
pub const AGENT: &str = "agent";
const SELECTION_LOST: &str =
    "The selection wasn't saved. Select the objects again; your question is still here.";

#[derive(Default)]
pub struct Question {
    pub note: TextField,
    pub agents: Vec<AskableAgent>,
    pub goes_on: bool,
    pub chosen: Option<u64>,
    pub loading: Option<Task<()>>,
    pub fault: Option<String>,
    pub subject: String,
    pub basis: Basis,
    pub selected: Selection,
    pub queued: bool,
    pub asking: Asking,
    pub opened: Option<u64>,
    pub choosing: Option<Choosing>,
}

/// The list of whom to ask while it is open: the first page, and where more answer than that lists,
/// those a typed name finds.
#[derive(Default)]
pub struct Choosing {
    pub over: Option<Bounds<Pixels>>,
    pub active: usize,
    pub typed: TextField,
    pub scroll: UniformListScrollHandle,
    asked: String,
    found: Option<Result<Vec<AskableAgent>, Error>>,
    finding: Option<Task<()>>,
    /// Enter came before those the name finds did.
    is_entered: bool,
}
impl Choosing {
    fn name(&self) -> String {
        self.typed.text().trim().to_owned()
    }
    pub fn is_answered(&self) -> bool {
        self.finding.is_none()
    }
    pub fn refused(&self) -> Option<&Error> {
        self.found.as_ref().and_then(|found| found.as_ref().err())
    }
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
    /// The agents the open list holds.
    pub fn listed(&self) -> &[AskableAgent] {
        let found = (self.choosing.as_ref()).and_then(|choosing| choosing.found.as_ref());
        match found {
            Some(Ok(found)) => found,
            Some(Err(_)) => &[],
            None => &self.agents,
        }
    }
    pub fn agent(&self) -> Option<&AskableAgent> {
        self.agents.iter().find(|a| Some(a.agent) == self.chosen)
    }
    pub fn choose(&mut self, agent: AskableAgent) {
        self.chosen = Some(agent.agent);
        self.choosing = None;
        if self.agent().is_none() {
            self.agents.push(agent);
        }
    }
    /// Enter in the open list: the one it stands on, once those the typed name finds are here.
    pub fn enter(&mut self) {
        let Some(choosing) = &mut self.choosing else {
            return;
        };
        choosing.is_entered = !choosing.is_answered();
        if choosing.is_entered {
            return;
        }
        let active = choosing.active;
        if let Some(agent) = self.listed().get(active).cloned() {
            self.choose(agent);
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
    pub fn toggle_agents(&mut self, cx: &mut Context<Self>) {
        let q = &mut self.editor.question;
        q.choosing = match q.choosing {
            Some(_) => None,
            None => {
                let chosen = q.agents.iter().position(|a| Some(a.agent) == q.chosen);
                let choosing = Choosing {
                    active: chosen.unwrap_or_default(),
                    ..Choosing::default()
                };
                (choosing.scroll).scroll_to_item(choosing.active, ScrollStrategy::Nearest);
                Some(choosing)
            }
        };
        cx.notify();
    }
    pub fn place_agents(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choosing = self.editor.question.choosing.as_mut();
        if let Some(choosing) = choosing.filter(|choosing| choosing.over.is_none()) {
            choosing.over = Some(over);
            window.focus(design::picker_search(AGENT));
            cx.notify();
        }
    }
    /// The open list stands on another line: the first of what is typed, once that is another name.
    pub fn move_in_agents(&mut self, active: usize, cx: &mut Context<Self>) {
        let q = &mut self.editor.question;
        let Some(choosing) = &mut q.choosing else {
            return;
        };
        choosing.active = active;
        let is_another_name = choosing.name() != choosing.asked;
        if is_another_name & q.goes_on {
            self.find_agent(cx);
        }
        cx.notify();
    }
    pub fn find_agent(&mut self, cx: &mut Context<Self>) {
        let Some(place) = self.editor.place else {
            return;
        };
        let Some(choosing) = &mut self.editor.question.choosing else {
            return;
        };
        let starts = choosing.name();
        choosing.asked = starts.clone();
        choosing.is_entered = false;
        choosing.finding = None;
        cx.notify();
        if starts.is_empty() {
            choosing.found = None;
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
        choosing.finding = Some(cx.land(read, move |v, found, cx| {
            let Some(e) = v.at(place) else {
                return;
            };
            let q = &mut e.question;
            let Some(choosing) = &mut q.choosing else {
                return;
            };
            choosing.finding = None;
            choosing.found = Some(found.map(|found| found.items));
            if choosing.is_entered {
                q.enter();
            }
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
            let runs_as = self.session.quickchat_runs_as.clone();
            return quickchat_ask::again(self, asking, runs_as, landed, cx);
        }
        let ready = !q.basis.failed && q.basis.waiting.is_empty();
        let Some(agent) = q.chosen.filter(|_| ready) else {
            return;
        };
        let note = q.note.text().trim().to_owned();
        let about = match q.selected.is_empty() {
            true => Address::Board(place.1),
            false => Address::Objects {
                board: place.1,
                change: q.basis.newest(),
                objects: q.selected.clone(),
            },
        };
        let Some(link) = self.session.link(&about) else {
            return;
        };
        let text = format!("{note}\n\n{link}");
        let Some(q) = self.at(place).map(|e| &mut e.question) else {
            return;
        };
        q.queued = false;
        q.fault = None;
        let runs_as = self.session.quickchat_runs_as.clone();
        quickchat_ask::ask(self, asking, runs_as, agent, text, landed, cx);
        cx.notify();
    }
    /// Looks whether the question in doubt on `place` was posted.
    pub fn look(&mut self, place: Place, cx: &mut Context<Self>) {
        let asking = asking_of(place);
        let landed = move |v: &mut Self, _: &str, asked: Asked, cx: &mut Context<Self>| {
            v.asked(place, asked, cx)
        };
        let runs_as = self.session.quickchat_runs_as.clone();
        quickchat_ask::look(self, asking, runs_as, landed, cx);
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
