//! Resources: the lines of every program the slot offers, and the list each unfolded one is
//! followed in. What is followed is what `followed` is asked with: a list asked for anew (a longer
//! one, a press on its end, a slot that lists its program again) is followed again, no other is.
use std::collections::BTreeMap;

use view::Task;
use view::methods::{
    FolderAsk, FolderListing, FolderPage, FolderRow, ListAsk, Listing, SlotFolderList, SlotList,
    SlotRow,
};
use view::prelude::*;

use crate::resources::Line;
use crate::{Longer, Mode, Node, Sidebar, fits, shape};

const UNLISTED: Words = Words::new(
    "This program keeps no list now.",
    "현재 이 프로그램에 목록이 없습니다.",
);
const GONE: Words = Words::new(
    "Its list went away. It comes back when its program does.",
    "목록이 사라졌습니다. 프로그램이 돌아오면 목록도 돌아옵니다.",
);

/// A program, and the path of one of its folders or none for the top of its list.
pub(crate) type Level = (String, Option<String>);

/// The level of a program's list Resources shows on top: a level at a time (`slot.folder_list`), or
/// the whole list flat (`slot.list`) where its notifier answers only that; its first `limit` rows,
/// of which the `answered` first were last answered, and how it was asked for as it is followed.
#[derive(Default)]
pub(crate) struct Fold {
    pub(crate) rows: Vec<FolderRow>,
    more: bool,
    limit: u32,
    answered: u32,
    state: FoldState,
    asked: Option<Asked>,
    follow: Option<Task<()>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Asked {
    by_level: bool,
    limit: u32,
}

/// `Failed` goes on as its notifier answers again; `Ended` is a list no notifier answers now, and
/// `Refused` one the app would not follow, which a press asks for again.
#[derive(Default)]
enum FoldState {
    #[default]
    Asking,
    Shown,
    Failed(String),
    Ended(String),
    Refused(String),
}

impl Fold {
    fn ended(&self) -> bool {
        matches!(self.state, FoldState::Ended(_) | FoldState::Refused(_))
    }
}

impl Sidebar {
    pub(crate) fn follow_lists(&mut self, cx: &mut Context<Self>) {
        let wanted: BTreeMap<Level, bool> = match self.mode {
            Mode::Resources => (self.resource_lines().into_iter())
                .filter_map(|(_, line)| self.followed_by(line))
                .collect(),
            Mode::Workspace => BTreeMap::new(),
        };
        self.followed.retain(|level, _| wanted.contains_key(level));
        for (level, by_level) in wanted {
            let fold = self.followed.entry(level.clone()).or_default();
            fold.limit = fold.limit.max(fits(cx));
            let asks = Asked {
                by_level,
                limit: fold.limit,
            };
            let before = fold.asked.replace(asks);
            if before == Some(asks) {
                continue;
            }
            if before.is_some_and(|before| before.by_level != by_level) {
                fold.rows.clear();
            }
            let goes_on = matches!(fold.state, FoldState::Shown) & !fold.rows.is_empty();
            if !goes_on {
                fold.state = FoldState::Asking;
            }
            fold.follow = Some(followed(level, asks, cx));
        }
    }

    fn followed_by(&self, line: Line) -> Option<(Level, bool)> {
        match line {
            Line::Program {
                program,
                unfolded: true,
                ..
            } => {
                let by_level = self.slot.by_level(&program)?;
                Some(((program, None), by_level))
            }
            _ => None,
        }
    }

    pub(crate) fn follow_again(&mut self, level: &Level) {
        if let Some(fold) = self.followed.get_mut(level) {
            fold.asked = None;
        }
    }

    pub(crate) fn follow_ended_lists_again(&mut self, cx: &mut Context<Self>) {
        let has_ended = self.followed.values().any(Fold::ended);
        if !has_ended {
            return;
        }
        for fold in self.followed.values_mut().filter(|fold| fold.ended()) {
            fold.asked = None;
        }
        cx.notify();
    }

    fn listed_rows(
        &mut self,
        level: &Level,
        listing: Result<FolderListing, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(fold) = self.followed.get_mut(level) else {
            return;
        };
        fold.state = match listing {
            Ok(FolderListing::Page(page)) => {
                (fold.rows, fold.more, fold.answered) = (page.rows, page.more, fold.limit);
                FoldState::Shown
            }
            Ok(FolderListing::Failed(why)) => FoldState::Failed(why),
            Ok(FolderListing::Unlisted) => FoldState::Ended(UNLISTED.to_owned()),
            Ok(FolderListing::Gone) => FoldState::Ended(GONE.to_owned()),
            Err(refusal) => FoldState::Refused(design::sentence(&refusal)),
        };
        if fold.ended() {
            fold.rows.clear();
        }
        cx.notify();
    }

    pub(crate) fn reach(&mut self, list: &Longer, asked: u32, cx: &mut Context<Self>) {
        let wanted = asked.saturating_add(fits(cx));
        let limit = match list {
            Longer::Desk => Some(&mut self.desk.limit),
            Longer::Held(holder) => {
                let level = self.workspace.levels.get_mut(holder);
                level.map(|level| &mut level.limit)
            }
            Longer::Fold(level) => self.followed.get_mut(level).map(|fold| &mut fold.limit),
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
        if self.phone.held {
            let entered = self
                .slot
                .offered()
                .find(|row| self.phone.entered(&row.program));
            if let Some(row) = entered {
                self.program_lines(row, 0, &mut lines);
            }
            return lines;
        }
        let mut shelves: Vec<&str> = Vec::new();
        for row in self.slot.offered() {
            let Some(name) = row.group.as_deref() else {
                self.program_lines(row, 0, &mut lines);
                continue;
            };
            if shelves.contains(&name) {
                continue;
            }
            shelves.push(name);
            let unfolded = self.unfolded.contains(&Node::Shelf(name.to_owned()));
            lines.push((
                0,
                Line::Shelf {
                    name: name.to_owned(),
                    unfolded,
                },
            ));
            if !unfolded {
                continue;
            }
            let shelf = (self.slot.offered()).filter(|row| row.group.as_deref() == Some(name));
            for row in shelf {
                self.program_lines(row, 1, &mut lines);
            }
        }
        lines
    }

    fn program_lines(&self, row: &SlotRow, depth: usize, lines: &mut Vec<(usize, Line)>) {
        let program = row.program.clone();
        let lists = self.slot.by_level(&program).is_some();
        let level: Level = (program.clone(), None);
        let kept_unfolded = self.unfolded.contains(&Node::Level(level.clone()));
        let unfolded = lists & (kept_unfolded | self.phone.entered(&program));
        lines.push((
            depth,
            Line::Program {
                program: program.clone(),
                label: row.label.clone(),
                icon: self.icon(&program),
                on_desk: self.has_on_desk(&program),
                lists,
                unfolded,
            },
        ));
        if unfolded {
            let above = lines.len();
            self.ungrouped_lines(&program, depth + 1, lines);
            self.level_lines(&level, depth + 1, lines);
            if lines.len() == above {
                lines.push((depth + 1, Line::Nothing { program }));
            }
        }
    }

    fn level_lines(&self, level: &Level, depth: usize, lines: &mut Vec<(usize, Line)>) {
        let (program, folder) = level;
        let icon = self.icon(program);
        let end = |words: String, failed: bool| Line::End {
            program: program.clone(),
            folder: folder.clone(),
            words,
            failed,
        };
        let Some(fold) = self.followed.get(level) else {
            lines.push((depth, end(UNLISTED.to_owned(), false)));
            return;
        };
        for row in &fold.rows {
            let (item, title) = match row {
                FolderRow::Item(listed) => (listed.item.clone(), listed.title.clone()),
                FolderRow::Folder { path, title, own } => {
                    (own.clone().unwrap_or(path.clone()), title.clone())
                }
            };
            let entry = Line::Entry {
                program: program.clone(),
                item,
                title,
                icon: icon.clone(),
            };
            lines.push((depth, entry));
        }
        let reads_more = fold.more & (fold.limit > fold.answered);
        let ends_in = match &fold.state {
            FoldState::Asking => Some(Line::Reading(format!("fold-end-{program}"))),
            FoldState::Failed(why) | FoldState::Refused(why) => Some(end(why.clone(), true)),
            FoldState::Ended(why) => Some(end(why.clone(), false)),
            FoldState::Shown if reads_more => Some(Line::Reading(format!("fold-end-{program}"))),
            FoldState::Shown if fold.more => Some(Line::More {
                list: Longer::Fold(level.clone()),
                asked: fold.answered,
            }),
            FoldState::Shown => None,
        };
        lines.extend(ends_in.map(|line| (depth, line)));
    }
}

fn followed(level: Level, asks: Asked, cx: &mut Context<Sidebar>) -> Task<()> {
    let heard = level.clone();
    let (program, folder) = level;
    let limit = asks.limit;
    match asks.by_level {
        true => {
            let ask = FolderAsk {
                program,
                folder,
                limit,
            };
            cx.follow::<SlotFolderList>(ask, move |view, listing, cx| {
                view.listed_rows(&heard, listing, cx)
            })
        }
        false => cx.follow::<SlotList>(ListAsk { program, limit }, move |view, listing, cx| {
            view.listed_rows(&heard, listing.map(flat), cx)
        }),
    }
}

fn flat(listing: Listing) -> FolderListing {
    match listing {
        Listing::Page(page) => FolderListing::Page(FolderPage {
            rows: page.rows.into_iter().map(FolderRow::Item).collect(),
            more: page.more,
        }),
        Listing::Failed(why) => FolderListing::Failed(why),
        Listing::Unlisted => FolderListing::Unlisted,
        Listing::Gone => FolderListing::Gone,
    }
}
