//! Desk's acts: each row offers a star or an unstar and its removal (`host.acts`), named by what it
//! does and the row's key, so a run acts on that row whatever Desk shows by then.
use view::acts::{Act, Running};
use view::particle;
use view::prelude::*;

use crate::{Sidebar, words};

const STAR: &str = "star";
const UNSTAR: &str = "unstar";
const REMOVE: &str = "remove";
const GONE: Words = Words::new(
    "That row is no longer on Desk.",
    "그 항목은 이제 데스크에 없습니다.",
);
const UNREAD: Words = Words::new(
    "Desk is still being read.",
    "아직 데스크를 불러오는 중입니다.",
);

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
                let title = row.shown_title();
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
        let title = row.shown_title();
        match does {
            STAR | UNSTAR => {
                let starred = does == STAR;
                let holds = match row.favourite == starred {
                    true => self.desk_ready(),
                    false => self.star(&row.program, &row.item, &row.title, cx),
                };
                match (holds, starred) {
                    (false, _) => running.refused(UNREAD.to_owned()),
                    (true, true) => running.done(says!(
                        format!("Starred {title}"),
                        format!("{title}에 별표를 붙였습니다")
                    )),
                    (true, false) => running.done(says!(
                        format!("Unstarred {title}"),
                        format!("{title}에서 별표를 뗐습니다")
                    )),
                }
            }
            REMOVE => match self.remove(key, cx) {
                true => running.done(says!(
                    format!("Removed {title} from Desk"),
                    format!("{} 데스크에서 뺐습니다", particle::object(&title))
                )),
                false => running.refused(UNREAD.to_owned()),
            },
            _ => running.refused(GONE.to_owned()),
        }
        cx.notify();
    }
}
