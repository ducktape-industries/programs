//! What the network calls a principal, as the composer offers and inserts it.
//! The roster itself is [`conversations_contract::view::Names`], shared with every view that
//! names chat principals.
use std::collections::BTreeMap;

use chat_contract::{Category, Kind, Principal, Standing};
use conversations_contract::view::Names;
use identity_contract::{Ownership, Party};

pub use mention_view::roster::{mention_choices, mention_token, mentioned};

pub fn unanswered(
    names: &Names,
    ownerships: &BTreeMap<u64, Ownership>,
    agent: &Principal,
    reader: u64,
) -> Option<&'static str> {
    let Some(Kind::Program {
        manager,
        category: Category::Agent,
        standing: Standing::Active,
        ..
    }) = names.kind(agent)
    else {
        return None;
    };
    if *manager == reader {
        return None;
    }
    match ownerships.get(&agent.account()?)? {
        Ownership::Owner => Some("its manager only"),
        Ownership::Listed(listed) if !listed.contains(&Party::Account(reader)) => {
            Some("listed people only")
        }
        Ownership::Listed(_) | Ownership::Anyone => None,
    }
}

/// Whom an agent answers, in words: its manager, and whom its `Ownership`
/// adds.
pub fn answers(names: &Names, ownership: &Ownership) -> String {
    match ownership {
        Ownership::Owner => "Answers its manager only".into(),
        Ownership::Listed(listed) => {
            let listed: Vec<String> = listed
                .iter()
                .map(|party| match party {
                    Party::Account(number) => names.member(&Principal::Account(*number)),
                    Party::Program(program) => format!("the {program} program"),
                })
                .collect();
            format!("Answers its manager and {}", listed.join(", "))
        }
        Ownership::Anyone => "Answers anyone".into(),
    }
}

impl crate::Conversation {
    pub(crate) fn room_name(&self, id: &str) -> String {
        self.place_title(id)
    }
}

#[cfg(test)]
mod tests {
    use chat::{Category, Kind, Principal, Profile, Standing};

    use super::*;

    fn profile(number: u64, name: &str, kind: Kind) -> Profile {
        Profile {
            number,
            name: name.into(),
            kind,
        }
    }

    fn agent(manager: u64, standing: Standing) -> Kind {
        Kind::Program {
            script: None,
            manager,
            category: Category::Agent,
            standing,
        }
    }

    #[test]
    fn the_pickers_offer_every_account_but_a_revoked_one() {
        let names = Names::from_roster([
            profile(1, "ada", Kind::User),
            profile(2, "scout", agent(1, Standing::Active)),
            profile(3, "forge", Kind::System("forge".into())),
            profile(4, "idle", agent(1, Standing::Suspended)),
            profile(5, "gone", agent(1, Standing::Revoked)),
        ]);
        assert_eq!(names.people().collect::<Vec<_>>(), [1, 2, 3, 4]);
        let members = [3, 4, 9].map(Principal::Account);
        let labels: Vec<_> = mention_choices(&names, &members)
            .into_iter()
            .map(|choice| choice.label)
            .collect();
        assert_eq!(labels, ["account-9", "ada", "forge", "idle", "scout"]);
        let account = Principal::Account;
        assert_eq!(names.member(&account(4)), "idle (suspended)");
        assert_eq!(names.member(&account(5)), "gone (revoked)");
        assert_eq!(names.badge(&account(1)), None);
        assert_eq!(
            names.badge(&account(2)).as_deref(),
            Some("Agent · managed by ada")
        );
        assert_eq!(names.badge(&account(3)).as_deref(), Some("Program · forge"));
        assert_eq!(names.program(&account(3)), Some("forge"));
        assert!(crate::message::agent(&names, &account(2)));
        assert!(!crate::message::agent(&names, &account(3)));
    }

    #[test]
    fn a_user_of_another_network_reads_as_their_name_at_their_link_and_their_room_is_theirs() {
        let number = chat::FOREIGN | 1;
        let afar = Kind::Foreign {
            link: 1,
            account: 18,
        };
        let names = Names::from_roster([
            profile(1, "ada", Kind::User),
            profile(number, "chief", afar),
        ])
        .with_links(&BTreeMap::from([(1, "there".to_owned())]));
        let chief = Principal::Account(number);
        assert_eq!(names.name(&chief), Some("there/chief"));
        assert_eq!(names.mention(&chief), "@there/chief");
        assert!(names.pickable(&chief));
        assert_eq!(mention_token(&chief), format!("<@{number}>"));
        assert_eq!(names.network(&chief), Some("there"));
        assert_eq!(names.network(&Principal::Account(1)), None);
        let choices = mention_choices(&names, std::slice::from_ref(&chief));
        let network = |principal: &Principal| {
            let choice = choices.iter().find(|choice| &choice.principal == principal);
            choice.and_then(|choice| choice.network.clone())
        };
        assert_eq!(network(&chief).as_deref(), Some("there"));
        assert_eq!(network(&Principal::Account(1)), None);
        let picked = choices.iter().find(|choice| choice.principal == chief);
        let menu = picked.map(|choice| choice.menu_choice().network);
        assert_eq!(menu, Some(Some("there".to_owned())));
    }

    #[test]
    fn the_mention_menu_offers_people_and_active_agents_only() {
        let names = Names::from_roster([
            profile(1, "ada", Kind::User),
            profile(2, "scout", agent(1, Standing::Active)),
            profile(3, "forge", Kind::System("forge".into())),
            profile(4, "idle", agent(1, Standing::Suspended)),
            profile(5, "gone", agent(1, Standing::Revoked)),
        ]);
        let members = [3, 4, 9].map(Principal::Account);
        let choices = mention_choices(&names, &members);
        let offered: Vec<_> = choices
            .iter()
            .map(|choice| (choice.label.as_str(), choice.offered))
            .collect();
        assert_eq!(
            offered,
            [
                ("account-9", false),
                ("ada", true),
                ("forge", false),
                ("idle", false),
                ("scout", true),
            ]
        );
    }

    #[test]
    fn who_an_agent_leaves_unanswered() {
        let names = Names::from_roster([
            profile(1, "ada", Kind::User),
            profile(2, "scout", agent(1, Standing::Active)),
            profile(3, "forge", Kind::System("forge".into())),
            profile(4, "bo", Kind::User),
            profile(5, "idle", agent(1, Standing::Suspended)),
        ]);
        let scout = Principal::Account(2);
        let heard = |ownership: Ownership, reader| {
            let ownerships = BTreeMap::from([(2, ownership)]);
            unanswered(&names, &ownerships, &scout, reader)
        };
        assert_eq!(heard(Ownership::Owner, 1), None, "its manager");
        assert_eq!(heard(Ownership::Owner, 4), Some("its manager only"));
        let bo = Ownership::Listed(vec![Party::Account(4), Party::Program("forge".into())]);
        assert_eq!(heard(bo.clone(), 4), None);
        assert_eq!(heard(bo, 9), Some("listed people only"));
        assert_eq!(heard(Ownership::Anyone, 9), None);
        let none = BTreeMap::new();
        assert_eq!(unanswered(&names, &none, &scout, 4), None, "unread");
        for other in [1, 3, 5] {
            let ownerships = BTreeMap::from([(other, Ownership::Owner)]);
            assert_eq!(
                unanswered(&names, &ownerships, &Principal::Account(other), 4),
                None
            );
        }
        assert_eq!(
            answers(
                &names,
                &Ownership::Listed(vec![
                    Party::Account(4),
                    Party::Account(9),
                    Party::Program("forge".into())
                ])
            ),
            "Answers its manager and bo, account 9, the forge program"
        );
    }
}
