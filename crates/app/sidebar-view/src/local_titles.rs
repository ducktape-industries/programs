//! What a thing is called where its program can show anybody a label alone, since the title itself is encrypted:
//! the pane gives Desk that title, and the row keeps it over the label. The pane, never this view, opens the
//! name or the first line of the message.
use std::collections::BTreeMap;

use store::things::Thing;
use view::labels::{Belongs, of_link};
use view::prelude::*;
use view::stamped::Stamped;

use crate::Sidebar;
use crate::titles::{Id, worded};

/// The things whose new title came before their program said that the one it tells is only a label, each while
/// the program is asked once more.
pub(crate) type Doubted = Stamped<BTreeMap<Id, Task<()>>>;

impl Sidebar {
    /// A program that takes questions and says nothing of it may name them under encryption all the same.
    pub(crate) fn may_be_local(&self, program: &str, thing: &Thing) -> bool {
        let program = self.desk.rows.current(program);
        let is_it = |(of, path): &Id| (of == program) && (*path == thing.path.join("/"));
        if self.doubted.keys().any(is_it) {
            return true;
        }
        let questions = &self.tidy.questions;
        let may_be = || match questions.program() {
            Some(takes_them) => takes_them == program,
            None => !questions.stands_empty(),
        };
        thing.is_a_label.0.unwrap_or_else(may_be)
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
    pub(crate) fn title_arrived(
        &mut self,
        program: &str,
        item: &str,
        title: &str,
        cx: &mut Context<Self>,
    ) {
        let rows = &self.desk.rows;
        let program = rows.current(program);
        if title.is_empty() || self.tidy.questions.program() != Some(program) {
            return;
        }
        let told = rows.said_of(program, item).flatten();
        let told = told.filter(|thing| (thing.title != title) & (thing.is_a_label.0 != Some(true)));
        let Some(thing) = told else {
            return;
        };
        let id = (program.to_owned(), thing.path.join("/"));
        let link = self.listed_link(&id.0, &id.1);
        let Some(link) = link.and_then(|link| ducklink::Link::parse(&link).ok()) else {
            return;
        };
        let (host, doubted) = (cx.host(), id.clone());
        let asked = cx.land(
            async move { Ok::<_, Error>(of_link::<Belongs>(&host, &link).await) },
            move |view, answer, cx| view.doubt_ends(&doubted, answer.ok().flatten(), cx),
        );
        self.doubted.insert(id, asked);
    }

    /// Of no answer, what its program said before stands.
    fn doubt_ends(&mut self, doubted: &Id, answer: Option<Thing>, cx: &mut Context<Self>) {
        self.doubted.remove(doubted);
        if let Some(answer) = answer {
            let mut said = (*self.desk.rows.said).clone();
            for ((program, _), kept) in &mut said {
                let is_it = |kept: &Thing| (*program == doubted.0) & (kept.path == answer.path);
                if kept.as_ref().is_some_and(is_it) {
                    *kept = Some(answer.clone());
                }
            }
            self.take_what_was_said(said);
        }
        cx.notify();
    }

    pub(crate) fn questions_moved(&mut self, cx: &mut Context<Self>) {
        self.doubted = Doubted::default();
        cx.notify();
    }
}
