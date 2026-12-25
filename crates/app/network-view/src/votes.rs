//! Every vote that waits: the setting it would change, or that it stands by itself, and what the
//! program it is for says of it (README).
use abi::role;
use abi::version::Version;
use egress_contract as egress;
use futures::future::try_join_all;
use sha2::{Digest, Sha256};
use valset_contract::protocol::Upgrade;
use valset_contract::{Motion, Setting as Voted, Waiting};
use view::methods::{Description, ProgramDescribe};
use view::prelude::*;

use crate::setting::Setting;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vote {
    pub id: String,
    pub motion: Option<Motion>,
    pub voters: Vec<Vec<u8>>,
    pub said: Option<String>,
}

pub fn id(motion: &[u8]) -> String {
    abi::hex(&Sha256::digest(motion))
}

impl Vote {
    pub fn setting(&self) -> Option<Setting> {
        setting(self.motion.as_ref()?)
    }

    pub fn has_every_vote_of(&self, voices: &[Vec<u8>]) -> bool {
        voices.iter().all(|voice| self.voters.contains(voice))
    }

    pub fn has_a_vote_of(&self, voices: &[Vec<u8>]) -> bool {
        voices.iter().any(|voice| self.voters.contains(voice))
    }
}

pub fn vouches(motion: &Motion) -> Option<Upgrade> {
    match motion {
        Motion::UpgradeVouched(change) => Some(*change),
        Motion::Upgrade(change) => {
            (change.previous.version < Version::Running as u64).then_some(*change)
        }
        _ => None,
    }
}

fn setting(motion: &Motion) -> Option<Setting> {
    Some(match motion {
        Motion::Core(_)
        | Motion::CoreUpdate(_)
        | Motion::Upgrade(_)
        | Motion::UpgradeVouched(_)
        | Motion::Begin(_)
        | Motion::ImportProtocol(_) => Setting::Software,
        Motion::Door { .. } => Setting::Door,
        Motion::Queries { .. } => Setting::Reading,
        Motion::Setting(Voted::MemberCap { .. }) => Setting::MostMembers,
        Motion::Setting(Voted::BlockTime { .. }) => Setting::BlockTime,
        Motion::Setting(Voted::Limits(_)) => Setting::Limits,
        Motion::Setting(Voted::PreparationMemory { .. }) => Setting::Preparing,
        Motion::Role { role, op } => return of_a_role(role, op),
        Motion::Promote { .. }
        | Motion::Demote { .. }
        | Motion::Remove { .. }
        | Motion::Web { .. } => return None,
    })
}

fn of_a_role(role: &str, op: &[u8]) -> Option<Setting> {
    use programs_contract::Op as Programs;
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
                Release::Follow { .. } | Release::Unfollow { .. } | Release::Settings { .. }
            );
            follows.then_some(Setting::Following)
        }
        role::EGRESS => {
            let op = abi::decode::<egress::Op>(op).ok()?;
            let is_the_web =
                matches!(op, egress::Op::Servers { service, .. } if service == egress::HTTP);
            is_the_web.then_some(Setting::Web)
        }
        _ => None,
    }
}

fn in_words(said: &Description) -> String {
    let fields = said.fields.iter().map(|field| {
        let value = view::described::text(&field.value);
        format!("{} {value}", field.label)
    });
    let parts: Vec<String> = std::iter::once(said.title.clone()).chain(fields).collect();
    parts.join(" · ")
}

async fn described(host: &Host, roles: &abi::Roles, motion: Option<&Motion>) -> Option<String> {
    let Motion::Role { role, op } = motion? else {
        return None;
    };
    let program = roles.get(role)?.clone();
    let described = host.ask::<ProgramDescribe>((program, op.clone())).await;
    described.ok().flatten().as_ref().map(in_words)
}

pub async fn read(host: &Host, waiting: Vec<Waiting>) -> Result<Vec<Vote>, Error> {
    let motions: Vec<Option<Motion>> = waiting.iter().map(|vote| vote.motion.read()).collect();
    let is_for_a_role = |motion: &Option<Motion>| matches!(motion, Some(Motion::Role { .. }));
    let roles = match motions.iter().any(is_for_a_role) {
        true => host.query(programs_contract::ask::Roles).await?,
        false => abi::Roles::default(),
    };
    let votes = waiting.into_iter().zip(motions).map(|(waiting, motion)| {
        let roles = &roles;
        async move {
            Ok::<_, Error>(Vote {
                id: id(waiting.motion.bytes()),
                said: described(host, roles, motion.as_ref()).await,
                motion,
                voters: waiting.voters,
            })
        }
    });
    try_join_all(votes).await
}
