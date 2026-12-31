//! The one row the program keeps, and what follows from it with nothing else asked: which changes a
//! block takes in, and what stands once they have landed.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, BlobId, ProgramId};
use programs_role::{
    Before, Brought, Came, Change, Course, Entry, Holder, Pending, View, sets_in_need,
};
use store::Item;

pub const BOOK: Item<Book> = Item::new("book");

/// All there is of a name.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Line {
    /// Every id it runs or ran by, the one of now first.
    pub names: Vec<ProgramId>,
    pub holder: Holder,
    pub program: Option<Entry>,
    pub view: Option<BlobId>,
    pub hears_all: bool,
    pub before: Option<Before>,
}

impl Line {
    fn held(name: &str, holder: Holder) -> Line {
        Line {
            names: vec![name.to_owned()],
            holder,
            program: None,
            view: None,
            hears_all: false,
            before: None,
        }
    }

    pub fn name(&self) -> &ProgramId {
        &self.names[0]
    }

    pub fn code(&self) -> Option<BlobId> {
        let runs = self.program.as_ref().map(|entry| entry.code);
        runs.or(self.view)
    }

    pub fn shows(&self) -> Option<View> {
        let view = self.view?;
        let name = self.name().clone();
        Some(View { name, view })
    }

    fn params(&self) -> &[u8] {
        let runs = self.program.as_ref();
        runs.map_or(&[], |entry| entry.params.as_slice())
    }
}

/// A change somebody made, with what came of it.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Made {
    pub course: Course,
    /// The code it was made over.
    pub over: Option<BlobId>,
    /// Whether the kernel has it wait, and so asks for it again by itself.
    pub taken_up: bool,
    /// The how manieth it was to end.
    pub closed: Option<u64>,
}

#[derive(Clone, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Book {
    pub lines: Vec<Line>,
    pub roles: BTreeMap<String, ProgramId>,
    /// In the order they were made.
    pub made: Vec<Made>,
    pub closed: u64,
    /// The accounts that ask to update every name, and whether the vote lets them.
    pub lets: BTreeMap<AccountNumber, bool>,
    /// The validators whose nodes prepared a code.
    pub prepared: BTreeMap<BlobId, BTreeSet<Vec<u8>>>,
    /// The last block the kernel told what landed in.
    pub told: u64,
}

pub fn has_landed(course: &Course) -> bool {
    matches!(course.came, Came::Landed { .. })
}

impl Book {
    pub fn under(&self, name: &str) -> Option<&Line> {
        self.lines.iter().find(|line| line.name() == name)
    }

    /// The line of a name, by one it had before where no other has that now.
    pub fn line(&self, name: &str) -> Option<&Line> {
        let had = |line: &&Line| line.names.iter().any(|had| had == name);
        self.under(name).or_else(|| self.lines.iter().find(had))
    }

    pub fn code(&self, name: &str) -> Option<BlobId> {
        self.under(name).and_then(Line::code)
    }

    /// The line of a name, held by `holder` where nobody held it.
    pub fn hold(&mut self, name: &str, holder: Holder) -> &mut Line {
        let found = self.lines.iter().position(|line| line.name() == name);
        let at = found.unwrap_or_else(|| {
            self.lines.push(Line::held(name, holder));
            self.lines.len() - 1
        });
        &mut self.lines[at]
    }

    /// The changes still to land, by the block they are due in.
    pub fn waiting(&self) -> Vec<usize> {
        let mut waiting: Vec<usize> = (0..self.made.len())
            .filter(|at| self.made[*at].closed.is_none())
            .collect();
        waiting.sort_by_key(|at| self.made[*at].course.height);
        waiting
    }

    pub fn moves(&self, at: usize, name: &str) -> bool {
        let names = self.made[at].course.change.names();
        names.iter().any(|moved| moved == name)
    }

    fn needs(&self, waiting: &[usize]) -> BTreeMap<usize, BTreeSet<usize>> {
        let of = |at: usize| -> BTreeSet<usize> {
            let Came::Waits { after } = &self.made[at].course.came else {
                return BTreeSet::new();
            };
            let others = waiting.iter().copied().filter(|other| *other != at);
            others
                .filter(|other| after.iter().any(|name| self.moves(*other, name)))
                .collect()
        };
        waiting.iter().map(|at| (*at, of(*at))).collect()
    }

    /// The changes a block takes in: due by then, each the first that waits for its names, and none that
    /// needs one still to come. Two that need each other wait for nothing of the other.
    pub fn ready(&self, height: u64) -> Vec<usize> {
        if height <= self.told {
            return Vec::new();
        }
        let waiting = self.waiting();
        let needs = self.needs(&waiting);
        let sets = sets_in_need(&needs).into_iter().enumerate();
        let turns: BTreeMap<_, _> = sets
            .flat_map(|(turn, set)| set.into_iter().map(move |at| (at, turn)))
            .collect();
        let first_of_its_names = |at: usize| {
            let names = self.made[at].course.change.names();
            let mut earlier = waiting.iter().take_while(|other| **other != at);
            !earlier.any(|other| names.iter().any(|name| self.moves(*other, name)))
        };
        let needs_none_first = |at: usize| needs[&at].iter().all(|need| turns[need] == turns[&at]);
        let mut ready = waiting.clone();
        ready.retain(|at| self.made[*at].course.height <= height);
        ready.retain(|at| first_of_its_names(*at));
        ready.retain(|at| needs_none_first(*at));
        ready
    }

    /// As the kernel is to run it in a block.
    pub fn taken_in(&self, height: u64) -> Book {
        self.with(&self.ready(height))
    }

    /// As it stands once every change due by a block has landed, but those the kernel has wait, of which
    /// nobody knows when they do.
    pub fn as_of(&self, height: u64) -> Book {
        let mut due = self.waiting();
        due.retain(|at| self.made[*at].course.height <= height);
        due.retain(|at| !self.made[*at].taken_up);
        self.with(&due)
    }

    pub fn with(&self, landing: &[usize]) -> Book {
        let mut then = self.clone();
        for at in landing {
            let change = self.made[*at].course.change.clone();
            then.apply(&change, self.made[*at].course.height, 0);
        }
        then
    }

    pub fn apply(&mut self, change: &Change, height: u64, time: u64) {
        let program = change.program().to_owned();
        let was = self.under(&program).cloned();
        let mut takes_a_role = false;
        match change {
            Change::Publish { roles, .. } => {
                let fills = |role| self.roles.get(role) == Some(&program);
                takes_a_role = !roles.iter().all(fills);
                self.roles.retain(|_, filled| *filled != program);
                let given = roles.iter().map(|role| (role.clone(), program.clone()));
                self.roles.extend(given);
            }
            Change::Remove(_) => self.roles.retain(|_, filled| *filled != program),
            Change::Rename { to, .. } => {
                for filled in self.roles.values_mut() {
                    if *filled == program {
                        filled.clone_from(to);
                    }
                }
            }
            _ => {}
        }
        let line = self.hold(&program, Holder::Vote);
        match change {
            Change::Set(entry) | Change::Publish { entry, .. } => {
                line.program = Some(entry.clone());
            }
            Change::SetView(view) => line.view = Some(view.view),
            Change::Remove(_) => {
                line.program = None;
                line.hears_all = false;
            }
            Change::RemoveView(_) => line.view = None,
            Change::SetHook(_) => line.hears_all = line.program.is_some(),
            Change::RemoveHook(_) => line.hears_all = false,
            Change::Rename { to, .. } => {
                line.names.insert(0, to.clone());
                line.before = None;
                if let Some(entry) = &mut line.program {
                    entry.program.clone_from(to);
                }
            }
        }
        let Some(was) = was else {
            return;
        };
        let same_params = was.params() == line.params();
        let goes_on = same_params & !takes_a_role;
        let same_code = was.code() == line.code();
        if goes_on & same_code {
            return;
        }
        let back_to = was.code().filter(|_| goes_on & line.code().is_some());
        line.before = back_to.map(|code| Before {
            program,
            code,
            height,
            time,
            undone: (was.before)
                .is_some_and(|last| !last.undone & (Some(last.code) == line.code())),
        });
    }

    /// The change that brought the code of `line`, the last one that gave any of its names another code.
    pub fn brought(&self, line: &Line) -> Option<Brought> {
        let runs = line.code()?;
        let brings = |made: &&Made| {
            let change = &made.course.change;
            let is_its = line.names.iter().any(|name| name == change.program());
            is_its && change.code() == Some(runs)
        };
        let landed = self.made.iter().filter(brings).filter_map(|made| {
            let Came::Landed { time, before } = made.course.came else {
                return None;
            };
            let brought = Brought {
                height: made.course.height,
                time,
                by: made.course.by,
            };
            (before != Some(runs)).then_some((made.closed, brought))
        });
        let last = landed.max_by_key(|(closed, _)| *closed);
        last.map(|(_, brought)| brought)
    }

    /// A change that waits, as whoever hears of it is told.
    pub fn pending(&self, at: usize) -> Pending {
        let Course {
            height, change, by, ..
        } = self.made[at].course.clone();
        Pending { height, change, by }
    }

    /// Ends a change, as the last that has.
    pub fn close(&mut self, at: usize, came: Came) {
        self.closed += 1;
        let made = &mut self.made[at];
        made.course.came = came;
        made.closed = Some(self.closed);
    }

    /// The changes that ended, the last first.
    pub fn over(&self) -> Vec<&Course> {
        let mut over: Vec<&Made> = self
            .made
            .iter()
            .filter(|made| made.closed.is_some())
            .collect();
        over.sort_by_key(|made| std::cmp::Reverse(made.closed));
        over.into_iter().map(|made| &made.course).collect()
    }

    /// Without the names a read list keeps from whoever reads.
    pub fn shown_without(mut self, unread: &[ProgramId]) -> Book {
        self.lines
            .retain(|line| !line.names.iter().any(|name| unread.contains(name)));
        self.made.retain(|made| {
            let names = made.course.change.names();
            !names.iter().any(|name| unread.contains(name))
        });
        self.roles.retain(|_, program| !unread.contains(program));
        self
    }
}
