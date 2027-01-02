//! A file chosen as the next version of an app this network made: told apart by what its code states
//! of itself before the network keeps it, since it keeps it for good, then judged beside what runs
//! (README).
use program::requires::{self, Stated};
use program::schema::judge;
use program::{section, view as view_code};
use schedule_view::Reader;
use view::methods::{BlobBody, FileRead, FileRelease, NewBlob, Picked, PutBlobs, ReadFile};
use view::prelude::*;

use crate::CHANGED;
use crate::own::Chosen;
use crate::pack::{self, Asked, Checked, Codes, Pack, Runs};
use crate::puts::Puts;
use crate::shelf::read_again;

pub(crate) enum Answer {
    /// The reader closed the picker.
    Nothing,
    Refused(String),
    Chosen(Chosen, Box<Checked>),
}

/// What a file holds: a program with what it states of itself, or a screen that has none behind it,
/// which states no name.
enum Built {
    App(Box<Stated>),
    Screen,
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
    if let Ok(Some(stated)) = judge::needs(Ok(stated), "") {
        return Ok(Some(Built::App(Box::new(stated))));
    }
    let screen = section::find(&code, view_code::MANIFEST_SECTION);
    Ok(screen.map(|_| Built::Screen))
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

pub(crate) async fn choose(
    host: Host,
    reader: Reader,
    pack: Pack,
    app: String,
    picked: impl Future<Output = Result<Vec<Picked>, Error>>,
    puts: Puts,
) -> Result<Answer, Error> {
    let Some(picked) = picked.await?.into_iter().next() else {
        return Ok(Answer::Nothing);
    };
    let answer = takes(&host, &reader, pack, app, &picked, puts).await;
    host.notify::<FileRelease>(vec![picked.file]);
    answer
}

async fn takes(
    host: &Host,
    reader: &Reader,
    pack: Pack,
    app: String,
    picked: &Picked,
    puts: Puts,
) -> Result<Answer, Error> {
    let file = &picked.name;
    let Some(runs) = pack.runs.get(&app) else {
        return Ok(Answer::Refused(CHANGED.to_owned()));
    };
    let Some(built) = built(host, picked).await? else {
        return Ok(Answer::Refused(say!(file_is_no_app, file)));
    };
    if !is_of(host, &app, runs, &built).await {
        let title = pack.called(&app);
        let id = match built {
            Built::App(stated) => stated.id,
            Built::Screen => None,
        };
        return Ok(Answer::Refused(match id {
            Some(id) => say!(file_is_id_not_title, file, id, title),
            None => say!(file_does_not_say_which, file, title),
        }));
    }
    let code = NewBlob {
        kind: programs_role::CODE_KIND.to_owned(),
        body: BlobBody::Picked {
            file: picked.file,
            offset: 0,
            len: picked.size,
        },
    };
    let held = puts.put(host, PutBlobs { blobs: vec![code] }).await?;
    let code = held.into_iter().next().map(abi::BlobId::Sha256);
    let code = code.map(|code| schedule_view::code_id(&code));
    let (roles, needs) = match built {
        Built::App(stated) => (stated.fills, stated.programs),
        Built::Screen => (Vec::new(), Vec::new()),
    };
    let chosen = Chosen {
        code: code.unwrap_or_default(),
        file: file.clone(),
        len: picked.size,
        app: app.clone(),
        roles,
        needs,
    };
    let shown = Pack {
        chosen: Some(chosen.clone()),
        ..pack
    };
    let pack = read_again(host, reader, shown).await?;
    if pack.code(&app) == Some(&chosen.code) {
        return Ok(Answer::Refused(say!(this_is_version_that_runs).to_owned()));
    }
    let comes_first = pack.coming(&app).is_some() || pack.vote_to_remove(&app).is_some();
    if comes_first || !pack.is_own(&app) || !pack.runs.contains_key(&app) {
        return Ok(Answer::Refused(CHANGED.to_owned()));
    }
    let checked = pack::check(host, &pack, Asked::App(app), puts).await?;
    Ok(Answer::Chosen(chosen, Box::new(checked)))
}
