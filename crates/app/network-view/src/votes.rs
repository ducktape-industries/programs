//! Every open vote as what it carries out: each part, the setting it changes, and what can be said of
//! it only by asking the network whose computer it names, which network it follows, or what the
//! program it is for calls it (README).
use abi::role;
use abi::version::Version;
use egress_contract as egress;
use futures::future::try_join_all;
use halo_contract::Op as Halo;
use programs_contract::{Does, Doing, Op as Programs};
use valset_contract::protocol::Upgrade;
use valset_contract::{Motion, Part, Setting as Voted};
use view::methods::ProgramDescribe;
use view::prelude::*;
use vote_view::{open, who};

use crate::setting::Setting;
use crate::{following, link, words};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vote {
    pub open: open::Vote,
    pub parts: Vec<Carried>,
}

/// One motion a vote carries out. `said` is empty where its words need nothing of the network but
/// what this page shows anyway (`words::lines`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried {
    pub motion: Motion,
    pub said: Vec<Line>,
}

/// One thing a vote does, as a line of its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub what: What,
    pub title: String,
    pub detail: String,
}

/// What a line is about, by which a vote of many is named (`words::title`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Nodes,
    WebApp,
    Version(String),
    Added(String),
    Setting,
    Other,
}

impl Line {
    pub fn of(what: What, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            what,
            title: title.into(),
            detail: detail.into(),
        }
    }
}

impl Vote {
    pub fn is_for(&self, setting: Setting) -> bool {
        let mut parts = self.parts.iter();
        parts.any(|part| setting_of(&part.motion) == Some(setting))
    }

    /// The block the rules it brings begin at, where it names one.
    pub fn begins_at(&self) -> Option<u64> {
        self.parts.iter().find_map(|part| match &part.motion {
            Motion::Upgrade(change) | Motion::UpgradeVouched(change) => Some(change.next.from),
            _ => None,
        })
    }

    /// The rules a vote begins where it speaks for what the voter's own computer runs, so that
    /// nobody can answer it from a request.
    pub fn vouches(&self) -> Option<Upgrade> {
        self.parts.iter().find_map(|part| match &part.motion {
            Motion::UpgradeVouched(change) => Some(*change),
            Motion::Upgrade(change) => {
                (change.previous.version < Version::Running as u64).then_some(*change)
            }
            _ => None,
        })
    }
}

/// A part that stands by itself: the op a role's program is sent.
pub fn of_a_role(role: &str, op: Vec<u8>) -> Part {
    Part::Role {
        role: role.to_owned(),
        op,
        with: Vec::new(),
    }
}

fn setting_of(motion: &Motion) -> Option<Setting> {
    Some(match motion {
        Motion::Door { .. } => Setting::Door,
        Motion::Queries { .. } => Setting::Reading,
        Motion::Setting(Voted::MemberCap { .. }) => Setting::MostMembers,
        Motion::Setting(Voted::BlockTime { .. }) => Setting::BlockTime,
        Motion::Setting(Voted::Limits(_)) => Setting::Limits,
        Motion::Setting(Voted::PreparationMemory { .. }) => Setting::Preparing,
        Motion::Role { role, op } => return set_by(role, op),
        Motion::Core(_)
        | Motion::CoreUpdate(_)
        | Motion::Upgrade(_)
        | Motion::UpgradeVouched(_)
        | Motion::Begin(_)
        | Motion::ImportProtocol(_)
        | Motion::Promote { .. }
        | Motion::Demote { .. }
        | Motion::Remove { .. }
        | Motion::Web { .. }
        | Motion::WebUpdate(_)
        | Motion::Together(_) => return None,
    })
}

fn set_by(role: &str, op: &[u8]) -> Option<Setting> {
    use release_contract::Op as Release;
    match role {
        role::PROGRAMS => {
            let op = abi::decode::<Programs>(op).ok()?;
            matches!(op, Programs::LetUpdate { .. }).then_some(Setting::Following)
        }
        release_contract::ROLE => {
            let op = abi::decode::<Release>(op).ok()?;
            let follows = matches!(
                op,
                Release::Follow { .. }
                    | Release::Unfollow { .. }
                    | Release::Settings { .. }
                    | Release::SettingsEdit { .. }
            );
            follows.then_some(Setting::Following)
        }
        role::EGRESS => turns_the_web(op).map(|_| Setting::Web),
        role::HALO => match abi::decode(op).ok()? {
            Halo::OpenByLink { .. } => Some(Setting::Link),
            _ => None,
        },
        _ => None,
    }
}

/// Whether an op of egress turns the public web on or off, none where it does neither.
fn turns_the_web(op: &[u8]) -> Option<bool> {
    let op = abi::decode::<egress::Op>(op).ok()?;
    match op {
        egress::Op::Servers { service, servers } if service == egress::HTTP => {
            Some(servers != egress::Servers::Nobody)
        }
        _ => None,
    }
}

/// A change of a program, with a line more for the roles it fills from then on, since a role is the network's to give.
pub fn changed(doing: Doing<'_>) -> Vec<Line> {
    let name = design::program_name(doing.program).to_owned();
    let code = doing.code;
    let code = code.map(|code| design::short_hex(&abi::hex(code.digest())));
    let code = code.map(|code| say!(code_code, code)).unwrap_or_default();
    let (what, title) = match doing.does {
        Does::Adds => (What::Added(name.clone()), say!(name_is_added, name)),
        Does::Updates => (What::Version(name.clone()), say!(new_version_of_name, name)),
        Does::Removes => (What::Other, say!(name_is_removed, name)),
        Does::RenamesTo(to) => {
            let to = design::program_name(to);
            (What::Other, say!(name_is_renamed_to_to, name, to))
        }
        Does::Hooks => (What::Other, say!(name_is_told_of_every, name)),
        Does::Unhooks => (What::Other, say!(name_is_no_longer_told, name)),
    };
    let fills = doing.fills.map(|roles| match roles {
        [] => say!(name_fills_no_role, name),
        [role] => say!(name_fills_role_role, name, role),
        roles => say!(name_fills_roles_roles, name, roles = words::joined(roles)),
    });
    let fills = fills.map(|fills| Line::of(What::Other, fills, ""));
    std::iter::once(Line::of(what, title, code))
        .chain(fills)
        .collect()
}

async fn by_programs(host: &Host, op: &Programs) -> Vec<Line> {
    match op {
        Programs::Cancel { program, .. } => {
            let name = design::program_name(program);
            let title = say!(change_of_name_that_waits, name);
            vec![Line::of(What::Other, title, say!(it_keeps_what_it_runs))]
        }
        Programs::LetUpdate { account, may } => {
            let name = who::name(host, *account).await;
            let name = name.unwrap_or_else(|_| say!(account_account, account));
            let title = match may {
                true => say!(name_may_install_new_versions, name),
                false => say!(name_may_no_longer_install, name),
            };
            vec![Line::of(What::Other, title, "")]
        }
        op => op.doings().into_iter().flat_map(changed).collect(),
    }
}

/// An op in the words of the program that takes it, by the code it runs.
async fn as_it_says(host: &Host, roles: &abi::Roles, role: &str, op: &[u8]) -> Line {
    let program = roles.get(role).cloned();
    let described = match program {
        Some(program) => host.ask::<ProgramDescribe>((program, op.to_vec())).await,
        None => Ok(None),
    };
    let Some(said) = described.ok().flatten() else {
        let title = say!(change_of_what_role_does, role);
        return Line::of(What::Other, title, say!(this_page_cannot_say_what));
    };
    let fields = said.fields.iter().map(|field| {
        let value = view::described::text(&field.value);
        format!("{} {value}", field.label)
    });
    let fields: Vec<String> = fields.collect();
    Line::of(What::Other, said.title.clone(), fields.join(" · "))
}

async fn by_a_role(host: &Host, roles: &abi::Roles, role: &str, op: &[u8]) -> Vec<Line> {
    let own = match role {
        role::PROGRAMS => match abi::decode::<Programs>(op) {
            Ok(op) => by_programs(host, &op).await,
            Err(_) => Vec::new(),
        },
        release_contract::ROLE => {
            let said = following::said(host, op).await;
            let line = said.map(|said| Line::of(What::Setting, said, ""));
            line.into_iter().collect()
        }
        role::EGRESS => {
            let turned = turns_the_web(op).map(|is_on| match is_on {
                true => say!(web_access_on),
                false => say!(web_access_off),
            });
            let line = turned.map(|turned| Line::of(What::Setting, turned, ""));
            line.into_iter().collect()
        }
        role::HALO => match abi::decode::<Halo>(op) {
            Ok(Halo::OpenByLink { through }) => vec![link::said(host, &through).await],
            Ok(op) => {
                let allows = halo_contract::allows(&op);
                let line = allows.map(|allows| Line::of(What::Other, allows, ""));
                line.into_iter().collect()
            }
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    };
    match own.is_empty() {
        true => vec![as_it_says(host, roles, role, op).await],
        false => own,
    }
}

async fn said(host: &Host, roles: &abi::Roles, motion: &Motion) -> Result<Vec<Line>, Error> {
    let other = |title: String, detail: &str| Ok(vec![Line::of(What::Other, title, detail)]);
    match motion {
        Motion::Promote { key } => {
            let who = who::read(host, key).await?.in_full();
            other(
                say!(who_becomes_validator, who),
                say!(it_then_votes_with_others),
            )
        }
        Motion::Demote { key } => {
            let who = who::read(host, key).await?.in_full();
            other(
                say!(who_stops_being_validator, who),
                say!(it_stays_in_network_as),
            )
        }
        Motion::Remove { key } => {
            let who = who::read(host, key).await?.in_full();
            other(say!(who_is_removed_from_network, who), "")
        }
        Motion::Role { role, op } => Ok(by_a_role(host, roles, role, op).await),
        _ => Ok(Vec::new()),
    }
}

/// Which program fills each role, asked only where one of the votes sends a role an op.
pub async fn roles(
    host: &Host,
    votes: impl Iterator<Item = &open::Vote>,
) -> Result<abi::Roles, Error> {
    let mut motions = votes.flat_map(open::Vote::motions);
    match motions.any(|motion| matches!(motion, Motion::Role { .. })) {
        true => {
            (host.query(programs_contract::ask::Filled).await).map(programs_contract::every_role)
        }
        false => Ok(abi::Roles::default()),
    }
}

pub async fn carried(host: &Host, roles: &abi::Roles, vote: open::Vote) -> Result<Vote, Error> {
    let parts = vote.motions().into_iter().map(|motion| async move {
        let said = said(host, roles, &motion).await?;
        Ok::<_, Error>(Carried { motion, said })
    });
    let parts = try_join_all(parts).await?;
    Ok(Vote { parts, open: vote })
}

/// How many votes pass one, and every vote that is open.
pub async fn read(host: &Host, reader: Option<u64>) -> Result<(u64, Vec<Vote>), Error> {
    let stands = open::read(host, reader).await?;
    let roles = roles(host, stands.votes.iter()).await?;
    let votes = stands.votes.into_iter();
    let votes = votes.map(|vote| carried(host, &roles, vote));
    Ok((stands.needed, try_join_all(votes).await?))
}
