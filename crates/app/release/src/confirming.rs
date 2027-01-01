//! What a card says of an op of this program before it goes (the `confirming` trait): whose new versions
//! come here from then on, by that network's name, and whether they wait for a yes.
use ::program::{AccountNumber, Error, QueryCtx, code};
use confirming_trait::{Confirming, Fact, Said, Sending, Words, in_each};
use crosspond_role::ask::Unlinked;
use identity_role::CallsAccount as _;

use crate::program::Release;
use crate::sentences::PACK;
use crate::{LinkId, NetworkId, Op, Ring, STABLE};

impl Confirming for Release {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        Ok(match op {
            Op::FollowNetwork {
                network,
                channel,
                auto,
                ring,
            } => comes(ctx, &called(ctx, network)?, &channel, auto, ring)?,
            Op::Follow {
                link,
                channel,
                auto,
                ring,
            }
            | Op::Settings {
                link,
                channel,
                auto,
                ring,
            } => comes(ctx, &called_over(ctx, link)?, &channel, auto, ring)?,
            Op::SettingsEdit {
                link,
                channel,
                auto: Some(auto),
                ring,
            } => {
                let ring = match ring {
                    Some(Ring::Account(account)) => Some(account),
                    Some(Ring::Nobody) | None => None,
                };
                comes(ctx, &called_over(ctx, link)?, &channel, auto, ring)?
            }
            Op::UnfollowNetwork { network, channel } => {
                comes_no_more(&called(ctx, network)?, &channel)
            }
            Op::Unfollow { link, channel } => comes_no_more(&called_over(ctx, link)?, &channel),
            _ => Vec::new(),
        })
    }
}

fn comes(
    ctx: &QueryCtx,
    network: &str,
    channel: &str,
    auto: bool,
    ring: Option<AccountNumber>,
) -> Result<Vec<Said>, Error> {
    let hears = ring.map(|account| ctx.called_apart(account)).transpose()?;
    Ok(in_each(&PACK, || {
        let words = match auto {
            true => Words::of(say!(new_versions_go_in_by_themselves, network)),
            false => Words::of(say!(new_versions_come_from_network, network))
                .follows(say!(each_goes_in_once_approved)),
        };
        let hears = hears.as_ref();
        words
            .facts(beside_stable(channel))
            .facts(hears.map(|who| Fact::new(say!(hears_when_one_needs_a_person), who)))
    }))
}

fn comes_no_more(network: &str, channel: &str) -> Vec<Said> {
    in_each(&PACK, || {
        Words::of(say!(network_sends_no_more_versions, network))
            .follows(say!(apps_stay_as_they_are))
            .facts(beside_stable(channel))
    })
}

/// The channel, where it is another than the one everybody is meant to follow.
fn beside_stable(channel: &str) -> Option<Fact> {
    (channel != STABLE).then(|| Fact::new(say!(channel), channel))
}

pub(crate) fn called_over(ctx: &QueryCtx, link: LinkId) -> Result<String, Error> {
    if let Some(called) = crosspond_trait::called(ctx, link)? {
        return Ok(called);
    }
    let row = crosspond_trait::link(ctx, link)?;
    Ok(row.map_or_else(|| link.to_string(), |row| row.name))
}

/// What a network goes by here. One that no link is open to is called as the founding's offer calls it, where
/// crosspond keeps one: the role leaves that to it.
fn called(ctx: &QueryCtx, network: NetworkId) -> Result<String, Error> {
    if let Some(link) = crosspond_trait::links_to(ctx, network)?.pop() {
        return called_over(ctx, link);
    }
    let offered = match ctx.ask_role(Unlinked { network }) {
        Err(refused) if refused.code == code::UNSUPPORTED => None,
        offered => offered?.and_then(|offered| offered.read()),
    };
    let id = || design::short_hex(&abi::hex(&network));
    Ok(offered.map_or_else(id, |offered| offered.name))
}
