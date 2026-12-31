//! A question's public label can be different from the title the pane gives Desk. Ask only which
//! labels are not titles. The pane, never this view, opens the name or the first line of the message.
use std::collections::{BTreeMap, BTreeSet};

use sealed_questions_trait::ask::LocalTitles;
use store::things::Thing;
use view::host::{known, malformed};
use view::prelude::*;
use view::stamped::Stamped;

use crate::Sidebar;
use crate::titles::worded;

type Path = Vec<String>;
type Names = BTreeMap<Path, bool>;

#[derive(Default)]
pub(crate) struct Titles {
    paths: Stamped<BTreeSet<Path>>,
    names: Reread<Stamped<Names>>,
}

impl Titles {
    pub(crate) fn reading(&self) -> [u64; 2] {
        [self.paths.stamp(), u64::from(self.names.rests())]
    }

    pub(crate) fn stamp(&self) -> u64 {
        self.paths
            .stamp()
            .max(self.names.ready().map_or(0, Stamped::stamp))
    }
}

impl Sidebar {
    pub(crate) fn may_be_local(&self, program: &str, thing: &Thing) -> bool {
        let questions = &self.tidy.questions;
        match questions.program() {
            None => !questions.stands_empty(),
            Some(provider) if provider == self.desk.rows.current(program) => {
                let names = self.local_titles.names.ready();
                names.and_then(|names| names.get(&thing.path)) != Some(&false)
            }
            _ => false,
        }
    }

    pub(crate) fn title_of(&self, program: &str, thing: &Thing) -> Option<String> {
        (!self.may_be_local(program, thing)).then(|| thing.title.clone())
    }

    pub(crate) fn title_shown(&self, program: &str, thing: &Thing) -> String {
        if self.may_be_local(program, thing) && !thing.leaves_lists {
            let rows = &self.desk.rows;
            let item = thing.path.join("/");
            let key = rows.key(program, &item);
            if let Some(row) = rows.open.get(&key).filter(|row| !row.title.is_empty()) {
                return row.title.clone();
            }
            if let Some(title) = self.title_known(program, &item) {
                return worded(&title);
            }
        }
        worded(&thing.title)
    }

    /// A new name can arrive from the pane or another device before the program tells us that
    /// its old, public title is now only a label. Judge the new name by a read made after it.
    pub(crate) fn title_arrived(&mut self, program: &str, item: &str, title: &str) {
        let rows = &self.desk.rows;
        if title.is_empty() || self.tidy.questions.program() != Some(rows.current(program)) {
            return;
        }
        let path = match rows.said_of(program, item).flatten() {
            Some(thing) if thing.title == title => return,
            Some(thing) => thing.path.clone(),
            None => item.split('/').map(str::to_owned).collect(),
        };
        if !self.local_titles.paths.contains(&path) {
            return;
        }
        if let Some(names) = self.local_titles.names.ready_mut() {
            if names.get(&path) == Some(&true) {
                return;
            }
            names.remove(&path);
        }
        self.local_titles.names = self.local_titles.names.set_aside();
    }

    pub(crate) fn questions_moved(&mut self, cx: &mut Context<Self>) {
        self.local_titles = Titles::default();
        cx.notify();
    }

    pub(crate) fn read_local_titles(&mut self, cx: &mut Context<Self>) {
        let Some(provider) = self.tidy.questions.program() else {
            return;
        };
        let said = self.desk.rows.said.iter();
        let said = said.filter_map(|((program, _), thing)| Some((program, thing.as_ref()?)));
        let paths: BTreeSet<Path> = said
            .chain(self.list.things())
            .filter(|(program, _)| self.desk.rows.current(program) == provider)
            .map(|(_, thing)| thing.path.clone())
            .collect();
        let titles = &mut self.local_titles;
        if *titles.paths != paths {
            titles.names = titles.names.set_aside();
            if let Some(names) = titles.names.ready_mut() {
                for left in titles.paths.difference(&paths) {
                    names.remove(left);
                }
            }
            *titles.paths = paths;
        }
        if titles.names.rests() && !titles.paths.is_empty() {
            self.follow_titles(cx);
        }
    }

    fn follow_titles(&mut self, cx: &mut Context<Self>) {
        let Some(provider) = self.tidy.questions.program().map(str::to_owned) else {
            return;
        };
        let paths = self.local_titles.paths.iter().cloned().collect();
        cx.reread(
            self,
            |view| &mut view.local_titles.names,
            move |_, reading| names_of(reading.host(), provider, paths),
            Self::follow_titles,
        );
    }
}

async fn names_of(host: Host, provider: String, paths: Vec<Path>) -> Result<Stamped<Names>, Error> {
    let mut names = Names::new();
    let mut after = None;
    loop {
        let asks = LocalTitles {
            paths: paths.clone(),
            page: store::PageRequest { after, limit: None },
        };
        let Some(page) = known(host.query_of(&provider, asks).await)? else {
            return Ok(Stamped::from(
                paths
                    .into_iter()
                    .map(|path| (path, false))
                    .collect::<Names>(),
            ));
        };
        let end = names.len() + page.items.len();
        let invalid = end > paths.len()
            || page.next.is_some() != (end < paths.len())
            || page.items.is_empty();
        if invalid {
            let program = provider;
            return Err(malformed(say!(what_program_lists_doesnt_read, program)));
        }
        let covered = paths[names.len()..end].iter().cloned();
        names.extend(covered.zip(page.items));
        after = page.next;
        if after.is_none() {
            return Ok(Stamped::from(names));
        }
    }
}
