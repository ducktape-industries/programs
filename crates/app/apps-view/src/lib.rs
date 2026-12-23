//! Apps: the first-party apps the connected node's catalog offers beside what this network runs, and
//! adding one (its code put from the node's archive, then each name scheduled by its holder or the
//! validators' vote), with the part of it that runs on a node (README).
use futures::future::try_join_all;
use hosting_view::{Hosted, Press, stopped};
use programs_contract::{Change, NOTICE};
use schedule_view::{Reader, VOTE_FLOOR, Way, Whose};
use serde::{Deserialize, Serialize};
use view::methods::catalog::{CatalogCode, CatalogPut, Offered};
use view::methods::{HostSession, OpCatalogPut, Session};
use view::prelude::*;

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
    pub on_no_node: Vec<String>,
    pub voice: bool,
    pub plan: Option<Plan>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub code: String,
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
    #[serde(skip)]
    hosted: Reread<Part>,
    #[serde(skip)]
    pressing: Option<Task<()>>,
    #[serde(skip)]
    press_problem: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct Part {
    program: String,
    hosted: Option<Hosted>,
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
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        self.reread(cx);
    }
}

impl Apps {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.shelf,
            |view, reading| read_shelf(reading.host(), view.reader.clone(), view.selected.clone()),
            Self::reread,
            Self::read_part,
        );
    }

    fn read_part(&mut self, cx: &mut Context<Self>) {
        let Some((program, code)) = self.shelf.ready().and_then(Shelf::planned) else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.hosted,
            |view, reading| {
                let read =
                    hosting_view::read(reading.host(), view.reader.clone(), program.clone(), code);
                async move {
                    let hosted = read.await?;
                    Ok(Part { program, hosted })
                }
            },
            Self::read_part,
        );
    }

    fn part(&self, program: &str) -> Option<&Hosted> {
        let part = self.hosted.ready()?;
        part.hosted.as_ref().filter(|_| part.program == program)
    }

    fn press(&mut self, press: Press, cx: &mut Context<Self>) {
        let Some((program, _)) = self.shelf.ready().and_then(Shelf::planned) else {
            return;
        };
        self.press_problem = None;
        let sent = hosting_view::send(cx.host(), program, press);
        self.pressing = Some(cx.land(sent, |view, answer, cx| {
            view.pressing = None;
            view.press_problem = answer.unwrap_or_else(|refusal| Some(design::sentence(&refusal)));
            cx.notify();
            view.reread(cx);
        }));
        cx.notify();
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
        self.press_problem = None;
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
        let apps: Vec<&Offered> = (plan.adds.iter())
            .filter_map(|(id, _)| shelf.offered.iter().find(|app| &app.id == id))
            .collect();
        let voted: Vec<(String, String)> = (apps.iter())
            .filter(|app| shelf.voice && !app.view)
            .map(|app| (app.id.clone(), app.code.clone()))
            .collect();
        let codes = (apps.iter())
            .map(|app| CatalogCode {
                code: app.code.clone(),
                len: app.code_len,
            })
            .collect();
        let work = async move {
            host.ask::<OpCatalogPut>(CatalogPut { codes }).await?;
            for (program, code) in voted {
                let Some(row) = hosting_view::lacks(&host, &program, &code).await? else {
                    continue;
                };
                if let Some(why) = hosting_view::allow(&host, &row.lacks).await {
                    return Ok(Some(why));
                }
            }
            for (change, way) in steps {
                if let Some(why) = stopped(schedule_view::send(&host, op(change, way), way).await) {
                    return Ok(Some(why));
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

impl Shelf {
    fn planned(&self) -> Option<(String, String)> {
        let plan = self.plan.as_ref()?;
        let app = self.offered.iter().find(|app| app.id == plan.id)?;
        (!app.view).then(|| (plan.id.clone(), plan.code.clone()))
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
    let live: Vec<(String, String)> = (programs.iter())
        .map(|entry| (entry.program.clone(), schedule_view::code_id(&entry.code)))
        .collect();
    let on_no_node = on_no_node(&host, &live).await?;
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
        let runs = live.into_iter().find(|(program, _)| *program == id);
        let offers = || offered.iter().find(|app| app.id == id);
        let code = match runs {
            Some((_, code)) => code,
            None => offers().map(|app| app.code.clone()).unwrap_or_default(),
        };
        plan = Some(Plan {
            id,
            code,
            adds,
            refused,
        });
    }
    Ok(Shelf {
        height,
        offered,
        running,
        landing,
        on_no_node,
        voice,
        plan,
    })
}

async fn on_no_node(host: &Host, live: &[(String, String)]) -> Result<Vec<String>, Error> {
    let mut rows = Vec::new();
    let mut after = None;
    loop {
        let (_, page, next) = host
            .query(halo_contract::ask::GrantsOf { after, limit: None })
            .await?;
        rows.extend(page.into_iter().map(|row| row.program));
        match next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    rows.retain(|program| live.iter().any(|(runs, _)| runs == program));
    let slots = rows.into_iter().map(|program| async move {
        let asked = halo_contract::ask::SlotsOf {
            program: program.clone(),
            after: None,
            limit: Some(1),
        };
        let (_, slots, _) = host.query(asked).await?;
        Ok(slots.is_empty().then_some(program))
    });
    let read: Result<Vec<Option<String>>, Error> = try_join_all(slots).await;
    Ok(read?.into_iter().flatten().collect())
}

export_view!(Apps);
