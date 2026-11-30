//! What the network calls a principal, as the composer offers and inserts it.
//! The roster itself is [`conversations::view::Names`], shared with every view that
//! names chat principals.
use std::collections::BTreeMap;

use chat::{Category, Kind, Principal, Standing};
use conversations::view::Names;
use identity::{Ownership, Party};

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

/// The other account of a dm room `mine` is in.
pub fn dm_peer_of(mine: u64, channel_id: &str) -> Option<u64> {
    let (a, b) = chat::dm_peers(channel_id)?;
    (mine == a).then_some(b).or((mine == b).then_some(a))
}

pub(crate) static NO_NAMES: Names = Names::empty();

pub fn direct_peer_of(names: &Names, mine: u64, channel_id: &str) -> Option<Principal> {
    if let Some(peer) = dm_peer_of(mine, channel_id) {
        return Some(Principal::Account(peer));
    }
    let (account, link, theirs) = chat::foreign_dm_peers(channel_id)?;
    let afar = (account == mine).then(|| names.issued(link, theirs));
    afar.flatten().map(Principal::Account)
}

pub(crate) fn room_title(
    names: Option<&Names>,
    mine: Option<u64>,
    room: &str,
    name: Option<&str>,
) -> Option<String> {
    match chat::is_direct(room) {
        true => {
            let (names, mine) = names.zip(mine)?;
            Some(names.member(&direct_peer_of(names, mine, room)?))
        }
        false => name.map(|name| format!("#{name}")),
    }
}

pub fn direct_of_mine(mine: u64, channel_id: &str) -> bool {
    let afar = chat::foreign_dm_peers(channel_id).is_some_and(|(account, _, _)| account == mine);
    dm_peer_of(mine, channel_id).is_some() || afar
}

pub(crate) fn direct_room(names: &Names, mine: u64, peer: &Principal) -> Option<String> {
    let account = peer.account()?;
    Some(match names.afar(account) {
        Some((link, theirs)) => chat::foreign_dm_channel_id(mine, theirs, link),
        None => chat::dm_channel_id(mine, account),
    })
}

pub(crate) fn peer_key(peer: &Principal) -> String {
    match peer {
        Principal::Account(account) => account.to_string(),
        Principal::Root => "root".into(),
    }
}

pub(crate) fn unnamed(peer: &Principal) -> String {
    match peer {
        Principal::Account(account) => crate::words::account(*account),
        other => peer_key(other),
    }
}

#[cfg(not(feature = "notifier"))]
impl crate::Chat {
    pub(crate) fn dm_peer(&self) -> Option<(String, bool)> {
        let room = self.room.as_ref()?;
        let names = self.names.ready()?;
        let peer = direct_peer_of(names, self.my_account()?, &room.id)?;
        Some((names.member(&peer), crate::message::agent(names, &peer)))
    }

    pub(crate) fn room_name(&self, id: &str) -> String {
        if !crate::place::is_room(id) {
            return self.place_title(id);
        }
        let peer = (self.names.ready())
            .zip(self.my_account())
            .and_then(|(names, me)| Some(names.member(&direct_peer_of(names, me, id)?)));
        let name = |name: &str| match chat::is_direct(id) {
            true => name.to_owned(),
            false => format!("#{name}"),
        };
        peer.unwrap_or_else(|| match self.info(id) {
            Some(info) => name(&info.channel.name),
            None => name(&view::design::short_hex(id)),
        })
    }

    pub(crate) fn intro(&self) -> Option<String> {
        let room = self.room.as_ref()?;
        if !crate::place::is_room(&room.id) {
            return None;
        }
        Some(match self.dm_peer() {
            Some((peer, _)) => {
                format!("This is the very beginning of your conversation with {peer}.")
            }
            None => {
                let name = self
                    .info(&room.id)
                    .map_or(room.id.as_str(), |info| info.channel.name.as_str());
                format!(
                    "This is the very beginning of #{name}. Say hello, or pin what the room is for."
                )
            }
        })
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
        assert_eq!(names.name(&chief), Some("chief@there"));
        assert_eq!(names.mention(&chief), "@chief@there");
        let room = chat::foreign_dm_channel_id(1, 18, 1);
        assert_eq!(direct_peer_of(&names, 1, &room), Some(chief.clone()));
        assert_eq!(direct_peer_of(&names, 2, &room), None);
        assert_eq!(direct_room(&names, 1, &chief), Some(room));
        let unheard = chat::foreign_dm_channel_id(1, 7, 2);
        assert_eq!(direct_peer_of(&names, 1, &unheard), None);
        assert!(direct_of_mine(1, &unheard));
        assert!(!names.pickable(&chief));
        assert_eq!(mention_token(&chief), format!("<@{number}>"));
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
