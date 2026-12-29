//! The list of the app a finger is in: what its program lists for the reader (`links_listed`), read
//! from its start again as it moves and as more of it is scrolled to. Which programs keep one is read
//! off their code while a finger holds the sidebar.
use store::things::{self, Thing};
use view::host::malformed;
use view::prelude::*;
use view::schema::{self, Unanswered, Unread};

use crate::answering::answering;
use crate::resources::Line;
use crate::titles::worded;
use crate::{Longer, Node, Sidebar, fits, shape};

/// The list shown, if any app is entered: as many of its first things as `limit` says, of which
/// `asked` were asked for last.
#[derive(Default)]
pub(crate) struct List {
    program: Option<String>,
    limit: u32,
    asked: u32,
    pub(crate) shown: Reread<Shown>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    pub(crate) things: Vec<Thing>,
    goes_on: bool,
    limit: u32,
}

impl List {
    pub(crate) fn things(&self) -> impl Iterator<Item = (&String, &Thing)> {
        let things = self.shown.ready().into_iter();
        let things = things.flat_map(|shown| &shown.things);
        (self.program.iter())
            .flat_map(move |program| things.clone().map(move |thing| (program, thing)))
    }
}

impl Sidebar {
    pub(crate) fn lists(&self, program: &str) -> bool {
        self.listers.contains(program)
    }

    pub(crate) fn settle_list(&mut self, cx: &mut Context<Self>) {
        if self.phone.held {
            self.learn_who_lists(cx);
        }
        let entered = self.entered_app().map(|row| row.program.clone());
        if self.list.program != entered {
            *self.list = List {
                program: entered,
                ..List::default()
            };
        }
        let wanted = self.list.limit.max(fits(cx));
        let is_asked = self.list.program.is_none() | (self.list.asked == wanted);
        if !is_asked {
            self.list.limit = wanted;
            self.read_list(cx);
        }
    }

    fn learn_who_lists(&mut self, cx: &mut Context<Self>) {
        if self.learning_who_lists.is_some() {
            return;
        }
        let learning = cx.keep(
            |_: &mut Self, reading| answering(reading.host(), things::LISTED),
            |view, read, cx| match read {
                Ok(read) => {
                    let mut listers = match read.is_short {
                        true => (*view.listers).clone(),
                        false => Default::default(),
                    };
                    listers.extend(read.programs.into_keys());
                    if *view.listers != listers {
                        *view.listers = listers;
                        cx.notify();
                    }
                }
                Err(refused) => cx.log_refused("which programs keep a list", &refused),
            },
        );
        self.learning_who_lists = Some(learning);
    }

    pub(crate) fn read_list(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.list.program.clone() else {
            return;
        };
        let limit = self.list.limit;
        self.list.asked = limit;
        cx.reread(
            self,
            |view| &mut view.list.shown,
            move |_, reading| listed_by(reading.host(), program, limit),
            Self::read_list,
        );
    }

    pub(crate) fn reach(&mut self, list: &Longer, asked: u32, cx: &mut Context<Self>) {
        let wanted = asked.saturating_add(fits(cx));
        let limit = match list {
            Longer::Desk => Some(&mut self.desk.limit),
            Longer::Held(holder) => {
                let level = self.workspace.levels.get_mut(holder);
                level.map(|level| &mut level.limit)
            }
            Longer::List(program) => {
                let is_shown = self.list.program.as_ref() == Some(program);
                is_shown.then(|| &mut self.list.limit)
            }
        };
        if let Some(limit) = limit.filter(|limit| **limit < wanted) {
            *limit = wanted;
            cx.notify();
        }
    }

    pub(crate) fn toggle(&mut self, node: Node, cx: &mut Context<Self>) {
        let unfolded = !self.unfolded.contains(&node);
        self.fold_node(node, unfolded, cx);
    }

    pub(crate) fn fold_node(&mut self, node: Node, unfolded: bool, cx: &mut Context<Self>) -> bool {
        let changed = match unfolded {
            true => self.unfolded.insert(node.clone()),
            false => self.unfolded.remove(&node),
        };
        if changed {
            self.carrying.rest();
            shape::keep_node(&cx.store(), &node, unfolded);
            cx.notify();
        }
        changed
    }

    pub(crate) fn resource_lines(&self) -> Vec<(usize, Line)> {
        let mut lines = Vec::new();
        if let Some(refused) = self.workspace.refused.first() {
            lines.push((0, Line::Refused(refused.clone())));
        }
        let Some(entered) = self.entered_app() else {
            return lines;
        };
        let above = lines.len();
        let program = entered.program.clone();
        self.ungrouped_lines(&program, 0, &mut lines);
        lines.extend(self.list_lines(&program).into_iter().map(|line| (0, line)));
        if lines.len() == above {
            lines.push((0, Line::Nothing { program }));
        }
        lines
    }

    fn list_lines(&self, program: &str) -> Vec<Line> {
        let icon = self.icon(program);
        let entry = |thing: &Thing| Line::Entry {
            program: program.to_owned(),
            item: thing.path.join("/"),
            title: worded(&thing.title),
            icon: icon.clone(),
        };
        let mut lines: Vec<Line> = self.list.things().map(|(_, thing)| entry(thing)).collect();
        let shown = self.list.shown.ready();
        let refused = self.list.shown.failed().or(self.list.shown.refused());
        let is_all_there = shown.is_some_and(|shown| shown.limit >= self.list.limit);
        lines.extend(match (refused, shown.filter(|_| is_all_there)) {
            (Some(refused), _) => Some(Line::End {
                program: program.to_owned(),
                words: design::sentence(refused),
            }),
            (None, None) => Some(Line::Reading(format!("list-end-{program}"))),
            (None, Some(shown)) => shown.goes_on.then(|| Line::More {
                list: Longer::List(program.to_owned()),
                asked: shown.limit,
            }),
        });
        lines
    }
}

async fn listed_by(host: Host, program: String, limit: u32) -> Result<Shown, Error> {
    let interface = schema::read_for(&host, &program, things::LISTED).await;
    let interface = interface.map_err(|unread| match unread {
        Unread::Refused(refused) => refused,
        unread => malformed(design::unread(&program, &unread)),
    })?;
    let mut shown = Shown {
        things: Vec::new(),
        goes_on: false,
        limit,
    };
    let mut after = None;
    loop {
        let left = u64::from(limit) - shown.things.len() as u64;
        let query = things::listed_query(after.as_ref(), left);
        let page = match schema::ask(&host, &program, &interface, &query).await {
            Ok(reply) => things::listed_page(&reply),
            Err(Unanswered::Unfit(_)) => return Ok(shown),
            Err(unanswered) => return Err(unanswered.into()),
        };
        let goes_on = |next: &Option<_>| next.is_none() | (*next != after);
        let Some((things, next)) = page.filter(|(_, next)| goes_on(next)) else {
            return Err(malformed(say!(what_program_lists_doesnt_read, program)));
        };
        shown.things.extend(things);
        shown.goes_on = next.is_some();
        let is_enough = shown.things.len() as u64 >= u64::from(limit);
        if next.is_none() | is_enough {
            return Ok(shown);
        }
        after = next;
    }
}
