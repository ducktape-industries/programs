//! Taking an app's last update back: whether the version before may run over what the newer one wrote,
//! which running apps need the newer one, and sending that version back in (README).
use std::collections::BTreeMap;

use program::schema::judge::{self, NoWayBack, Reason};
use program::schema::{CALLS_SECTION, SECTION};
use schedule_view::{Reader, Whose};
use view::methods::catalog::Offered;
use view::prelude::*;

use crate::pack::{Asked, Checked, Codes, Next, Pack, Set};
use crate::shelf::read_again;
use crate::ui::joined;
use crate::{CHANGED, Sending, Went, pack, send};

const NOT_YOURS: &str = "Its holder or the validators' vote undoes it.";
const VOTED: &str =
    "Your vote to undo it is in. It goes back once enough other validators undo it here.";

/// What the pane says of taking the running version back, read once the app is picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Undo {
    pub whose: Whose,
    pub no_way_back: Option<NoWayBack>,
}

pub fn why_not(title: &str, why: &NoWayBack, is_done: bool) -> String {
    let (changes, takes, the_older) = match is_done {
        true => ("changed", "took", "the version before it"),
        false => ("changes", "takes", "the version that runs now"),
    };
    let because = match why {
        NoWayBack::Unsaid => {
            format!("{the_older} does not say how it keeps its records")
        }
        NoWayBack::Moves(_) | NoWayBack::Keeps(_) => format!(
            "it {changes} how {title} keeps its records, and the version before it cannot read them"
        ),
        NoWayBack::Fills(roles) => {
            let role = match roles.len() {
                1 => "role",
                _ => "roles",
            };
            let roles: Vec<&str> = roles.iter().map(String::as_str).collect();
            let roles = joined(&roles);
            format!("it {takes} on the {roles} {role}, which the version before it does not fill")
        }
        NoWayBack::Unread(_) => "its code could not be checked".to_owned(),
    };
    format!("This update cannot be undone: {because}.")
}

fn reason(title: &str, why: &NoWayBack) -> Reason {
    Reason {
        says: why_not(title, why, true),
        shows: why.shows(),
    }
}

async fn no_way_back(codes: &mut Codes<'_>, newer: &str, before: &str) -> Option<NoWayBack> {
    let newer = codes.section(newer, SECTION).await;
    let before = codes.section(before, SECTION).await;
    judge::no_way_back(newer, before)
}

pub(crate) async fn is_for_good(
    codes: &mut Codes<'_>,
    pack: &Pack,
    offer: &Offered,
) -> Option<NoWayBack> {
    let runs = pack.runs.get(&offer.id)?;
    let has_no_records = offer.view || pack.by_vote(&offer.id).is_some();
    let is_no_update = has_no_records || pack.goes_back(&offer.id) || !pack.differs(offer);
    if is_no_update {
        return None;
    }
    let takes_on = pack.takes_on(&offer.id);
    if !takes_on.is_empty() {
        return Some(NoWayBack::Fills(takes_on));
    }
    let why = no_way_back(codes, &offer.code, &runs.code).await?;
    let is_said = !matches!(why, NoWayBack::Unread(_));
    is_said.then_some(why)
}

pub async fn shown(
    host: &Host,
    reader: &Reader,
    pack: &Pack,
    app: &str,
) -> Result<Option<Undo>, Error> {
    let runs = pack.runs.get(app);
    let before = pack.may_go_back(app).filter(|_| !pack.is_to_change(app));
    let Some((runs, before)) = runs.zip(before) else {
        return Ok(None);
    };
    let mut back = pack.clone();
    back.turn_back(app);
    let Some(offer) = back.offer(app) else {
        return Ok(None);
    };
    let no_way_back = match offer.view {
        true => None,
        false => no_way_back(&mut Codes::of(host), &runs.code, &before.code).await,
    };
    Ok(Some(Undo {
        whose: back.whose(host, reader, offer).await?,
        no_way_back,
    }))
}

pub(crate) async fn judged(
    codes: &mut Codes<'_>,
    pack: &Pack,
    set: &Set,
    app: &Offered,
    newer: &str,
) -> Vec<Reason> {
    let title = pack.title(&app.id);
    let why = no_way_back(codes, newer, &app.code).await;
    let why = why.map(|why| reason(title, &why));
    let relied_on = relied_on(codes, pack, set, app, newer).await;
    why.into_iter().chain(relied_on).collect()
}

struct Versions<'a> {
    app: &'a str,
    newer: judge::Runs,
    before: judge::Runs,
}

async fn relied_on(
    codes: &mut Codes<'_>,
    pack: &Pack,
    set: &Set,
    app: &Offered,
    newer: &str,
) -> Vec<Reason> {
    let others = pack.runs.keys().filter(|id| **id != app.id);
    let others = others.filter(|id| pack.by_vote(id).is_none());
    let run_then = |id: &String| Some((id.clone(), pack.code_beside(id, set)?.to_owned()));
    let others: BTreeMap<String, String> = others.filter_map(run_then).collect();
    codes.read_at_once(others.values(), CALLS_SECTION).await;
    let versions = Versions {
        app: &app.id,
        newer: codes.runs(newer).await,
        before: codes.runs(&app.code).await,
    };
    let mut reasons = Vec::new();
    for (id, code) in others {
        if !relies_on_the_newer(codes, pack, set, &versions, &code).await {
            continue;
        }
        let could_go_back = match pack.may_go_back(&id) {
            Some(before) => !relies_on_the_newer(codes, pack, set, &versions, &before.code).await,
            None => false,
        };
        let needs = pack.title(&id);
        reasons.push(Reason::says(match could_go_back {
            true => format!(
                "{needs} needs this version. Undo the last update of {needs} first, then this one."
            ),
            false => format!("This update cannot be undone: {needs} needs this version."),
        }));
    }
    reasons
}

async fn relies_on_the_newer(
    codes: &mut Codes<'_>,
    pack: &Pack,
    set: &Set,
    versions: &Versions<'_>,
    caller: &str,
) -> bool {
    let calls = codes.section(caller, CALLS_SECTION).await;
    let calls = judge::calls(calls, "the code that runs").unwrap_or_default();
    calls.iter().any(|(named, built_against)| {
        let callee = judge::callee(named, |role| pack.filled_by(role, set));
        let calls_it = callee.is_ok_and(|callee| callee == versions.app);
        let meets = |version: &judge::Runs| {
            judge::meets(versions.app, built_against, Some(version.clone())).is_none()
        };
        calls_it && meets(&versions.newer) && !meets(&versions.before)
    })
}

pub(crate) async fn undo(
    host: Host,
    reader: Reader,
    pack: Pack,
    app: String,
    judged: Option<Box<Checked>>,
) -> Result<Went, Error> {
    let refused = |why: &str| Ok(Went::Refused(vec![why.to_owned()]));
    let was_shown = pack.may_go_back(&app).cloned();
    let mut pack = read_again(&host, &reader, pack).await?;
    let is_as_shown = pack.may_go_back(&app) == was_shown.as_ref();
    let can_be_sent = is_as_shown && !pack.is_to_change(&app);
    if !can_be_sent {
        return refused(CHANGED);
    }
    pack.turn_back(&app);
    let asked = Asked::App(app.clone());
    let judged = judged.filter(|judged| judged.asked == asked && pack.still_judged(judged));
    let checked = match judged {
        Some(judged) => judged,
        None => Box::new(pack::check(&host, &reader, &pack, asked).await?),
    };
    if let Some(why) = checked.unfit.get(&app) {
        let why = why.iter().map(|why| why.says.clone());
        return Ok(Went::Refused(why.collect()));
    }
    let others = checked.apps.iter().filter(|(id, _)| *id != app);
    let others: Vec<&str> = others.map(|(id, _)| pack.title(id)).collect();
    if !others.is_empty() {
        let others = joined(&others);
        return refused(&format!(
            "The version before it needs a newer {others} than runs here. Update {others} first, then undo this."
        ));
    }
    match pack.next(&checked) {
        Next::Send { steps, .. } => {
            let sending = Sending {
                steps,
                ..Sending::default()
            };
            Ok(match send(&host, &pack, sending).await {
                Went::NeedsPress(_) => Went::NeedsPress(Some(checked)),
                went => went,
            })
        }
        Next::Votes(_) | Next::Voted(_) => refused(VOTED),
        Next::NotYours(_) => refused(NOT_YOURS),
        Next::Nothing | Next::NeedsBulk(_) => refused(CHANGED),
    }
}
