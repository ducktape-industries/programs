//! Apps: the first-party apps the connected node's catalog offers beside what this network runs, and
//! adding one (its code put from the node's archive, then each name scheduled by its holder or the
//! validators' vote) (README).
use programs_contract::{Change, Contract as Programs, NOTICE};
use schedule_view::{Reader, VOTE_FLOOR, Way, Whose};
use serde::{Deserialize, Serialize};
use view::methods::catalog::{CatalogCode, CatalogPut, Offered};
use view::methods::{Changes, HostSession, OpCatalogPut, Session};
use view::prelude::*;
use vote_view::RoleVote;

#[cfg(test)]
mod tests;
mod ui;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    All,
    Running,
    ToAdd,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub height: u64,
    pub offered: Vec<Offered>,
    pub running: Vec<String>,
    pub landing: Vec<(String, u64)>,
    pub voice: bool,
    pub plan: Option<Plan>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub adds: Vec<(String, Whose)>,
    pub refused: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Apps {
    shelf: Reread<Shelf>,
    selected: Option<String>,
    filter: Filter,
    opened: bool,
    #[serde(skip)]
    search: TextField,
    #[serde(skip)]
    reader: Reader,
    #[serde(skip)]
    adding: Option<String>,
    #[serde(skip)]
    problem: Option<String>,
}

impl View for Apps {
    const NAME: &'static str = "Apps";
    const DESCRIPTION: &'static str = "The apps this node offers beside what the network runs, and adding one with what it needs.";
    const ICON: &'static str = "icons/package.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<Changes<Programs>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("programs' changes", &refusal),
        })
        .detach();
        self.reread(cx);
    }
}

impl Apps {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.shelf,
            |view, cx| read_shelf(cx.host(), view.reader.clone(), view.selected.clone()),
            Self::reread,
        );
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let reader = Reader::of(&session);
        if reader != self.reader {
            self.reader = reader;
            self.reread(cx);
        }
    }

    fn select(&mut self, id: String, cx: &mut Context<Self>) {
        self.opened = true;
        self.problem = None;
        if self.selected.as_ref() != Some(&id) {
            self.selected = Some(id);
            self.reread(cx);
        }
        cx.notify();
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.opened = false;
        cx.notify();
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf.ready() else {
            return;
        };
        let Some(plan) = shelf.plan.clone() else {
            return;
        };
        if self.adding.is_some() {
            return;
        }
        let steps = match steps(&shelf.offered, &plan) {
            Ok(steps) => steps,
            Err(problem) => {
                self.problem = Some(problem);
                cx.notify();
                return;
            }
        };
        self.adding = Some(plan.id.clone());
        self.problem = None;
        let host = cx.host();
        let codes = plan
            .adds
            .iter()
            .filter_map(|(id, _)| shelf.offered.iter().find(|app| &app.id == id))
            .map(|app| CatalogCode {
                code: app.code.clone(),
                len: app.code_len,
            })
            .collect();
        let work = async move {
            host.ask::<OpCatalogPut>(CatalogPut { codes }).await?;
            for (change, way) in steps {
                match schedule_view::send(&host, op(change, way), way).await {
                    Ok(RoleVote::Applied) => {}
                    Ok(waiting) => return Ok(Some(waiting.message())),
                    Err(problem) => return Ok(Some(problem)),
                }
            }
            Ok(None)
        };
        cx.land(work, |view, answer: Result<Option<String>, Error>, cx| {
            view.adding = None;
            view.problem = match answer {
                Ok(problem) => problem,
                Err(refusal) => Some(design::sentence(&refusal)),
            };
            cx.notify();
            view.reread(cx);
        })
        .detach();
        cx.notify();
    }
}

pub fn adding<'a>(
    offered: &'a [Offered],
    running: &[String],
    id: &str,
) -> Option<Vec<&'a Offered>> {
    let app = offered.iter().find(|offered| offered.id == id)?;
    let adding = offered
        .iter()
        .filter(|offered| offered.id == app.id || app.needs.contains(&offered.id))
        .filter(|offered| !running.contains(&offered.id))
        .collect();
    Some(adding)
}

pub fn op(change: Change, way: Way) -> programs_contract::Op {
    let blocks = match way {
        Way::Held => NOTICE,
        Way::Vote => VOTE_FLOOR,
    };
    programs_contract::Op::ScheduleOverIn {
        blocks,
        change,
        expected: None,
    }
}

fn steps(offered: &[Offered], plan: &Plan) -> Result<Vec<(Change, Way)>, String> {
    let mut steps = Vec::with_capacity(plan.adds.len());
    for (id, way) in &plan.adds {
        let app = offered.iter().find(|app| &app.id == id);
        let title = app.map_or(id.as_str(), |app| app.title.as_str());
        let way = match *way {
            Whose::By(way) => way,
            Whose::NotYours => {
                return Err(format!(
                    "{title} is not yours to add: its name is held by someone else."
                ));
            }
            Whose::AtFounding => {
                return Err(format!(
                    "{title} is added only when a network is founded: a new name has to name its owner."
                ));
            }
        };
        let Some(change) = app.and_then(schedule_view::adds) else {
            return Err(format!("The node's catalog names no code for {title}."));
        };
        steps.push((change, way));
    }
    Ok(steps)
}

async fn read_shelf(host: Host, reader: Reader, selected: Option<String>) -> Result<Shelf, Error> {
    let offered = schedule_view::offered(&host).await?;
    let (height, programs, views) = host.query(programs_contract::ask::Roster).await?;
    let running: Vec<String> = programs
        .into_iter()
        .map(|entry| entry.program)
        .chain(views.into_iter().map(|view| view.name))
        .collect();
    let pending = host
        .query_all(|after| programs_contract::ask::Scheduled {
            page: programs_contract::PageRequest {
                after,
                ..programs_contract::PageRequest::every()
            },
        })
        .await?;
    let landing = pending
        .iter()
        .filter(|pending| pending.height > height)
        .filter(|pending| pending.change.code().is_some())
        .map(|pending| (pending.change.program().to_owned(), pending.height))
        .collect();
    let voice = !schedule_view::voices(&host, &reader).await?.is_empty();
    let picked = selected.or_else(|| {
        offered
            .iter()
            .find(|app| !running.contains(&app.id))
            .map(|app| app.id.clone())
    });
    let mut plan = None;
    if let Some(id) = picked
        && let Some(apps) = adding(&offered, &running, &id)
    {
        let mut adds = Vec::with_capacity(apps.len());
        let mut refused = None;
        for app in apps {
            let publishes = !app.roles.is_empty();
            match schedule_view::whose(&host, &reader, voice, &app.id, publishes).await {
                Ok(way) => adds.push((app.id.clone(), way)),
                Err(refusal) => {
                    refused = Some(design::sentence(&refusal));
                    adds.clear();
                    break;
                }
            }
        }
        plan = Some(Plan { id, adds, refused });
    }
    Ok(Shelf {
        height,
        offered,
        running,
        landing,
        voice,
        plan,
    })
}

export_view!(Apps);
