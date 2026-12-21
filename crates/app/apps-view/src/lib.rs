//! Apps: the first-party apps the connected node's catalog offers beside what this network runs,
//! adding one (its code put from the node's archive, then each name scheduled by its holder or the
//! validators' vote), and the updates the release program holds for what runs (README).
use programs::{Change, Holder, NOTICE, Programs};
use release::Release;
use serde::{Deserialize, Serialize};
use valset::{Motion, Valset};
use view::methods::catalog::{CatalogAsk, CatalogCode, CatalogPut, Offered};
use view::methods::{ChainCatalog, Changes, HostSession, OpCatalogPut, Session, Submit, Submitted};
use view::prelude::*;

#[cfg(test)]
mod tests;
mod ui;

pub const PAGE: u32 = 50;
pub const VOTE_FLOOR: u64 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    All,
    Running,
    ToAdd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Held,
    Vote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Adds {
    By(Way),
    NotYours,
    AtFounding,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub height: u64,
    pub offered: Vec<Offered>,
    pub running: Vec<String>,
    pub landing: Vec<(String, u64)>,
    pub voice: bool,
    pub plan: Option<Plan>,
    #[serde(default)]
    pub updates: Vec<Update>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub app: String,
    pub arrival: u64,
    pub channel: String,
    pub release: u64,
    pub note: String,
    pub stands: Stands,
    pub waits: bool,
    pub yours: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stands {
    Waits,
    Failed(String),
    Fetching,
    Setting,
    Lands(u64),
    Refused(String),
    ReadyToSet,
    Review(String),
}

impl Update {
    pub fn goes_by_update_all(&self) -> bool {
        self.waits && self.yours
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub adds: Vec<(String, Adds)>,
    pub refused: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Reader {
    account: Option<u64>,
    signer: Vec<u8>,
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
    updating: bool,
    #[serde(skip)]
    update_problem: Option<String>,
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
        cx.follow::<Changes<Release>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("release's changes", &refusal),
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
        let reader = Reader {
            account: session.account,
            signer: design::unhex(&session.signer).unwrap_or_default(),
        };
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
                if let Some(problem) = schedule(&host, change, way).await {
                    return Ok(Some(problem));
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

impl Apps {
    fn update_all(&mut self, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf.ready() else {
            return;
        };
        let any = shelf.updates.iter().any(Update::goes_by_update_all);
        if !any {
            return;
        }
        if self.updating {
            return;
        }
        self.updating = true;
        self.update_problem = None;
        let host = cx.host();
        let work = async move {
            let mut after = None;
            loop {
                let sent = host
                    .ask::<Submit<Release>>(release::Op::GoLatest { after })
                    .await;
                if let Some(problem) = design::failure(&sent) {
                    return Ok(Some(problem));
                }
                let Ok(Submitted::Applied { output, .. }) = sent else {
                    return Ok(None);
                };
                after = abi::decode::<Option<String>>(&output)
                    .map_err(|refusal| view::host::malformed(refusal.sentence))?;
                if after.is_none() {
                    return Ok(None);
                }
            }
        };
        cx.land(work, |view, answer: Result<Option<String>, Error>, cx| {
            view.updating = false;
            view.update_problem = match answer {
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

pub fn change(app: &Offered) -> Option<Change> {
    let code = code_of(&app.code)?;
    if app.view {
        let view = programs::View {
            name: app.id.clone(),
            view: code,
        };
        return Some(Change::SetView(view));
    }
    let entry = programs::Entry {
        program: app.id.clone(),
        code,
        params: app.params.clone(),
    };
    Some(match app.roles.is_empty() {
        true => Change::Set(entry),
        false => Change::Publish {
            entry,
            roles: app.roles.clone(),
        },
    })
}

pub fn op(change: Change, way: Way) -> programs::Op {
    let blocks = match way {
        Way::Held => NOTICE,
        Way::Vote => VOTE_FLOOR,
    };
    programs::Op::ScheduleOverIn {
        blocks,
        change,
        expected: None,
    }
}

fn code_of(code: &str) -> Option<abi::BlobId> {
    let (hash, digest) = code.split_once(':')?;
    let digest = design::unhex(digest)?;
    match hash {
        "sha256" => digest.try_into().ok().map(abi::BlobId::Sha256),
        "sha1" => digest.try_into().ok().map(abi::BlobId::Sha1),
        _ => None,
    }
}

fn steps(offered: &[Offered], plan: &Plan) -> Result<Vec<(Change, Way)>, String> {
    let mut steps = Vec::with_capacity(plan.adds.len());
    for (id, way) in &plan.adds {
        let app = offered.iter().find(|app| &app.id == id);
        let title = app.map_or(id.as_str(), |app| app.title.as_str());
        let way = match *way {
            Adds::By(way) => way,
            Adds::NotYours => {
                return Err(format!(
                    "{title} is not yours to add: its name is held by someone else."
                ));
            }
            Adds::AtFounding => {
                return Err(format!(
                    "{title} is added only when a network is founded: a new name has to name its owner."
                ));
            }
        };
        let Some(change) = app.and_then(change) else {
            return Err(format!("The node's catalog names no code for {title}."));
        };
        steps.push((change, way));
    }
    Ok(steps)
}

async fn schedule(host: &Host, change: Change, way: Way) -> Option<String> {
    let op = op(change, way);
    match way {
        Way::Held => design::failure(&host.ask::<Submit<Programs>>(op).await),
        Way::Vote => {
            let motion = Motion::Role {
                role: abi::role::PROGRAMS.into(),
                op: abi::encode(&op),
            };
            let sent = host.ask::<Submit<Valset>>(valset::Op::Vote(motion)).await;
            match vote_view::submitted(host, sent).await {
                Ok(vote_view::RoleVote::Applied) => None,
                Ok(waiting) => Some(waiting.message()),
                Err(problem) => Some(problem),
            }
        }
    }
}

fn named(change: &Change) -> Option<&str> {
    match change {
        Change::Set(entry) | Change::Publish { entry, .. } => Some(&entry.program),
        Change::SetView(view) => Some(&view.name),
        _ => None,
    }
}

async fn read_shelf(host: Host, reader: Reader, selected: Option<String>) -> Result<Shelf, Error> {
    let mut offered = Vec::new();
    let mut after = None;
    loop {
        let page = host
            .ask::<ChainCatalog>(CatalogAsk { after, limit: PAGE })
            .await?;
        offered.extend(page.offered);
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let (height, programs, views) = host.query(programs::ask::Roster).await?;
    let live: Vec<(String, abi::BlobId)> = programs
        .into_iter()
        .map(|entry| (entry.program, entry.code))
        .chain(views.into_iter().map(|view| (view.name, view.view)))
        .collect();
    let running: Vec<String> = live.iter().map(|(name, _)| name.clone()).collect();
    let pending = host
        .query_all(|after| programs::ask::Scheduled {
            page: programs::PageRequest {
                after,
                ..programs::PageRequest::every()
            },
        })
        .await?;
    let landing = pending
        .iter()
        .filter(|pending| pending.height > height)
        .filter_map(|pending| named(&pending.change).map(|name| (name.to_owned(), pending.height)))
        .collect();
    let voice = match reader.signer.is_empty() {
        true => false,
        false => !host
            .query(valset::ask::Voices {
                key: reader.signer.clone(),
            })
            .await?
            .is_empty(),
    };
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
            match way(&host, &reader, voice, app).await {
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
    let releases_run = running.iter().any(|name| name == release::PROGRAM);
    let updates = match releases_run {
        true => read_updates(&host, &reader, &live).await?,
        false => Vec::new(),
    };
    Ok(Shelf {
        height,
        offered,
        running,
        landing,
        voice,
        plan,
        updates,
    })
}

async fn read_updates(
    host: &Host,
    reader: &Reader,
    live: &[(String, abi::BlobId)],
) -> Result<Vec<Update>, Error> {
    let every = |after| release::PageRequest {
        after,
        ..release::PageRequest::every()
    };
    let latest = host
        .query_all(|after| release::ask::Latest {
            page: every(after),
            asker: reader.account,
        })
        .await?;
    let mut updates = Vec::new();
    for newest in latest {
        let arrived = newest.arrival;
        let Some((app, code)) = released_code(&arrived.released.what) else {
            continue;
        };
        let runs_it = live
            .iter()
            .any(|(name, live)| *name == app && *live == code);
        if runs_it {
            continue;
        }
        let Some(stands) = stands(&arrived.state) else {
            continue;
        };
        updates.push(Update {
            app,
            arrival: arrived.n,
            channel: arrived.released.channel,
            release: arrived.released.n,
            note: arrived.released.note,
            stands,
            waits: newest.waits_for_go,
            yours: newest.gives_go,
        });
    }
    Ok(updates)
}

fn released_code(what: &release::What) -> Option<(String, abi::BlobId)> {
    match what {
        release::What::Program { name, code, .. } => Some((name.clone(), code.blob)),
        release::What::View { name, code } => Some((name.clone(), code.blob)),
        release::What::Core { .. } => None,
    }
}

fn stands(state: &release::State) -> Option<Stands> {
    use release::State;
    Some(match state {
        State::Announced | State::Withdrawn => Stands::Waits,
        State::Failed { why } => Stands::Failed(why.clone()),
        State::Requesting => Stands::Fetching,
        State::Held => Stands::Setting,
        State::Scheduled { at } => Stands::Lands(*at),
        State::SetRefused { why } => Stands::Refused(why.clone()),
        State::ReadyToSet => Stands::ReadyToSet,
        State::Review { why, .. } => Stands::Review(why.clone()),
        State::Superseded => return None,
    })
}

async fn way(host: &Host, reader: &Reader, voice: bool, app: &Offered) -> Result<Adds, Error> {
    let (_, holder) = host.query(programs::ask::Owner(app.id.clone())).await?;
    let namespace = app.id.split_once('/').map(|(namespace, _)| namespace);
    if holder.is_none() && namespace.is_none() {
        return Ok(Adds::AtFounding);
    }
    let vote = match voice {
        true => Adds::By(Way::Vote),
        false => Adds::NotYours,
    };
    if !app.roles.is_empty() {
        return Ok(vote);
    }
    let holder = match (holder, namespace) {
        (Some(holder), _) => Some(holder),
        (None, Some(namespace)) => {
            let asked = programs::ask::Namespace(namespace.to_owned());
            host.query(asked).await?.1
        }
        (None, None) => None,
    };
    let held = match holder {
        Some(holder) => holds(host, reader, &holder).await?,
        None => reader.account.is_some(),
    };
    Ok(if held { Adds::By(Way::Held) } else { vote })
}

async fn holds(host: &Host, reader: &Reader, holder: &Holder) -> Result<bool, Error> {
    let Some(account) = reader.account else {
        return Ok(false);
    };
    Ok(match holder {
        Holder::Account(held) => *held == account,
        Holder::Accounts(held) => held.contains(&account),
        Holder::Group(group) => {
            let asked = ownership::ask::InGroup {
                group: *group,
                account,
            };
            host.query(asked).await?
        }
        Holder::Key(key) => {
            let asked = identity::ask::OfKey { key: key.clone() };
            host.query(asked).await? == Some(account)
        }
        Holder::Vote => false,
    })
}

export_view!(Apps);
