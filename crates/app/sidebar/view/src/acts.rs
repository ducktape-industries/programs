//! Desk's acts: each row offers a star or an unstar and its removal (`host.acts`), named by what it
//! does and the row's key, so a run acts on that row whatever Desk shows by then.
use view::acts::{Act, Running};
use view::prelude::*;

use crate::{Sidebar, words};

const STAR: &str = "star";
const UNSTAR: &str = "unstar";
const REMOVE: &str = "remove";
const GONE: Words = crate::sentences::that_row_is_no_longer;
const UNREAD: Words = crate::sentences::desk_is_still_being_read;

fn act(does: &str, key: &str, target: &str, name: &str) -> Act {
    Act {
        id: format!("{does}/{key}"),
        target: target.to_owned(),
        name: name.to_owned(),
        place: words::DESK.to_owned(),
        inputs: Vec::new(),
    }
}

impl Sidebar {
    pub(crate) fn offer_acts(&mut self, cx: &mut Context<Self>) {
        let mut acts = Vec::new();
        if self.desk_ready() {
            for (key, row) in self.desk.rows.shown() {
                let title = self.row_title(row);
                let star = match row.favourite {
                    true => act(UNSTAR, key, &title, &words::UNSTAR),
                    false => act(STAR, key, &title, &words::STAR),
                };
                acts.extend([star, act(REMOVE, key, &title, &words::REMOVE)]);
            }
        }
        self.acts.offer(acts, &cx.host());
    }

    pub(crate) fn ran(
        &mut self,
        id: String,
        _: Vec<String>,
        running: Running,
        cx: &mut Context<Self>,
    ) {
        let Some((does, key)) = id.split_once('/') else {
            return running.refused(GONE.to_owned());
        };
        let Some(row) = self.desk.rows.open.get(key).cloned() else {
            return running.refused(GONE.to_owned());
        };
        let title = self.row_title(&row);
        match does {
            STAR | UNSTAR => {
                let starred = does == STAR;
                let holds = match row.favourite == starred {
                    true => self.desk_ready(),
                    false => self.star(&row.program, &row.item, &row.title, cx),
                };
                match (holds, starred) {
                    (false, _) => running.refused(UNREAD.to_owned()),
                    (true, true) => running.done(say!(starred_title, title)),
                    (true, false) => running.done(say!(unstarred_title, title)),
                }
            }
            REMOVE => match self.remove(key, cx) {
                true => running.done(say!(removed_title_from_desk, title)),
                false => running.refused(UNREAD.to_owned()),
            },
            _ => running.refused(GONE.to_owned()),
        }
        cx.notify();
    }
}
