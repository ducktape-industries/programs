//! The switch for the updates of one network, where the app opened the link to it: the card a page shows in
//! its place (`switch-card`). What it offers is release's answer for that link.
use ::program::preview::LinkAction;
use abi::{NetworkId, role};
use crosspond_contract::offered::{Offered, Stands};
use crosspond_role::ask::Unlinked;
use release_contract::{FROM, Followed, Following, Op, ROLE, STABLE, ask};
use setting_view::ui;
use switch_card::{Switch, Turns, card, leads_nowhere, state, vote};
use validators_role::Motion;
use view::Div;
use view::design::Ladder;
use view::prelude::*;

use crate::UpdatesFrom;
use crate::following::{installer, linked, runs_for_anyone};

/// What is read of it. None of it where the link names a network that nothing here knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Updates {
    network: NetworkId,
    name: String,
    stands: Stands,
    /// Whether no computer here runs Egress for whoever asks, over which the two networks link.
    needs_egress: bool,
    comes: Comes,
    offers: Vec<LinkAction>,
}

/// What becomes of its new versions while it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Comes {
    ByItself,
    ForApproval,
    Refused(String),
}

/// The path of the link to a switch, where `route` is one.
pub fn path_of(route: &str) -> Option<Vec<String>> {
    let path = ducklink::tail(route.trim_matches('/')).ok()?;
    let is_one = path.first().is_some_and(|kind| kind == FROM);
    is_one.then_some(path)
}

pub async fn read(
    host: Host,
    path: Vec<String>,
    reader: Option<u64>,
) -> Result<Option<Updates>, Error> {
    let host = &host;
    let Some(releaser) = releaser::here(host).await? else {
        return Ok(None);
    };
    let Some(offered) = path.get(1..).and_then(Offered::read) else {
        return Ok(None);
    };
    let network = offered.network;
    let followed = ask::Followed {
        network,
        channel: STABLE.to_owned(),
    };
    let offers = async {
        let Some(reader) = reader else {
            return Ok(Vec::new());
        };
        let path = path.clone();
        releaser.ask(host, ask::LinkActions { path, reader }).await
    };
    let (linked, unlinked, followed, offers, installer) = futures::try_join!(
        linked(host, network),
        host.query_where_offered(Unlinked { network }),
        releaser.ask(host, followed),
        offers,
        installer(host, &releaser.program),
    )?;
    let unlinked = unlinked.flatten().and_then(|unlinked| unlinked.read());
    let (called, why) = unlinked.map_or((None, None), |it| (Some(it.name), it.why));
    let Some(name) = linked.or(called) else {
        return Ok(None);
    };
    let may_install = installer.is_some_and(|installer| installer.may);
    let (stands, comes) = stands(followed, why, may_install);
    let needs_egress = match stands {
        Stands::Failed(_) => {
            let egress = host.seated(role::EGRESS).await?;
            !runs_for_anyone(host, egress.as_deref()).await?
        }
        _ => false,
    };
    Ok(Some(Updates {
        network,
        name,
        stands,
        needs_egress,
        comes,
        offers,
    }))
}

/// `why` is what the last try to link the two networks stopped at.
fn stands(followed: Option<Followed>, why: Option<String>, may_install: bool) -> (Stands, Comes) {
    let Some(Followed { auto, state, .. }) = followed else {
        return (Stands::Off, Comes::ByItself);
    };
    let comes = match auto & may_install {
        true => Comes::ByItself,
        false => Comes::ForApproval,
    };
    match (state, why) {
        (Some(Following::LinkClosed), _) => (Stands::Ended, comes),
        (Some(Following::Refused { why }), _) => (Stands::On, Comes::Refused(why)),
        (Some(Following::Asking | Following::Following), _) => (Stands::On, comes),
        (None, Some(why)) => (Stands::Failed(why), comes),
        (None, None) => (Stands::Connecting, comes),
    }
}

/// What a motion makes of it, by the part that decides it: the rest differs by who asked.
fn turns(motion: &Motion, network: NetworkId) -> Option<Turns> {
    let Motion::Role { role, op } = motion else {
        return None;
    };
    let op = abi::decode::<Op>(op).ok().filter(|_| role == ROLE)?;
    let (turns, of, channel) = match op {
        Op::FollowNetwork {
            network, channel, ..
        } => (Turns::On, network, channel),
        Op::UnfollowNetwork { network, channel } => (Turns::Off, network, channel),
        _ => return None,
    };
    ((of, channel.as_str()) == (network, STABLE)).then_some(turns)
}

pub fn drawn(
    view: &UpdatesFrom,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<UpdatesFrom>,
) -> Div {
    let on = match ui::on(view, ladder, theme, cx) {
        Ok(on) => on,
        Err(waits) => return waits,
    };
    let updates = match ui::read(&view.updates, UpdatesFrom::reads_updates, ladder, theme, cx) {
        Ok(Some(updates)) => updates,
        Ok(None) => return leads_nowhere(on),
        Err(waits) => return waits,
    };
    let network = updates.name.as_str();
    let state = match updates.needs_egress {
        true => say!(not_linked_yet_no_egress).to_owned(),
        false => state(&updates.stands, network),
    };
    let means = match (&updates.stands, &updates.comes) {
        (Stands::Off | Stands::Ended, _) => Some(say!(turned_on_they_install, network)),
        (Stands::On, Comes::ByItself) => Some(say!(they_install_by_themselves).to_owned()),
        (Stands::On, Comes::ForApproval) => Some(say!(each_waits_in_software).to_owned()),
        (Stands::On, Comes::Refused(why)) => Some(say!(it_does_not_send_its, why)),
        (Stands::Connecting | Stands::Failed(_), _) => None,
    };
    let switch = Switch {
        title: say!(updates_from_network, network),
        state,
        means,
        offers: &updates.offers,
        vote: vote(on, |motion| turns(motion, updates.network)),
        opens: None,
    };
    card(on, switch, cx)
}
