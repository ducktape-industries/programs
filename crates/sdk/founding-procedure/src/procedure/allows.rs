//! What the founder lets each app do on the computer their network runs on: asked once, before any of
//! them runs there. Halo answers what each app asks for and keeps the founder's yes.

use abi::founding::{Choice, Input, InputKind, LATER, Reply};
use abi::open::Open;
use halo_contract::{self as halo, Capability, Does};

use super::EGRESS;
use super::call::{self, Batch};
use super::network::HALO;
use super::pack::TITLES;
use crate::port::{Port, Refused};

/// The row that lets in every app of the list.
pub(super) const ALL: &str = "all";

struct Asks {
    program: String,
    powers: Vec<Capability>,
    /// Halo keeps a yes for each app. One an earlier pack founded keeps one list for them all.
    app_by_app: bool,
}

impl Asks {
    fn of(does: Does) -> Option<Self> {
        let app_by_app = !does.asks.0.is_empty();
        let powers = match app_by_app {
            true => does.asks.0,
            false => does.kept_back,
        };
        (!powers.is_empty()).then_some(Self {
            program: does.program,
            powers,
            app_by_app,
        })
    }

    fn row(&self) -> Choice {
        let title = TITLES.iter().find(|(id, _)| *id == self.program);
        let app = title.map_or(self.program.as_str(), |(_, title)| title);
        let does = design::powers(&self.powers);
        Choice {
            id: self.program.clone(),
            title: say!(app_would_do, app, does),
            caption: String::new(),
            chosen: false,
        }
    }

    fn yes(self, node: &[u8]) -> halo::Op {
        let (node, add, remove) = (node.to_vec(), self.powers, Vec::new());
        match self.app_by_app {
            true => halo::Op::AllowProgram {
                node,
                program: self.program,
                add,
                remove,
            },
            false => halo::Op::ChangeAllowed { node, add, remove },
        }
    }
}

#[derive(Default)]
pub struct Answered {
    yeses: Vec<halo::Op>,
    kept_off: Vec<String>,
}

impl Answered {
    pub fn keeps_off(&self, program: &str) -> bool {
        self.kept_off.iter().any(|kept| kept == program)
    }

    pub fn say(&self, batch: &mut Batch) {
        for yes in &self.yeses {
            batch.add(HALO, yes);
        }
    }
}

/// `before` where the founder answered in a founding that stopped after it: what halo kept no yes to
/// then is what they left out. `updates_from` is the network whose updates come through Egress.
pub async fn ask(
    port: &impl Port,
    node: &[u8],
    programs: &[&str],
    before: bool,
    updates_from: Option<&str>,
) -> Result<Answered, Refused> {
    let (left_out, asking): (Vec<Asks>, Vec<Asks>) = (asked_for(port, node, programs).await?)
        .into_iter()
        .partition(|asks| before && asks.app_by_app);
    let let_in = match asking.is_empty() {
        true => Vec::new(),
        false => answer(port, &asking, updates_from).await?,
    };
    let mut answered = Answered::default();
    for asks in left_out.into_iter().chain(asking) {
        match let_in.contains(&asks.program) {
            true => answered.yeses.push(asks.yes(node)),
            false => answered.kept_off.push(asks.program),
        }
    }
    Ok(answered)
}

/// What each of `programs` asks for that nobody said yes to yet, in their order.
async fn asked_for(port: &impl Port, node: &[u8], programs: &[&str]) -> Result<Vec<Asks>, Refused> {
    let (mut held, mut after) = (Vec::new(), None);
    loop {
        let does = halo::ask::Does {
            node: node.to_vec(),
            after,
            limit: Some(halo::MAX_PAGE),
        };
        let (_, page, next) = call::asked(port, HALO, does).await?;
        held.extend(page.iter().filter_map(Open::read));
        match next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let place = |does: &Does| programs.iter().position(|named| *named == does.program);
    held.retain(|does| place(does).is_some());
    held.sort_by_key(place);
    Ok(held.into_iter().filter_map(Asks::of).collect())
}

async fn answer(
    port: &impl Port,
    asking: &[Asks],
    updates_from: Option<&str>,
) -> Result<Vec<String>, Refused> {
    let row = |id: &str, title: &str| Choice {
        id: id.to_owned(),
        title: title.to_owned(),
        caption: String::new(),
        chosen: false,
    };
    let asks_egress = asking.iter().any(|asks| asks.program == EGRESS);
    let how = match updates_from.filter(|_| asks_egress) {
        Some(from) => {
            let updates = say!(updates_come_through_egress, from);
            format!("{} {updates}", say!(app_you_pick_may_do))
        }
        None => say!(app_you_pick_may_do).to_owned(),
    };
    let mut caption = how.clone();
    loop {
        // an app takes no answer with nothing ticked, so leaving all of them out is a row of its own
        let (all, none) = (
            row(ALL, say!(all_of_these)),
            row(LATER, say!(none_of_these_yet)),
        );
        let apps = asking.iter().map(Asks::row);
        let input = Input {
            title: say!(which_apps_do_you_allow).to_owned(),
            caption: caption.clone(),
            kind: InputKind::Choose {
                choices: [all].into_iter().chain(apps).chain([none]).collect(),
                many: true,
            },
        };
        if let Reply::Chosen(ids) = call::answered(port, input).await? {
            let ticks = |row: &str| ids.iter().any(|id| id == row);
            let listed = asking.iter().map(|asks| asks.program.clone());
            if ticks(LATER) {
                return Ok(Vec::new());
            }
            if ticks(ALL) {
                return Ok(listed.collect());
            }
            if ids.iter().all(|id| listed.clone().any(|app| app == *id)) {
                return Ok(ids);
            }
        }
        caption = format!("{} {how}", say!(not_one_of_the_ways));
    }
}
