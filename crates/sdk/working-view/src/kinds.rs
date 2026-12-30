//! What kind of thing a link leads to, told by the role its program fills, so that a list draws a
//! conversation, a page, a change and a task each in its own way whichever program keeps them.
use std::future::Future;

use forge_trait::links::ChangeLinked;
use programs_role::{Filled, ask};
use view::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Talk,
    Page,
    File,
    Code,
    Task,
}

const ROLES: [(&str, Kind); 6] = [
    (messaging_trait::NAME, Kind::Talk),
    (rooms_trait::NAME, Kind::Talk),
    (pages_trait::NAME, Kind::Page),
    (files_trait::NAME, Kind::File),
    (forge_trait::NAME, Kind::Code),
    (tasks_trait::NAME, Kind::Task),
];

static NONE_READ: Kinds = Kinds(Vec::new());

/// The programs that fill a role which says what they keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kinds(Vec<(String, Kind)>);

impl Kinds {
    pub fn of(filled: Vec<Filled>) -> Kinds {
        let kind = |role: &str| ROLES.iter().find(|(named, _)| *named == role);
        let kept = filled.into_iter();
        let kept = kept.filter_map(|filled| Some((filled.program, kind(&filled.role)?.1)));
        Kinds(kept.collect())
    }

    /// Kept current in a view, which hears of it where a role changes hands.
    pub fn follow<V: 'static>(
        view: &mut V,
        at: fn(&mut V) -> &mut Reread<Kinds>,
        cx: &mut Context<V>,
        then: fn(&mut V, &mut Context<V>),
    ) {
        cx.stand(view, at, ask::Filled, Kinds::of, then);
    }

    /// As read last, or that nothing is known of any program yet.
    pub fn now(read: &Reread<Kinds>) -> &Kinds {
        read.ready().unwrap_or(&NONE_READ)
    }

    pub fn read(host: &Host) -> impl Future<Output = Result<Kinds, Error>> + 'static + use<> {
        let filled = host.query(ask::Filled);
        async move { filled.await.map(Kinds::of) }
    }

    /// What the program a link names keeps. A link from before programs had a namespace names it by the
    /// last part of its name alone.
    pub fn at(&self, program: &str) -> Option<Kind> {
        let has_no_namespace = !program.contains('/');
        let is_it = |named: &str| match has_no_namespace {
            true => named.rsplit('/').next() == Some(program),
            false => named == program,
        };
        let kept = self.0.iter().find(|(named, _)| is_it(named));
        kept.map(|(_, kind)| *kind)
    }

    pub fn icon(&self, program: &str) -> &'static str {
        self.at(program).map_or("link", Kind::icon)
    }

    /// The change of the code a link leads to, or a message of whose conversation it does.
    pub fn change(&self, link: &ducklink::Link) -> Option<ChangeLinked> {
        let is_of_the_code = self.at(&link.program) == Some(Kind::Code);
        let change = is_of_the_code.then(|| ChangeLinked::read(&link.tail));
        change.flatten()
    }
}

impl Kind {
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Talk => "message-square",
            Kind::Page => "file-text",
            Kind::File => "link",
            Kind::Code => "git-pull-request",
            Kind::Task => "list-checks",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds() -> Kinds {
        let filled = |role: &str, program: &str| Filled {
            role: role.to_owned(),
            program: program.to_owned(),
            office: false,
        };
        Kinds::of(vec![
            filled("forge", "acme/sources"),
            filled("pages", "acme/papers"),
            filled("notifications", "acme/bell"),
        ])
    }

    #[test]
    fn a_program_keeps_what_the_role_it_fills_says_whatever_it_is_called() {
        let kinds = kinds();
        assert_eq!(kinds.at("acme/sources"), Some(Kind::Code));
        assert_eq!(kinds.at("sources"), Some(Kind::Code));
        assert_eq!(kinds.at("acme/papers"), Some(Kind::Page));
        for other in ["acme/bell", "wasabi/sources", "forge", "acme/forge"] {
            assert_eq!(kinds.at(other), None, "{other}");
        }
        assert_eq!(kinds.icon("acme/bell"), "link");
    }

    #[test]
    fn a_change_is_one_only_where_the_program_keeps_code() {
        let link = |path: &str| {
            let link = format!("duck://example-0a1b2c3d/@acme/{path}");
            ducklink::Link::parse(&link).expect("a link")
        };
        let change = kinds().change(&link("sources/bakery/change/7"));
        assert_eq!(change.map(|change| change.n), Some(7));
        for other in ["sources/bakery", "papers/bakery/change/7"] {
            assert_eq!(kinds().change(&link(other)), None, "{other}");
        }
    }
}
