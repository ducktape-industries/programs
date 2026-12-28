//! The Apps page this one took the place of, on a network that still lists it: it could only add
//! apps, so an update removes it, and a node that still offers it offers it to nobody (README).
use schedule_view::Offered;
use std::collections::BTreeMap;

use programs_contract::Change;

use crate::pack::Runs;

pub const ID: &str = "ducktape-industries/apps";

pub fn is(app: &Offered) -> bool {
    app.id == ID
}

pub fn is_removed_by(change: &Change) -> bool {
    matches!(change, Change::RemoveView(name) if name == ID)
}

pub fn replaced(offered: Vec<Offered>, runs: &BTreeMap<String, Runs>) -> Vec<Offered> {
    let listed = runs.contains_key(ID).then(|| Offered {
        id: ID.to_owned(),
        title: say!(old_apps_page).to_owned(),
        summary: say!(this_page_took_its_place).to_owned(),
        view: true,
        ..Offered::default()
    });
    let others = offered.into_iter().filter(|app| !is(app));
    others.chain(listed).collect()
}
