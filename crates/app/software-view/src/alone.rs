//! What whoever holds an app this network made does to it with nobody asked, as `programs` lets them:
//! putting a version on, putting the one before back, and taking the app off (README).
use programs_role::{Change, NOTICE, Step, act};
use schedule_view::{Reader, Way, Whose};
use updating::Update;
use view::host::needs_press;
use view::prelude::*;
use vote_view::Undone;

use crate::asking::Prepared;
use crate::pack::Pack;
use crate::shelf::read_again;
use crate::{CHANGED, Went};

/// What the reader may do to an app this network made with nobody asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct May {
    pub changes: bool,
    /// An app that fills a role, or that the network tells of every op, goes by the validators' vote
    /// whoever holds it.
    pub removes: bool,
}

pub async fn may(host: &Host, reader: &Reader, pack: &Pack, app: &str) -> Result<May, Error> {
    let own = pack.offer(app).filter(|_| pack.is_own(app));
    let Some(offer) = own.filter(|_| pack.unread.is_none()) else {
        return Ok(May::default());
    };
    let changes = pack.whose(host, reader, offer).await? == Whose::By(Way::Held);
    let names = schedule_view::all_of_each(host, &[app.to_owned()]).await?;
    let hears_all = names.iter().flatten().any(|name| name.hears_all);
    let fills_a_role = pack.roles.iter().any(|(_, program)| program == app);
    Ok(May {
        changes,
        removes: changes && !hears_all && !fills_a_role,
    })
}

/// The one change to one app that is all `update` brings.
fn only_change(update: &Update) -> Option<&Step> {
    let is_all = *update
        == Update {
            programs: update.programs.clone(),
            ..Update::default()
        };
    let mut steps = update.programs.values();
    match (steps.next(), steps.next()) {
        (Some(step), None) if is_all && step.after.is_empty() => Some(step),
        _ => None,
    }
}

/// Sends `update` as the reader where they may make it alone. None where it takes a vote.
pub async fn sends(
    host: &Host,
    reader: &Reader,
    pack: &Pack,
    update: &Update,
) -> Result<Option<Went>, Error> {
    let Some(step) = only_change(update) else {
        return Ok(None);
    };
    let may = may(host, reader, pack, step.change.program()).await?;
    let goes = match step.change.code() {
        Some(_) => may.changes,
        None => may.removes,
    };
    if !goes {
        return Ok(None);
    }
    let schedule = act::Schedule {
        blocks: NOTICE,
        changes: vec![step.clone()],
    };
    let sent = host.past(needs_press).send(schedule).await;
    let undone: Vec<Undone> = Undone::of(&sent).into_iter().collect();
    Ok(Some(undone.into()))
}

/// Takes the app off as it was shown, with everything it keeps.
pub async fn remove(
    host: Host,
    reader: Reader,
    pack: Pack,
    app: String,
) -> Result<Prepared, Error> {
    let shown = pack.code(&app).map(str::to_owned);
    let pack = read_again(&host, &reader, pack).await?;
    let is_as_shown = pack.is_at_rest(&app) && pack.code(&app) == shown.as_deref();
    let is_view = pack.runs.get(&app).filter(|_| is_as_shown);
    let Some(is_view) = is_view.map(|runs| runs.is_view) else {
        return Ok(Prepared::refused(CHANGED.said()));
    };
    let title = pack.title(&app);
    let (change, says) = match is_view {
        true => (
            Change::RemoveView(app.clone()),
            say!(this_removes_title, title),
        ),
        false => (
            Change::Remove(app.clone()),
            say!(this_removes_title_with_all, title),
        ),
    };
    let step = Step {
        change,
        expected: pack.expected(&app),
        after: Vec::new(),
    };
    let update = Update {
        programs: [(app, step)].into(),
        ..Update::default()
    };
    Ok(match sends(&host, &reader, &pack, &update).await? {
        Some(went) => Prepared::Ends(went),
        None => Prepared::of(&update, &says),
    })
}
