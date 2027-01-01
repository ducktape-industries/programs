//! What the screen reads: how this network stands toward every other, one network it shows, and what the
//! apps here give that one. An app is asked in its own words, and only where it is the program that runs,
//! so a network without it, or with an older one, shows the rest.
use chat_contract::pond_channel_id;
use crosspond_contract::{Connection, Holder, LinkId, NetworkId, Position, Usable, ask};
use ducklink::{Lets, NetworkLink};
use forge_sync_contract::{Mirror, Shared, Sharing};
use identity_role::{AccountNumber, Nature, Reference};
use view::host::Page;
use view::prelude::*;
use view::renamed::Names;

use crate::words;

/// The role each app fills: what a network is let use is said of these.
pub(crate) const MESSAGES: &str = crosspond_contract::offered::MESSAGES;
pub(crate) const REPOSITORIES: &str = "crosspond/forge-sync";
const FORGE: &str = "forge";

/// Who says yes or no for this network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Decides {
    Reader,
    /// No person holds its links, so a change is put to the validators' vote.
    Vote,
    Others(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Known {
    pub(crate) home: NetworkId,
    pub(crate) position: Position,
    /// The link another network connects by; none while no computer here carries its connections.
    pub(crate) address: Option<String>,
    usable: Vec<Usable>,
    pub(crate) decides: Decides,
    /// The program that keeps what people are asked to approve.
    pub(crate) approvals: Option<String>,
}

impl Known {
    /// Every app here that another network can use, those taken from every network among them.
    pub(crate) fn every_app(&self) -> &[Usable] {
        &self.usable
    }

    /// The apps somebody says yes or no to.
    pub(crate) fn apps(&self) -> impl Iterator<Item = &Usable> {
        self.usable.iter().filter(|app| !app.from_all)
    }
}

pub(crate) async fn known(host: Host, reader: Option<AccountNumber>) -> Result<Known, Error> {
    let (home, position, address, mut usable, holder, approvals) = futures::try_join!(
        host.query(ask::Home),
        host.query(ask::Position),
        host.query(ask::Address),
        host.query(ask::Usable),
        host.query(ask::Holder),
        host.seated(approvals_trait::NAME),
    )?;
    usable.sort_by(|one, other| {
        let place = |app: &Usable| (words::order(&app.role), app.title.clone());
        place(one).cmp(&place(other))
    });
    Ok(Known {
        home,
        position,
        address,
        usable,
        decides: decides(&host, holder, reader).await?,
        approvals,
    })
}

async fn decides(
    host: &Host,
    holder: Holder,
    reader: Option<AccountNumber>,
) -> Result<Decides, Error> {
    let holders = match holder {
        Holder::Vote => return Ok(Decides::Vote),
        Holder::Account(account) => vec![account],
        Holder::Accounts(accounts) => accounts,
    };
    if reader.is_some_and(|reader| holders.contains(&reader)) {
        return Ok(Decides::Reader);
    }
    let are = holders.into_iter().map(Reference::Account).collect();
    let known = host.query(identity_role::ask::Who { are }).await?;
    let known = known.into_iter().flatten().filter_map(|known| known.read());
    let people = known.filter(|known| known.nature() == Some(Nature::Person) && !known.revoked());
    let names: Vec<String> = people.map(|known| known.called()).collect();
    Ok(match names.is_empty() {
        true => Decides::Vote,
        false => Decides::Others(names),
    })
}

fn after(cursor: Option<Vec<u8>>) -> Option<NetworkId> {
    cursor.and_then(|cursor| cursor.try_into().ok())
}

pub(crate) async fn connections(
    host: Host,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Connection>, Error> {
    let every = ask::Connections {
        after: after(cursor),
        limit: None,
    };
    let (connections, next) = host.query(every).await?;
    Ok((connections, next.map(|network| network.to_vec())))
}

pub(crate) async fn kept_out(
    host: Host,
    cursor: Option<Vec<u8>>,
) -> Result<Page<(NetworkId, String)>, Error> {
    let every = ask::KeptOut {
        after: after(cursor),
        limit: None,
    };
    let (networks, next) = host.query(every).await?;
    Ok((networks, next.map(|network| network.to_vec())))
}

/// Every network that waits for an answer here. crosspond lets so many wait and no more.
pub(crate) async fn asking(host: Host) -> Result<Vec<Connection>, Error> {
    let mut asking = Vec::new();
    let mut after = None;
    loop {
        let (mut page, next) = host.query(ask::Asking { after, limit: None }).await?;
        asking.append(&mut page);
        if next.is_none() {
            return Ok(asking);
        }
        after = next;
    }
}

/// How this network stands toward one other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stands {
    Between(Box<Connection>),
    /// By what it called itself as it was kept out.
    KeptOut(String),
    Nothing,
}

fn before(network: NetworkId) -> Option<NetworkId> {
    let mut before = network;
    for byte in before.iter_mut().rev() {
        let borrows = *byte == 0;
        *byte = byte.wrapping_sub(1);
        if !borrows {
            return Some(before);
        }
    }
    None
}

pub(crate) async fn stands(host: Host, network: NetworkId) -> Result<Stands, Error> {
    if let Some(connection) = host.query(ask::Connection { network }).await? {
        return Ok(Stands::Between(connection));
    }
    let next = ask::KeptOut {
        after: before(network),
        limit: Some(1),
    };
    let (kept_out, _) = host.query(next).await?;
    let kept_out = kept_out.into_iter().find(|(kept, _)| *kept == network);
    Ok(kept_out.map_or(Stands::Nothing, |(_, name)| Stands::KeptOut(name)))
}

/// What waits to be carried to a network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) count: usize,
    pub(crate) goes_on: bool,
}

/// What the apps here have between this network and one other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Uses {
    /// None where no app here copies repositories, or an older one gives all of them.
    pub(crate) sharing: Option<Sharing>,
    /// Whether a computer here sends what is shared.
    pub(crate) sends: bool,
    pub(crate) mirrors: Vec<Mirror>,
    pub(crate) writes_directly: Option<bool>,
    /// The room both share, once it is open.
    pub(crate) room: Option<String>,
    pub(crate) waiting: Waiting,
}

impl Uses {
    pub(crate) fn shares_nothing(&self) -> bool {
        let repos = self.sharing.as_ref().map(|sharing| &sharing.repos);
        matches!(repos, Some(Shared::These(repos)) if repos.is_empty())
    }
}

pub(crate) async fn uses(
    host: Host,
    network: NetworkId,
    link: Option<LinkId>,
) -> Result<Uses, Error> {
    let ((sharing, mirrors), sends, (writes_directly, room), waiting) = futures::try_join!(
        copies(&host, network, link),
        sends(&host),
        messages(&host, network, link),
        waiting(&host, link),
    )?;
    Ok(Uses {
        sharing,
        sends,
        mirrors,
        writes_directly,
        room,
        waiting,
    })
}

/// Whether `program` is what fills `role`, under whatever name it runs here.
pub(crate) async fn is_seated(
    host: &Host,
    role: &'static str,
    program: &str,
) -> Result<bool, Error> {
    match host.seated(role).await? {
        Some(seated) => Names::default().same(host, &seated, program).await,
        None => Ok(false),
    }
}

async fn copies(
    host: &Host,
    network: NetworkId,
    link: Option<LinkId>,
) -> Result<(Option<Sharing>, Vec<Mirror>), Error> {
    use forge_sync_contract::{PROGRAM, ask};
    if !is_seated(host, REPOSITORIES, PROGRAM).await? {
        return Ok((None, Vec::new()));
    }
    let sharing = host.query_where_known(ask::Sharing { network }).await?;
    let Some(link) = link else {
        return Ok((sharing, Vec::new()));
    };
    let every = host.query_all_where_known(|page| ask::Mirrors { page });
    let mut mirrors = every.await?.unwrap_or_default();
    mirrors.retain(|mirror| mirror.link == link);
    Ok((sharing, mirrors))
}

async fn sends(host: &Host) -> Result<bool, Error> {
    let on = halo_role::ask::Slots {
        program: forge_sync_contract::PROGRAM.to_owned(),
        node: None,
        taking: None,
        after: None,
        limit: Some(1),
    };
    let (on, _) = host.query(on).await?;
    Ok(!on.is_empty())
}

async fn messages(
    host: &Host,
    network: NetworkId,
    link: Option<LinkId>,
) -> Result<(Option<bool>, Option<String>), Error> {
    use chat_contract::{PROGRAM, ask};
    if !is_seated(host, MESSAGES, PROGRAM).await? {
        return Ok((None, None));
    }
    let writes = host.query_where_known(ask::WritesDirectly { network });
    let writes = writes.await?;
    let Some(channel_id) = link.map(pond_channel_id) else {
        return Ok((writes, None));
    };
    let room = ask::Channel {
        channel_id: channel_id.clone(),
    };
    let room = host.query_where_known(room).await?.flatten();
    Ok((writes, room.map(|_| channel_id)))
}

async fn waiting(host: &Host, link: Option<LinkId>) -> Result<Waiting, Error> {
    let Some(to) = link else {
        return Ok(Waiting::default());
    };
    let owed = ask::Outbound {
        to,
        after: 0,
        limit: None,
    };
    let (packets, next) = host.query(owed).await?;
    Ok(Waiting {
        count: packets.len(),
        goes_on: next.is_some(),
    })
}

/// The repositories of this network, by name.
pub(crate) async fn repos(host: Host) -> Result<Vec<String>, Error> {
    use forge_contract::{PROGRAM, ask};
    if !is_seated(&host, FORGE, PROGRAM).await? {
        return Ok(Vec::new());
    }
    let every = host.query_all_where_known(|page| ask::Repos { page });
    let mut names: Vec<String> = (every.await?.unwrap_or_default().into_iter())
        .map(|repo| repo.name)
        .collect();
    names.sort();
    Ok(names)
}

/// The network a pasted link leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Address {
    pub(crate) network: NetworkId,
    pub(crate) name: String,
}

/// Reads a pasted link, or says why nothing connects by it. An invite is told apart here, before it is
/// sent: an op is read by everyone, and whoever reads an invite can use it.
pub(crate) fn address(text: &str, home: NetworkId) -> Result<Address, Words> {
    use crate::sentences;
    let Ok(link) = NetworkLink::read(text.trim()) else {
        return Err(sentences::this_is_no_networks_link);
    };
    let Some(brings) = link.brings else {
        return Err(sentences::this_link_finds_nobody);
    };
    if brings.lets != Lets::OwnDevice {
        return Err(sentences::this_is_an_invite);
    }
    if brings.computers.is_empty() {
        return Err(sentences::this_link_finds_nobody);
    }
    if brings.genesis == home {
        return Err(sentences::this_is_our_own_link);
    }
    Ok(Address {
        network: brings.genesis,
        name: link.network.label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_network_right_before_another_is_one_less_by_its_id() {
        let mut one = [0; 32];
        assert_eq!(before(one), None);
        one[31] = 1;
        assert_eq!(before(one), Some([0; 32]));
        one[31] = 0;
        one[30] = 1;
        let mut under = [0; 32];
        under[31] = 0xff;
        assert_eq!(before(one), Some(under));
    }
}
