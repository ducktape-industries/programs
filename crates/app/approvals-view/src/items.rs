//! What an op names that a program keeps, a room by its id say, called as that program calls it now.
//! It is asked anew each time a request is read and never held with it, for a thing can be renamed.
//! Of a signed request it is what its signer read, which approvals keeps.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use approvals_contract::Called;
use futures::future::join_all;
use view::accounts::{Names, Principal};
use view::labels::{Named, of_paths};
use view::methods::{Field, Value};

use crate::describe::{Asks, Said, Told};
use crate::read::Source;

type Path = Vec<String>;

/// What each program calls what it keeps, by path.
pub(crate) type ItemNames = BTreeMap<String, BTreeMap<Path, String>>;

pub(crate) fn as_read(called: Vec<Called>) -> ItemNames {
    let mut names = ItemNames::new();
    for thing in called {
        let kept = names.entry(thing.program).or_default();
        kept.insert(thing.path, thing.name);
    }
    names
}

fn items(value: &Value) -> Vec<(&String, &Path)> {
    match value {
        Value::Item { program, path, .. } => vec![(program, path)],
        Value::List(values) => values.iter().flat_map(items).collect(),
        _ => Vec::new(),
    }
}

fn things(value: &Value, names: &Names) -> Vec<Called> {
    match value {
        Value::Item {
            program,
            path,
            said,
        } => vec![Called {
            program: program.clone(),
            path: path.clone(),
            name: said.clone(),
        }],
        Value::Account(number) => vec![Called {
            program: abi::role::IDENTITY.to_owned(),
            path: vec![number.to_string()],
            name: names.member(&Principal::Account(*number)),
        }],
        Value::List(values) => (values.iter())
            .flat_map(|value| things(value, names))
            .collect(),
        _ => Vec::new(),
    }
}

fn called(value: &Value, names: &ItemNames) -> Value {
    match value {
        Value::Account(number) => {
            let kept = names.get(abi::role::IDENTITY);
            let name = kept.and_then(|kept| kept.get([number.to_string()].as_slice()));
            name.map_or_else(|| value.clone(), |name| Value::Text(name.clone()))
        }
        Value::Item {
            program,
            path,
            said,
        } => {
            let name = names.get(program).and_then(|kept| kept.get(path));
            Value::Item {
                program: program.clone(),
                path: path.clone(),
                said: name.unwrap_or(said).clone(),
            }
        }
        Value::List(values) => {
            Value::List(values.iter().map(|value| called(value, names)).collect())
        }
        value => value.clone(),
    }
}

pub(crate) fn untailed(title: String, fields: &[Field]) -> String {
    let before = |field: &Field| match &field.value {
        Value::Item { said, .. } => {
            let before = title.strip_suffix(said.as_str())?;
            before.strip_suffix(" · ").map(str::to_owned)
        }
        _ => None,
    };
    fields.iter().find_map(before).unwrap_or(title)
}

impl Asks {
    fn items(&self) -> Vec<(&String, &Path)> {
        let told = self.ops().iter().filter_map(Said::told);
        let facts = told.flat_map(|told| &told.facts);
        facts.flat_map(|fact| items(&fact.value)).collect()
    }

    /// Everything the ops name, as it is called on the screen.
    pub(crate) fn things(&self, names: &Names) -> Vec<Called> {
        let told = self.ops().iter().filter_map(Said::told);
        let facts = told.flat_map(|told| &told.facts);
        let mut named: Vec<Called> = Vec::new();
        for thing in facts.flat_map(|fact| things(&fact.value, names)) {
            let is_said = !thing.name.is_empty();
            if is_said && !named.contains(&thing) {
                named.push(thing);
            }
        }
        named
    }

    pub(crate) fn called(self: &Rc<Self>, names: &ItemNames) -> Rc<Self> {
        if names.is_empty() {
            return self.clone();
        }
        let said = |said: &Said| match said {
            Said::Described(told) => {
                let mut told: Told = told.clone();
                for fact in &mut told.facts {
                    fact.value = called(&fact.value, names);
                }
                Said::Described(told)
            }
            unread => unread.clone(),
        };
        Rc::new(match &**self {
            Asks::Decision(_) => return self.clone(),
            Asks::One(one) => Asks::One(said(one)),
            Asks::Several { ops, groups } => Asks::Several {
                ops: ops.iter().map(said).collect(),
                groups: groups.clone(),
            },
        })
    }
}

impl Source {
    pub(crate) async fn item_names<'a>(
        &self,
        asks: impl IntoIterator<Item = &'a Asks>,
    ) -> ItemNames {
        let mut kept: BTreeMap<&String, BTreeSet<&Path>> = BTreeMap::new();
        for (program, path) in asks.into_iter().flat_map(Asks::items) {
            kept.entry(program).or_default().insert(path);
        }
        let each = kept.into_iter().map(|(program, paths)| async move {
            let paths: Vec<Path> = paths.into_iter().cloned().collect();
            let names = of_paths::<Named>(&self.host, program, &paths).await;
            (program.clone(), names)
        });
        join_all(each).await.into_iter().collect()
    }
}
