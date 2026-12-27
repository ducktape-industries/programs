//! What the network calls a principal in chat's rooms: a room's title, a direct room's peer, an
//! agent. Who they are is read as they are drawn (`view::accounts`).
use chat_contract::{Category, Kind, Principal};
use view::accounts::Names;
use view::particle;
use view::prelude::*;

/// Whether the roster says `principal` is an agent: its face wears the agent tint.
pub fn agent(names: &Names, principal: &Principal) -> bool {
    matches!(
        names.kind(principal),
        Some(Kind::Program {
            category: Category::Agent,
            ..
        })
    )
}

/// The other account of a dm room `mine` is in.
pub fn dm_peer_of(mine: u64, channel_id: &str) -> Option<u64> {
    let (a, b) = chat_contract::dm_peers(channel_id)?;
    (mine == a).then_some(b).or((mine == b).then_some(a))
}

pub fn direct_peer_of(names: &Names, mine: u64, channel_id: &str) -> Option<Principal> {
    if let Some(peer) = dm_peer_of(mine, channel_id) {
        return Some(Principal::Account(peer));
    }
    let (account, link, theirs) = chat_contract::foreign_dm_peers(channel_id)?;
    let afar = (account == mine).then(|| names.issued(link, theirs));
    afar.flatten().map(Principal::Account)
}

/// Whether `names` were asked who the direct room `channel_id` of `mine` is with: until they were,
/// nothing is said of whom it is with.
pub(crate) fn peer_is_read(names: &Names, mine: u64, channel_id: &str) -> bool {
    if let Some(peer) = dm_peer_of(mine, channel_id) {
        return names.holds(peer);
    }
    let afar = chat_contract::foreign_dm_peers(channel_id);
    let Some((_, link, theirs)) = afar.filter(|(account, _, _)| *account == mine) else {
        return true;
    };
    let here = names.issued(link, theirs);
    names.holds_issued(link, theirs) && here.is_none_or(|here| names.holds(here))
}

pub(crate) fn room_title(
    names: &Names,
    mine: Option<u64>,
    room: &str,
    name: Option<&str>,
) -> Option<String> {
    match chat_contract::is_direct(room) {
        true => Some(names.member(&direct_peer_of(names, mine?, room)?)),
        false => name.map(|name| format!("#{name}")),
    }
}

pub fn direct_of_mine(mine: u64, channel_id: &str) -> bool {
    let afar =
        chat_contract::foreign_dm_peers(channel_id).is_some_and(|(account, _, _)| account == mine);
    dm_peer_of(mine, channel_id).is_some() || afar
}

pub(crate) fn peer_key(peer: &Principal) -> String {
    match peer {
        Principal::Account(account) => account.to_string(),
        Principal::Root => "root".into(),
    }
}

pub(crate) fn handle(peer: &Principal) -> String {
    match peer {
        Principal::Account(account) => crate::words::handle(*account),
        other => peer_key(other),
    }
}

pub(crate) fn unnamed(peer: &Principal) -> String {
    match peer {
        Principal::Account(account) => crate::words::account(*account),
        other => peer_key(other),
    }
}

impl crate::Chat {
    pub(crate) fn names(&self) -> &Names {
        self.accounts.names()
    }

    pub(crate) fn read_names_again(&mut self, cx: &mut Context<Self>) {
        self.accounts.ask_again();
        cx.notify();
    }

    pub(crate) fn faces(&self) -> &view::faces::Faces {
        self.accounts.faces()
    }

    pub(crate) fn dm_peer(&self) -> Option<(String, bool)> {
        let room = self.room.as_ref()?;
        let names = self.names();
        let peer = direct_peer_of(names, self.my_account()?, &room.id)?;
        let name = Some(names.member(&peer)).filter(|name| !name.is_empty())?;
        Some((name, agent(names, &peer)))
    }

    /// The two people of the open direct room, as its id names them, in the order its seats list them.
    pub(crate) fn dm_pair(&self) -> Option<[Principal; 2]> {
        let (room, me) = (self.room.as_ref()?, self.my_account()?);
        let peer = direct_peer_of(self.names(), me, &room.id)?;
        let mut pair = [Principal::Account(me), peer];
        pair.sort();
        Some(pair)
    }

    /// What a room is called where it is shown: a direct room by whom it is with, another by its
    /// name. Nothing while that is still out, and its id only where it is not being read.
    pub(crate) fn room_name(&self, id: &str) -> String {
        if !crate::place::is_room(id) {
            return self.place_title(id);
        }
        let names = self.names();
        let mine = self.my_account().filter(|me| direct_of_mine(*me, id));
        if let Some(peer) = mine.and_then(|me| direct_peer_of(names, me, id)) {
            return names.member(&peer);
        }
        let is_peer_out = mine.is_some_and(|me| !peer_is_read(names, me, id));
        let name = |name: &str| match chat_contract::is_direct(id) {
            true => name.to_owned(),
            false => format!("#{name}"),
        };
        match self.info(id) {
            _ if is_peer_out => String::new(),
            Some(info) => name(&info.channel.name),
            None if self.named.is_out(id) => String::new(),
            None => name(&view::design::short_hex(id)),
        }
    }

    pub(crate) fn intro(&self) -> Option<String> {
        let room = self.room.as_ref()?;
        if !crate::place::is_room(&room.id) {
            return None;
        }
        Some(match self.dm_peer() {
            Some((peer, _)) => {
                says!(
                    format!("This is the very beginning of your conversation with {peer}."),
                    format!("{}의 대화가 여기서 시작됩니다.", particle::with(&peer))
                )
            }
            None if self.is_unheld(&room.id) => {
                crate::words::unheld(chat_contract::is_direct(&room.id)).to_owned()
            }
            None if chat_contract::is_direct(&room.id) => return None,
            None => {
                let name = &self.info(&room.id)?.channel.name;
                says!(
                    format!(
                        "This is the very beginning of #{name}. Say hello, or pin what the room is for."
                    ),
                    format!(
                        "#{name} 채널의 시작입니다. 인사를 남기거나 이 방이 어떤 곳인지 적어 고정해 보세요."
                    )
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
    fn a_revoked_account_is_listed_no_longer_and_says_so() {
        let names = Names::from_roster([
            profile(1, "ada", Kind::User),
            profile(2, "scout", agent(1, Standing::Active)),
            profile(3, "forge", Kind::System("forge".into())),
            profile(4, "idle", agent(1, Standing::Suspended)),
            profile(5, "gone", agent(1, Standing::Revoked)),
        ]);
        let account = Principal::Account;
        let listed = [1, 2, 3, 4, 5].map(|number| names.listed(&account(number)));
        assert_eq!(listed, [true, true, true, true, false]);
        assert_eq!(names.member(&account(4)), "idle (suspended)");
        assert_eq!(names.member(&account(5)), "gone (revoked)");
        assert_eq!(names.badge(&account(1)), None);
        assert_eq!(
            names.badge(&account(2)).as_deref(),
            Some("Agent · managed by ada")
        );
        assert_eq!(names.badge(&account(3)).as_deref(), Some("Program · forge"));
        assert_eq!(names.program(&account(3)), Some("forge"));
        assert!(crate::names::agent(&names, &account(2)));
        assert!(!crate::names::agent(&names, &account(3)));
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
        .with_links(&std::collections::BTreeMap::from([(1, "there".to_owned())]));
        let chief = Principal::Account(number);
        assert_eq!(names.name(&chief), Some("there/chief"));
        assert_eq!(names.mention(&chief), "@there/chief");
        let room = chat::foreign_dm_channel_id(1, 18, 1);
        assert_eq!(direct_peer_of(&names, 1, &room), Some(chief.clone()));
        assert_eq!(direct_peer_of(&names, 2, &room), None);
        assert_eq!(chat::direct_channel_id(1, number, names.afar(number)), room);
        assert_eq!(chat::direct_channel_id(1, 7, names.afar(7)), "dm-1-7");
        let unheard = chat::foreign_dm_channel_id(1, 7, 2);
        assert_eq!(direct_peer_of(&names, 1, &unheard), None);
        assert!(direct_of_mine(1, &unheard));
        assert!(names.listed(&chief));
    }
}
