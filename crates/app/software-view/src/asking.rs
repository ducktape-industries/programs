//! Starting a vote: whatever this page would change is put to the network's validators here, as one
//! motion with what whoever approves it should read (README).
use updating::{SplitOff, Update};
use valset_contract::Motion;
use view::methods::BulkStep;
use view::prelude::*;

use crate::pack::{Checked, Pack};
use crate::{Went, linked, nodes, web_app};

/// A vote to start. `brings` names the files only the connected node has, which the network holds
/// before anyone votes, and `judged` is the check a second press need not make again.
pub struct Ask {
    pub motion: Motion,
    pub note: String,
    pub brings: Vec<String>,
    /// The reader's own yes on their computers, sent in one act with the vote that needs it.
    pub yes: Vec<BulkStep>,
    pub judged: Option<Box<Checked>>,
}

impl Ask {
    pub fn of(motion: Motion, note: String) -> Self {
        Self {
            motion,
            note,
            brings: Vec::new(),
            yes: Vec::new(),
            judged: None,
        }
    }
}

/// What a press came to before anything was asked: a vote to start, or its end without one.
pub enum Prepared {
    Asks(Ask),
    Ends(Went),
}

impl Prepared {
    pub fn refused(why: &str) -> Self {
        Self::Ends(Went::Refused(vec![why.to_owned()]))
    }

    /// The vote for `update`, ended where nothing in it is new any more.
    pub fn of(update: &Update, says: &str) -> Self {
        match update.motion() {
            Some(motion) => Self::Asks(Ask::of(motion, update.note(says))),
            None => Self::Ends(Went::Through),
        }
    }
}

/// Everything of `checked` that is still new here, with what its code newly does on a node and what
/// keeps an app heard by linked networks. What the network would newly allow on a node and the reader
/// was not shown is left out: the app says it is not allowed yet once it runs.
pub async fn update(host: &Host, pack: &Pack, checked: &Checked) -> Result<Update, Error> {
    let mut update = Update::default();
    let offered = checked.apps.iter().filter_map(|app| pack.offer(app));
    for offer in offered.filter(|offer| pack.differs(offer)) {
        if web_app::is(offer) {
            update.web = pack.web_update();
            continue;
        }
        let Some(step) = pack.step(checked, offer) else {
            continue;
        };
        update.programs.insert(offer.id.clone(), step);
        if let Some(from) = checked.split_off.get(&offer.id) {
            let split_off = held_as(host, &offer.id, from).await?;
            update.split_off.insert(offer.id.clone(), split_off);
        }
        let doors = linked::opens(host, pack, &offer.id, &checked.every_link).await?;
        if let Some(doors) = doors.filter(|doors| !doors.is_empty()) {
            update.doors.insert(offer.id.clone(), doors);
        }
    }
    let mut codes = pack.new_codes(&checked.apps);
    codes.retain(|(app, _)| update.programs.contains_key(app));
    for (app, row) in nodes::beside_an_update(host, codes).await? {
        let shown = checked.allows.get(&app).map(hosting_view::Row::asks);
        let shown = shown.unwrap_or_default();
        let was_shown = row.asks().iter().all(|asked| shown.contains(asked));
        let powers = row.votes();
        if was_shown && !powers.is_empty() {
            update.powers.insert(app, powers);
        }
    }
    Ok(update)
}

async fn held_as(host: &Host, app: &str, from: &str) -> Result<SplitOff, Error> {
    let holder = |name: &str| host.query(programs_contract::ask::Owner(name.to_owned()));
    let (_, holds_from) = holder(from).await?;
    let (_, holds_it) = holder(app).await?;
    Ok(SplitOff::held_as(from.to_owned(), holds_from, holds_it))
}
