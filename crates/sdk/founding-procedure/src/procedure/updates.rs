//! The network the pack recommends: linked with, and what it publishes installed by itself, each by a
//! vote of the founder's own. A vote that passed once is cast no more, so a founding that goes on
//! after its founder turned one of them back leaves it as they left it. They stand where the founder let
//! nothing use the internet too, so what is wanted, and where it is, is known once something may.

use abi::role;
use crosspond_contract as crosspond;
use identity_contract as identity;
use programs_contract::Op::LetUpdate;
use release_contract as release;
use valset_contract::{self as valset, Motion, Outcome};

use super::call::{self, Batch};
use super::network::{self, Vote};
use super::pack::Recommended;
use crate::port::{Port, Refused};

pub async fn from(
    port: &impl Port,
    founder: u64,
    Recommended {
        network,
        name,
        origin,
    }: Recommended,
    batch: &mut Batch,
) -> Result<Vec<Vote>, Refused> {
    let reach = crosspond::Op::Reach {
        network,
        origin: origin.to_owned(),
    };
    let follow = release::Op::FollowNetwork {
        network,
        channel: release::STABLE.to_owned(),
        auto: true,
        ring: Some(founder),
    };
    let lets_it = LetUpdate {
        account: installer(port).await?,
        may: true,
    };
    let wanted = [
        (
            network::moved(role::CROSSPOND, &reach),
            say!(link_with, name),
        ),
        (
            network::moved(release::ROLE, &follow),
            say!(take_updates_from, name),
        ),
        (
            network::moved(role::PROGRAMS, &lets_it),
            say!(let_updates_install_themselves).to_owned(),
        ),
    ];
    let mut votes = Vec::new();
    for (motion, about) in wanted {
        if !passed_before(port, &motion).await? {
            votes.push(network::voted(batch, motion, about));
        }
    }
    Ok(votes)
}

async fn installer(port: &impl Port) -> Result<u64, Refused> {
    let of_program = identity::ask::OfProgram {
        program: release::PROGRAM.to_owned(),
    };
    let account = call::asked(port, network::IDENTITY, of_program).await?;
    account.ok_or_else(|| say!(no_account_for_releases).to_owned())
}

async fn passed_before(port: &impl Port, motion: &Motion) -> Result<bool, Refused> {
    let motion = motion.clone();
    let decided = call::asked(port, valset::PROGRAM, valset::ask::Decision { motion }).await?;
    Ok(decided.is_some_and(|decision| decision.outcome == Outcome::Applied))
}
