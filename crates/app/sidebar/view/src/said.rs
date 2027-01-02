//! What each program says of its own things the sidebar keeps something of: Desk's rows, Workspace's
//! entries and trails, and where something is unread. Each is asked `link_things`, whoever made it, and
//! one without that question says nothing, so its lines stand, called as they were. What was said
//! stands until it is said otherwise, through a question that is refused too, and new code draws by it
//! at once; Desk's rows follow it as Desk settles: a row goes under the thing its link belongs to, by
//! its title, and leaves with it.
use std::collections::{BTreeMap, BTreeSet};

use store::things::Thing;
use view::prelude::*;
use view::stamped::Stamped;

use crate::Sidebar;
use crate::model::names_an_app;
use crate::titles::Id;

/// By the name each program runs under now and the item asked of it, which are those kept and the things
/// they are in: none where it says nothing of it.
pub(crate) type Said = Stamped<BTreeMap<Id, Option<Thing>>>;

impl Sidebar {
    fn things_kept(&self) -> BTreeSet<Id> {
        let rows = &self.desk.rows;
        let on_desk = (rows.open.values()).map(|row| (row.program.clone(), row.item.clone()));
        let unread = (rows.lit_places()).map(|(program, item)| (program.into(), item.into()));
        let filed = (self.workspace_entries().into_iter()).chain(self.trail_entries());
        let lately = self
            .left_lately()
            .map(|left| (left.program.clone(), left.item.clone()));
        let kept: BTreeSet<Id> = (on_desk.chain(unread).chain(filed).chain(lately))
            .filter(|(_, item)| !names_an_app(item))
            .map(|(program, item)| (rows.current(&program).to_owned(), item))
            .collect();
        let led_to = kept.iter().filter_map(|(program, item)| {
            let thing = rows.belongs(program, item)?;
            Some((program.clone(), thing))
        });
        led_to.chain(kept.iter().cloned()).collect()
    }

    pub(crate) fn ask_of_things(&mut self, cx: &mut Context<Self>) {
        let kept = self.things_kept().into_iter();
        let links: Vec<String> = kept
            .filter_map(|(program, item)| self.listed_link(&program, &item))
            .collect();
        let chain = self.reader.chain.clone();
        (self.things).show_then(
            &chain,
            links,
            store::LISTED,
            cx,
            |view| &mut view.things,
            Self::things_said,
        );
    }

    fn things_said(&mut self, links: Vec<String>, cx: &mut Context<Self>) {
        self.let_go_of_what_no_pane_shows();
        let kept = self.things_kept();
        let mut said = (*self.desk.rows.said).clone();
        said.retain(|id, _| kept.contains(id));
        for link in links {
            let led = ducklink::Link::parse(&link).ok();
            if let Some((led, answer)) = led.zip(self.things.said(&link)) {
                said.insert((led.program, led.tail.join("/")), answer.cloned());
            }
        }
        self.take_what_was_said(said);
        cx.notify();
    }

    pub(crate) fn take_what_was_said(&mut self, said: BTreeMap<Id, Option<Thing>>) {
        if *self.desk.rows.said != said {
            *self.desk.rows.said = said;
            self.desk.rows.mark_unread();
        }
    }

    /// What was said is for whoever asked, so what the reader before was told says nothing of this
    /// one's things.
    pub(crate) fn ask_of_things_anew(&mut self) {
        self.things = Default::default();
        self.doubted = Default::default();
        *self.desk.rows.said = BTreeMap::new();
        self.desk.rows.mark_unread();
    }

    /// A program says what is not theirs to read by who asks, so no row leaves before the account that
    /// asks is known.
    pub(crate) fn settle_rows_by_what_was_said(&mut self, cx: &mut Context<Self>) {
        let folded = self.desk.rows.folded();
        self.write(folded, cx);
        let titled = (self.desk.rows).titled(|program, item| self.title_said(program, item));
        self.write(titled, cx);
        if self.reader.account.is_some() {
            let left = self.desk.rows.left();
            self.write(left, cx);
        }
    }

    pub(crate) fn has_ended(&self, program: &str, item: &str) -> bool {
        let said = self.desk.rows.said_of(program, item).flatten();
        said.is_some_and(|thing| thing.leaves_lists)
    }

    /// Whether its program answered that it does not find it by its name, though it lists it: a title
    /// no search of that program meets.
    pub(crate) fn is_found_nowhere_else(&self, program: &str, item: &str) -> bool {
        let said = self.desk.rows.said_of(program, item).flatten();
        said.is_some_and(|thing| !thing.is_found & !thing.leaves_lists)
    }
}
