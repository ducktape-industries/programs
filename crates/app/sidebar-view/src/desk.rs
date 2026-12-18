//! Desk rows follow their program's current id: a row kept under an id the programs role has
//! since renamed folds into the row of the same item under the id it runs under now.
use std::collections::BTreeMap;

use view::prelude::*;

use crate::model::OpenItem;

impl crate::Sidebar {
    pub(super) fn follow_renames(&mut self, read: u64, cx: &mut Context<Self>) {
        let host = cx.host().clone();
        let rows = self.rows.open.clone();
        cx.spawn(async move |this, cx| {
            let now = current_ids(&host, &rows).await;
            let _ = this.update(cx, |view, cx| {
                if view.reads == read {
                    view.fold_renamed(now, cx);
                }
            });
        })
        .detach();
    }

    fn fold_renamed(
        &mut self,
        now: Result<BTreeMap<String, String>, Error>,
        cx: &mut Context<Self>,
    ) {
        match now {
            Ok(now) => {
                let writes = self.rows.renamed(&now);
                self.write(writes, cx);
            }
            Err(error) => cx.log_refused("reading Desk's program ids", &error),
        }
    }
}

async fn current_ids(
    host: &Host,
    rows: &BTreeMap<String, OpenItem>,
) -> Result<BTreeMap<String, String>, Error> {
    let programs: std::collections::BTreeSet<&String> =
        rows.values().map(|row| &row.program).collect();
    let mut names = view::renamed::Names::default();
    let mut now = BTreeMap::new();
    for program in programs {
        if let Some(current) = names.now(host, program).await? {
            now.insert(program.clone(), current);
        }
    }
    Ok(now)
}
