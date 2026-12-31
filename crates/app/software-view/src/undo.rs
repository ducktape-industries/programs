//! Taking an app's last update back: whether the version before may run over what the newer one wrote,
//! which running apps need the newer one, and sending that version back in (README).
use std::collections::BTreeMap;
use std::rc::Rc;

use program::schema::judge::{self, NoWayBack, Reason};
use program::schema::{CALLS_SECTION, SECTION};
use schedule_view::{Offered, Reader};
use view::prelude::*;

use crate::asking::{self, Prepared};
use crate::pack::{Asked, Checked, Codes, Pack, Set};
use crate::puts::Puts;
use crate::shelf::read_again;
use crate::ui::joined;
use crate::{CHANGED, Went, alone, pack};

/// What the pane says of taking the running version back, read once the app is picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Undo {
    pub no_way_back: Option<NoWayBack>,
}

fn named(roles: &[String]) -> String {
    let roles: Vec<&str> = roles.iter().map(String::as_str).collect();
    joined(&roles)
}

pub fn why_not(title: &str, why: &NoWayBack, is_done: bool) -> String {
    let because = match (why, is_done) {
        (NoWayBack::Unsaid, true) => say!(version_before_it_does_not_say).to_owned(),
        (NoWayBack::Unsaid, false) => say!(version_that_runs_now_does_not).to_owned(),
        (NoWayBack::Moves(_) | NoWayBack::Keeps(_), true) => {
            say!(it_changed_how_title_keeps, title)
        }
        (NoWayBack::Moves(_) | NoWayBack::Keeps(_), false) => {
            say!(it_changes_how_title_keeps, title)
        }
        (NoWayBack::Fills(roles), true) => {
            say!(it_took_on_roles, roles = named(roles), count = roles.len())
        }
        (NoWayBack::Fills(roles), false) => {
            say!(it_takes_on_roles, roles = named(roles), count = roles.len())
        }
        (NoWayBack::Unread(_), _) => say!(its_code_could_not_be).to_owned(),
    };
    say!(this_update_cannot_be_undone, because)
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
    let has_no_records = offer.view || pack.web(&offer.id).is_some();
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

pub async fn shown(host: &Host, pack: &Pack, app: &str) -> Option<Undo> {
    let runs = pack.runs.get(app);
    let before = pack.may_go_back(app).filter(|_| !pack.is_to_change(app));
    let (runs, before) = runs.zip(before)?;
    let mut back = pack.clone();
    back.turn_back(app);
    let no_way_back = match back.offer(app)?.view {
        true => None,
        false => no_way_back(&mut Codes::of(host), &runs.code, &before.code).await,
    };
    Some(Undo { no_way_back })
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
    newer: Rc<judge::Runs>,
    before: Rc<judge::Runs>,
}

async fn relied_on(
    codes: &mut Codes<'_>,
    pack: &Pack,
    set: &Set,
    app: &Offered,
    newer: &str,
) -> Vec<Reason> {
    let others = pack.runs.keys().filter(|id| **id != app.id);
    let others = others.filter(|id| pack.web(id).is_none());
    let run_then = |id: &String| Some((id.clone(), pack.code_beside(id, set)?.to_owned()));
    let others: BTreeMap<String, String> = others.filter_map(run_then).collect();
    codes.read_at_once(others.values(), CALLS_SECTION).await;
    let versions = Versions {
        app: &app.id,
        newer: codes.runs(&app.id, newer).await,
        before: codes.runs(&app.id, &app.code).await,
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
            true => say!(needs_needs_this_version_undo, needs),
            false => say!(this_update_cannot_be_undone_needs, needs),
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
    let calls = judge::calls(calls, say!(code_that_runs)).unwrap_or_default();
    calls.iter().any(|call| {
        let callee = judge::callee(&call.callee, |role| pack.filled_by(role, set));
        let calls_it = callee.is_ok_and(|callee| callee == versions.app);
        if !calls_it {
            return false;
        }
        let built_against = judge::BuiltAgainst::read(&call.built_against);
        let meets = |version: &judge::Runs| {
            judge::meets(versions.app, &built_against, Some(version)).is_none()
        };
        meets(&versions.newer) && !meets(&versions.before)
    })
}

pub(crate) async fn undo(
    host: Host,
    reader: Reader,
    pack: Pack,
    app: String,
    judged: Option<Box<Checked>>,
    puts: Puts,
) -> Result<Prepared, Error> {
    let was_shown = pack.may_go_back(&app).cloned();
    let mut pack = read_again(&host, &reader, pack).await?;
    let is_as_shown = pack.may_go_back(&app) == was_shown.as_ref();
    let can_be_sent = is_as_shown && !pack.is_to_change(&app);
    if !can_be_sent {
        return Ok(Prepared::refused(CHANGED.said()));
    }
    pack.turn_back(&app);
    let asked = Asked::App(app.clone());
    let judged = judged.filter(|judged| judged.asked == asked && pack.still_judged(judged));
    let checked = match judged {
        Some(judged) => judged,
        None => Box::new(pack::check(&host, &pack, asked, puts).await?),
    };
    if let Some(why) = checked.unfit.get(&app) {
        let why = why.iter().map(|why| why.says.clone());
        return Ok(Prepared::Ends(Went::Refused(why.collect())));
    }
    let others = checked.apps.iter().filter(|id| **id != app);
    let others: Vec<&str> = others.map(|id| pack.title(id)).collect();
    if !others.is_empty() {
        let others = joined(&others);
        return Ok(Prepared::refused(&say!(
            version_before_it_needs_newer,
            others
        )));
    }
    let update = asking::update(&host, &pack, &checked).await?;
    if let Some(went) = alone::sends(&host, &reader, &pack, &update).await? {
        return Ok(Prepared::Ends(match went {
            Went::NeedsPress(_) => Went::NeedsPress(Some(checked)),
            went => went,
        }));
    }
    let says = say!(this_undoes_last_update_of, app = pack.title(&app));
    Ok(match Prepared::of(&update, &says) {
        Prepared::Asks(ask) => Prepared::Asks(asking::Ask {
            judged: Some(checked),
            ..ask
        }),
        ends => ends,
    })
}
