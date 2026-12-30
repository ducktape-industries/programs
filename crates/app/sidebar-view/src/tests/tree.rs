//! A Workspace for the sidebar to read, answered as any program in the `hierarchy` role answers.
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use hierarchy_trait::{
    Asked, Child, Folder, Leaving, Level, Listed, Op, PageRequest, PageResponse, Place, Query,
    Reply, Sits, Spot, Stands, Step,
};
use view::testing::TestAppContext;

/// What a row of the tree stands under.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Parent {
    Top,
    Folder(u64),
    Entry(String),
}

impl Parent {
    fn of(level: &Level) -> Option<Parent> {
        match level {
            Level::Top => Some(Parent::Top),
            Level::Under(above) => Some(Parent::over(Some(above.clone()))),
            Level::Loose(_) | Level::Few(_) => None,
        }
    }

    fn over(above: Option<Child>) -> Parent {
        match above {
            None => Parent::Top,
            Some(Child::Folder(folder)) => Parent::Folder(folder),
            Some(Child::Resource(address)) => Parent::Entry(address),
        }
    }

    fn thing(self) -> Option<Child> {
        match self {
            Parent::Top => None,
            Parent::Folder(folder) => Some(Child::Folder(folder)),
            Parent::Entry(address) => Some(Child::Resource(address)),
        }
    }
}

/// A level as it stood when it was held back.
struct Shot {
    under: Parent,
    rows: Vec<(Parent, Listed)>,
    height: u64,
}

#[derive(Default)]
pub(crate) struct Tree {
    pub(super) rows: RefCell<Vec<(Parent, Listed)>>,
    pub(super) height: Cell<u64>,
    held: RefCell<Vec<Shot>>,
    pub(super) ungrouped: RefCell<Vec<String>>,
    pub(super) personal: RefCell<Vec<String>>,
    pub(super) kept: RefCell<BTreeSet<u64>>,
    over: RefCell<BTreeSet<String>>,
    pub(super) emptying: RefCell<Vec<Leaving>>,
}

impl Tree {
    pub(super) fn put(&self, parent: Parent, row: Listed) {
        self.rows.borrow_mut().push((parent, row));
        self.height.set(self.height.get() + 1);
    }

    pub(super) fn refile(&self, address: &str, parent: Parent) {
        let row = filed(address);
        self.rows.borrow_mut().retain(|(_, held)| *held != row);
        self.put(parent, row);
    }

    pub(super) fn deletes(&self, folder: u64) {
        let is_another = |row: &Listed| !matches!(row, Listed::Folder(row) if row.folder == folder);
        self.rows.borrow_mut().retain(|(_, row)| is_another(row));
        self.height.set(self.height.get() + 1);
    }

    /// A filing of a resource under something lands.
    pub(super) fn takes(&self, op: Op) {
        let Op::File {
            child: Child::Resource(address),
            place: Place::Under { above, .. },
            ..
        } = op
        else {
            panic!("no filing of a resource was sent: {op:?}");
        };
        self.refile(&address, Parent::over(above));
    }

    /// From now on these are over, and nothing else is.
    pub(super) fn ends(&self, over: &[&str]) {
        let over = over.iter().map(|address| (*address).to_owned()).collect();
        self.over.replace(over);
        self.height.set(self.height.get() + 1);
    }

    /// From now on what stands under this is answered as it stands now.
    pub(super) fn hold(&self, under: Parent) {
        self.held.borrow_mut().push(Shot {
            under,
            rows: self.rows.borrow().clone(),
            height: self.height.get(),
        });
    }

    pub(super) fn let_go(&self, under: &Parent) {
        self.held.borrow_mut().retain(|shot| shot.under != *under);
    }

    fn goes_on(&self, address: &String) -> bool {
        !self.over.borrow().contains(address)
    }

    fn drawn(&self, row: &Listed) -> Option<Listed> {
        match row {
            Listed::Resource(address) => self.goes_on(address).then(|| row.clone()),
            Listed::Folder(folder) => Some(Listed::Folder(Folder {
                kept: self.kept.borrow().contains(&folder.folder),
                ..folder.clone()
            })),
        }
    }

    fn under(&self, under: &Parent) -> (Vec<Listed>, u64) {
        let listed = |rows: &[(Parent, Listed)]| {
            let there = rows.iter().filter(|(parent, _)| parent == under);
            there.filter_map(|(_, row)| self.drawn(row)).collect()
        };
        let held = self.held.borrow();
        match held.iter().find(|shot| shot.under == *under) {
            Some(shot) => (listed(&shot.rows), shot.height),
            None => (listed(&self.rows.borrow()), self.height.get()),
        }
    }

    fn level(&self, level: Level, limit: Option<u64>) -> PageResponse<Listed> {
        let going_on = |addresses: &[String], is_there: &dyn Fn(&str) -> bool| -> Vec<Listed> {
            let there = addresses.iter().filter(|address| is_there(address));
            there
                .filter(|address| self.goes_on(address))
                .cloned()
                .map(Listed::Resource)
                .collect()
        };
        let now = self.height.get();
        let (mut items, height) = match (&level, Parent::of(&level)) {
            (_, Some(under)) => self.under(&under),
            (Level::Loose(program), None) => {
                let is_its = |address: &str| {
                    crate::workspace::resource(address).is_some_and(|(of, _)| of == *program)
                };
                (going_on(&self.ungrouped.borrow(), &is_its), now)
            }
            _ => (going_on(&self.personal.borrow(), &|_| true), now),
        };
        let limit = limit.map_or(usize::MAX, |limit| limit as usize);
        let next = (items.len() > limit).then(Vec::new);
        items.truncate(limit);
        PageResponse {
            items,
            next,
            height,
        }
    }

    fn row_of(&self, child: &Child) -> Option<(Parent, Listed)> {
        let is_it = |row: &Listed| match (child, row) {
            (Child::Folder(asked), Listed::Folder(row)) => *asked == row.folder,
            (Child::Resource(asked), Listed::Resource(row)) => asked == row,
            _ => false,
        };
        let rows = self.rows.borrow();
        rows.iter().find(|(_, row)| is_it(row)).cloned()
    }

    fn located(&self, child: &Child) -> Stands {
        let Some((mut parent, _)) = self.row_of(child) else {
            let is_loose = matches!(child, Child::Resource(address)
                if self.goes_on(address) & self.ungrouped.borrow().contains(address));
            return if is_loose {
                Stands::Loose
            } else {
                Stands::Nowhere
            };
        };
        let mut within = Vec::new();
        while let Some(above) = parent.thing() {
            let (over, row) = match self.row_of(&above) {
                Some((over, row)) => (over, Some(row)),
                None => (Parent::Top, None),
            };
            within.push(match (above, row) {
                (Child::Resource(address), _) => Step::Resource(address),
                (Child::Folder(folder), Some(Listed::Folder(row))) => Step::Folder {
                    folder,
                    name: row.name,
                    position: Vec::new(),
                },
                (Child::Folder(folder), _) => panic!("folder {folder} is not in the tree"),
            });
            parent = over;
        }
        within.reverse();
        Stands::At(Sits {
            within,
            position: Vec::new(),
        })
    }

    pub(super) fn answer(&self, asked: Query) -> Reply {
        match asked {
            Query::Beneath {
                levels,
                page: PageRequest { limit, .. },
            } => {
                let pages = levels.into_iter().map(|level| self.level(level, limit));
                Reply::Beneath(pages.collect())
            }
            Query::Located { children } => {
                Reply::Located(children.iter().map(|child| self.located(child)).collect())
            }
            Query::Emptying { .. } => Reply::Emptying(PageResponse {
                items: self.emptying.borrow().clone(),
                next: None,
                height: self.height.get(),
            }),
            Query::Kept { addresses } => {
                panic!("the sidebar reads who keeps a folder with its row: {addresses:?}")
            }
        }
    }
}

pub(super) fn folder(folder: u64, name: &str) -> Listed {
    Listed::Folder(Folder {
        folder,
        name: name.to_owned(),
        description: String::new(),
        kept: false,
    })
}

pub(super) fn filed(address: &str) -> Listed {
    Listed::Resource(address.to_owned())
}

pub(super) fn entry(address: &str) -> Child {
    Child::Resource(address.to_owned())
}

/// The op that files one thing where nobody else comes to read it by that.
pub(super) fn files(child: Child, parent: Parent, spot: Spot) -> Op {
    let place = Place::Under {
        above: parent.thing(),
        spot,
    };
    Op::File {
        child,
        place,
        shown: false,
    }
}

/// The network's Workspace is `tree`.
pub(super) fn answers_as(cx: &TestAppContext, tree: &Rc<Tree>) {
    let answering = tree.clone();
    cx.host()
        .handle::<view::prelude::Query<Asked>>(move |asked| Ok(answering.answer(asked)));
}
