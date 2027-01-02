//! A file chosen as the next version of an app this network made, or as an app of its own to add: told
//! apart by what its code states of itself before the network keeps it, since it keeps it for good,
//! then judged beside what runs (README).
use std::cell::Cell;
use std::rc::Rc;

use program::requires::{self, Stated};
use program::schema::judge;
use program::{section, view as view_code};
use schedule_view::Reader;
use view::methods::{BlobBody, FileRead, FileRelease, NewBlob, Picked, PutBlobs, ReadFile};
use view::prelude::*;

use crate::own::Chosen;
use crate::pack::{self, Asked, Checked, Codes, Pack, Runs};
use crate::puts::Puts;
use crate::shelf::read_again;
use crate::{CHANGED, names};

pub(crate) enum Answer {
    /// The reader closed the picker.
    Nothing,
    Refused(Vec<String>),
    /// With the check of an app that runs already; one to add is found fit, or refused.
    Chosen(Box<Chosen>, Option<Box<Checked>>),
}

/// What a file holds: a program with what it states of itself, or a screen that has none behind it,
/// which states no name.
enum Built {
    App(Box<Stated>),
    Screen,
}

/// The visit that opened the chooser. Leaving it disarms the upload without dropping the picker's reply.
#[derive(Default)]
pub(crate) struct Picking(Rc<Cell<bool>>);

impl Picking {
    pub fn visit(&self) -> Visit {
        Visit(self.0.clone())
    }

    fn leave(&self) {
        self.0.set(true);
    }

    pub fn owns(&self, visit: &Visit) -> bool {
        Rc::ptr_eq(&self.0, &visit.0)
    }
}

impl Drop for Picking {
    fn drop(&mut self) {
        self.leave();
    }
}

#[derive(Clone)]
pub(crate) struct Visit(Rc<Cell<bool>>);

impl Visit {
    pub fn left(&self) -> bool {
        self.0.get()
    }
}

struct OpenFile<'a> {
    host: &'a Host,
    picked: Vec<Picked>,
}

impl Drop for OpenFile<'_> {
    fn drop(&mut self) {
        self.host
            .notify::<FileRelease>(self.picked.iter().map(|file| file.file).collect());
    }
}

async fn part(host: &Host, picked: &Picked, len: u64) -> Result<Vec<u8>, Error> {
    let asked = ReadFile {
        file: picked.file,
        offset: 0,
        len: len.min(picked.size),
    };
    host.ask::<FileRead>(asked).await
}

/// None for a file that is no app. Its first bytes say so before all of it is read, however large.
async fn built(host: &Host, picked: &Picked) -> Result<Option<Built>, Error> {
    let head = part(host, picked, section::MODULE.len() as u64).await?;
    if head != section::MODULE {
        return Ok(None);
    }
    let code = part(host, picked, picked.size).await?;
    let stated = section::find(&code, requires::SECTION).map(<[u8]>::to_vec);
    let built = match judge::needs(Ok(stated), &picked.name) {
        Ok(Some(stated)) => Some(Built::App(Box::new(stated))),
        Ok(None) => section::find(&code, view_code::MANIFEST_SECTION).map(|_| Built::Screen),
        Err(_) => None,
    };
    Ok(built)
}

/// Whether `built` is a version of `app`: by the name the network runs it under, or by the one its
/// running code states, where the network gave it another.
async fn is_of(host: &Host, app: &str, runs: &Runs, built: &Built) -> bool {
    let named = match built {
        Built::Screen => return runs.is_view,
        Built::App(_) if runs.is_view => return false,
        Built::App(stated) => &stated.id,
    };
    if named.as_deref() == Some(app) {
        return true;
    }
    let live = Codes::of(host).stated(&runs.code).await;
    named.is_some() && live.id == *named
}

enum NotFor<'a> {
    Unnamed,
    Invalid(&'a str),
    InTheList(&'a str),
    NotOfOurOwn(&'a str),
    WrongApp {
        named: Option<&'a str>,
        title: &'a str,
    },
    Changed,
}

impl NotFor<'_> {
    fn says(self, file: &str) -> String {
        match self {
            Self::Unnamed => say!(file_does_not_say_what, file),
            Self::Invalid(id) => say!(file_has_invalid_app_name, file, id),
            Self::InTheList(title) => say!(file_is_title_which_is, file, title),
            Self::NotOfOurOwn(id) => {
                let name = design::program_name(id);
                say!(file_is_called_id_app, file, id, name)
            }
            Self::WrongApp {
                named: Some(id),
                title,
            } => say!(file_is_id_not_title, file, id, title),
            Self::WrongApp { named: None, title } => say!(file_does_not_say_which, file, title),
            Self::Changed => CHANGED.to_owned(),
        }
    }
}

/// The app the file is for: the one on the pane, else the one the file names.
async fn is_for<'a>(
    host: &Host,
    pack: &'a Pack,
    app: Option<String>,
    built: &'a Built,
) -> Result<String, NotFor<'a>> {
    let named = match built {
        Built::App(stated) => stated.id.as_deref(),
        Built::Screen => None,
    };
    let Some(app) = app else {
        let id = named.ok_or(NotFor::Unnamed)?;
        let is_valid = program::is_id(id) && !abi::owned_by_the_kernel(id);
        if !is_valid {
            return Err(NotFor::Invalid(id));
        }
        if let Some(name) = pack.own_name(id) {
            return Ok(name.to_owned());
        }
        let listed = pack.offer(id).or_else(|| pack.runs_otherwise_named(id));
        return Err(match listed {
            Some(listed) => NotFor::InTheList(pack.title(&listed.id)),
            None if pack.runs.contains_key(id) => NotFor::InTheList(pack.title(id)),
            None => NotFor::NotOfOurOwn(id),
        });
    };
    let Some((id, runs)) = pack.runs.get_key_value(&app).filter(|_| pack.is_own(&app)) else {
        return Err(NotFor::Changed);
    };
    if is_of(host, &app, runs, built).await {
        return Ok(app);
    }
    Err(NotFor::WrongApp {
        named,
        title: pack.called(id),
    })
}

/// `app` is the one on whose pane the reader chooses, none where they add one.
pub(crate) async fn choose(
    host: Host,
    reader: Reader,
    pack: Pack,
    app: Option<String>,
    picked: impl Future<Output = Result<Vec<Picked>, Error>>,
    visit: Visit,
    puts: Puts,
) -> Result<Answer, Error> {
    let picked = picked.await?;
    if picked.is_empty() {
        return Ok(Answer::Nothing);
    }
    let file = OpenFile {
        host: &host,
        picked,
    };
    if visit.left() {
        return Ok(Answer::Nothing);
    }
    takes(&host, &reader, pack, app, file, || visit.left(), puts).await
}

fn refused(why: impl Into<String>) -> Result<Answer, Error> {
    Ok(Answer::Refused(vec![why.into()]))
}

async fn takes(
    host: &Host,
    reader: &Reader,
    pack: Pack,
    app: Option<String>,
    file: OpenFile<'_>,
    left: impl Fn() -> bool,
    puts: Puts,
) -> Result<Answer, Error> {
    let picked = &file.picked[0];
    let name = picked.name.clone();
    let len = picked.size;
    let Some(built) = built(host, picked).await? else {
        return refused(say!(file_is_no_app, file = name));
    };
    if left() {
        return Ok(Answer::Nothing);
    }
    let pack = read_again(host, reader, pack).await?;
    if let Some(refusal) = pack.unread.clone() {
        return Err(refusal);
    }
    let app = match is_for(host, &pack, app, &built).await {
        Ok(app) => app,
        Err(why) => return refused(why.says(&name)),
    };
    let was_running = pack.runs.contains_key(&app);
    if pack.change_is_pending(&app) {
        return refused(say!(another_change_to_title_is, title = pack.called(&app)));
    }
    if let Some(refusal) = first_needs(&pack, &app, &built) {
        return Ok(refusal);
    }
    if left() {
        return Ok(Answer::Nothing);
    }
    let code = NewBlob {
        kind: programs_role::CODE_KIND.to_owned(),
        body: BlobBody::Picked {
            file: picked.file,
            offset: 0,
            len: picked.size,
        },
    };
    let held = puts.put(host, PutBlobs { blobs: vec![code] }).await;
    drop(file);
    let held = held?;
    if left() {
        return Ok(Answer::Nothing);
    }
    let Some(held) = held.into_iter().next().map(abi::BlobId::Sha256) else {
        return refused(CHANGED);
    };
    let pack = read_again(host, reader, pack).await?;
    if let Some(refusal) = pack.unread.clone() {
        return Err(refusal);
    }
    let changed = [
        was_running != pack.runs.contains_key(&app),
        pack.own_name(&app) != Some(app.as_str()),
        pack.change_is_pending(&app),
    ];
    if changed.contains(&true) {
        return refused(CHANGED);
    }
    if let Some(refusal) = first_needs(&pack, &app, &built) {
        return Ok(refusal);
    }
    if left() {
        return Ok(Answer::Nothing);
    }
    let (roles, needs) = match built {
        Built::App(stated) => (stated.fills, stated.programs),
        Built::Screen => (Vec::new(), Vec::new()),
    };
    let chosen = Chosen {
        code: schedule_view::code_id(&held),
        file: name,
        len,
        introduction: match was_running {
            true => None,
            false => Some(names::introduction(host, &app, held).await),
        },
        app: app.clone(),
        roles,
        needs,
    };
    if pack
        .runs
        .get(&app)
        .is_some_and(|runs| runs.code == chosen.code)
    {
        return refused(say!(this_is_version_that_runs));
    }
    let mut pack = pack;
    pack.chooses(Some(chosen.clone()));
    if was_running {
        let checked = pack::check(host, &pack, Asked::App(app), puts).await?;
        return Ok(Answer::Chosen(Box::new(chosen), Some(Box::new(checked))));
    }
    let checked = pack::check_adding(host, &pack, std::slice::from_ref(&app), puts).await?;
    Ok(match checked.keeps.is_empty() {
        true => Answer::Chosen(Box::new(chosen), None),
        false => Answer::Refused(checked.keeps),
    })
}

fn first_needs(pack: &Pack, app: &str, built: &Built) -> Option<Answer> {
    let Built::App(stated) = built else {
        return None;
    };
    if pack.runs.contains_key(app) {
        return None;
    }
    let missing = pack.missing_for_first(app, stated);
    (!missing.is_empty()).then_some(Answer::Refused(missing))
}
