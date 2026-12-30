//! The kinds of item this network's programs keep for owners of their own. Each program's code states its own
//! (`program::owns`), so a program added here is offered with nothing of this view's changed.
use ownership_contract::Linked;
use program::owns;
use programs_role::{Section, ask};
use serde::{Deserialize, Serialize};
use view::host::{Error, Host};
use view::sentence;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kind {
    /// What a default is set for.
    pub(crate) name: String,
    pub(crate) program: String,
    table: String,
    called: Vec<(String, String)>,
}

impl Kind {
    /// What a person calls many of them, by its name where the program's code brings no words.
    pub(crate) fn called(&self) -> &str {
        match sentence::carried(&self.program, &self.name, &self.called) {
            "" => &self.name,
            called => called,
        }
    }

    /// What of an item's key tells it from others of its kind.
    pub(crate) fn rest<'k>(&self, linked: &'k Linked) -> Option<&'k [u8]> {
        let is_kept_there = linked.program == self.program;
        let rest = linked.key.strip_prefix(self.table.as_bytes());
        rest.filter(|_| is_kept_there)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kinds(Vec<Kind>);

impl Kinds {
    /// By each program's name and what its code states. A code that does not read states nothing here.
    pub(crate) fn carried(of_each: impl IntoIterator<Item = (String, Vec<u8>)>) -> Kinds {
        let of_each = of_each.into_iter().filter_map(|(program, section)| {
            let stated = owns::read(&section).ok()?;
            Some(stated.into_iter().map(move |owns| Kind {
                name: owns.kind,
                program: program.clone(),
                table: owns.table,
                called: owns.called,
            }))
        });
        Kinds(of_each.flatten().collect())
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Kind> {
        self.0.iter()
    }

    pub(crate) fn named(&self, name: &str) -> Option<&Kind> {
        self.iter().find(|kind| kind.name == name)
    }

    pub(crate) fn of(&self, linked: &Linked) -> Option<&Kind> {
        self.iter().find(|kind| kind.rest(linked).is_some())
    }
}

pub(crate) async fn kinds(host: &Host) -> Result<Kinds, Error> {
    let carried = host.query_all(|page| ask::Carries {
        programs: Vec::new(),
        sections: vec![owns::SECTION.to_owned()],
        page,
    });
    let of_each = carried.await?.into_iter().filter_map(|carried| {
        let section = carried.sections.into_iter().next()?;
        match section {
            Section::Read(stated) => Some((carried.program, stated)),
            Section::Absent | Section::Unread(_) => None,
        }
    });
    Ok(Kinds::carried(of_each))
}
