//! Who the reader is shown: the names and faces of the accounts drawn, whom an agent answers, and
//! whom the name being typed finds.
use chat_contract::Principal;
use conversations_contract::Block;
use identity_contract::{Ownership, Party};
use view::Context;
use view::accounts::{Found, Names};
use view::faces::{Faces, Wearer};
use view::says;

use crate::Conversation;

pub use mention_view::roster::mentioned;

/// Whom an agent answers, in words: its manager, and whom its `Ownership`
/// adds.
pub fn answers(names: &Names, ownership: &Ownership) -> String {
    match ownership {
        Ownership::Owner => says!("Answers its manager only", "관리자에게만 답합니다").into(),
        Ownership::Listed(listed) => {
            let listed: Vec<String> = listed
                .iter()
                .map(|party| match party {
                    Party::Account(number) => names.member(&Principal::Account(*number)),
                    Party::Program(program) => says!(
                        format!("the {program} program"),
                        format!("{program} 프로그램")
                    ),
                })
                .collect();
            says!(
                format!("Answers its manager and {}", listed.join(", ")),
                format!("관리자와 {}에게 답합니다", listed.join(", "))
            )
        }
        Ownership::Anyone => says!("Answers anyone", "누구에게나 답합니다").into(),
    }
}

impl Conversation {
    pub(crate) fn names(&self) -> &Names {
        self.accounts.names()
    }

    pub(crate) fn faces(&self) -> &Faces {
        self.accounts.faces()
    }

    pub(crate) fn tagged_in<'a>(&self, drawn: impl Iterator<Item = &'a [Block]>) -> Vec<Wearer> {
        if !self.host_draws_ranges {
            return Vec::new();
        }
        drawn
            .flat_map(crate::message::accounts_tagged)
            .map(|account| self.faces().of(account))
            .collect()
    }

    pub(crate) fn room_name(&self, id: &str) -> String {
        self.place_title(id)
    }

    pub(crate) fn look_for_people(&mut self, typed: Option<String>, cx: &mut Context<Self>) {
        let Some(typed) = typed else {
            self.people.close();
            return;
        };
        Found::look(
            self,
            &typed,
            cx,
            |chat| &mut chat.people,
            |chat| &mut chat.accounts,
        );
    }
}

#[cfg(test)]
mod tests {
    use chat::{Category, Kind, Profile, Standing};

    use super::*;

    #[test]
    fn whom_an_agent_answers_is_said_by_name() {
        let person = |number, name: &str| Profile {
            number,
            name: name.into(),
            kind: Kind::User,
        };
        let scout = Profile {
            kind: Kind::Program {
                script: None,
                manager: 1,
                category: Category::Agent,
                standing: Standing::Active,
            },
            ..person(2, "scout")
        };
        let names = Names::from_roster([person(1, "ada"), scout]);
        let listed = vec![Party::Account(1), Party::Program("forge".into())];
        assert_eq!(
            answers(&names, &Ownership::Listed(listed)),
            "Answers its manager and ada, the forge program"
        );
        assert_eq!(answers(&names, &Ownership::Anyone), "Answers anyone");
        assert!(crate::message::agent(&names, &Principal::Account(2)));
        assert!(!crate::message::agent(&names, &Principal::Account(1)));
    }
}
