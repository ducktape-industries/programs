//! The switch for the channel that people of both networks share, where the app opened the link to it: the
//! card a page shows in its place (`switch-card`). What it offers is crosspond's answer for that link.
use ::program::preview::LinkAction;
use chat_contract::pond_channel_id;
use crosspond_contract::offered::{CHANNEL, MESSAGES, Offered, Stands};
use crosspond_contract::{Decision, NetworkId, Op, ask};
use identity_role::AccountNumber;
use setting_view::ui;
use store::PageRequest;
use store::labels::LinkPreviews;
use switch_card::{Switch, Turns, card, leads_nowhere, state, vote};
use validators_role::Motion;
use view::Div;
use view::design::Ladder;
use view::prelude::*;

use crate::Links;
use crate::reads::is_seated;

/// What is read of it. None of it where the link names a network that crosspond has no label for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Chat {
    network: NetworkId,
    name: String,
    stands: Stands,
    /// The channel, once chat opened it.
    channel: Option<String>,
    offers: Vec<LinkAction>,
}

/// The path of the link to a switch, where `route` is one.
fn path_of(route: &str) -> Option<Vec<String>> {
    let path = ducklink::tail(route.trim_matches('/')).ok()?;
    let is_one = path.first().is_some_and(|kind| kind == CHANNEL);
    is_one.then_some(path)
}

pub(crate) fn is_one(route: &str) -> bool {
    path_of(route).is_some()
}

pub(crate) async fn read(
    host: Host,
    route: String,
    reader: Option<AccountNumber>,
) -> Result<Option<Chat>, Error> {
    let host = &host;
    let path = path_of(&route).unwrap_or_default();
    let Some(offered) = path.get(1..).and_then(Offered::read) else {
        return Ok(None);
    };
    let network = offered.network;
    let label = ask::LinkPreviews(LinkPreviews {
        paths: vec![path.clone()],
        page: PageRequest::first(1),
    });
    let offers = async {
        match reader {
            Some(reader) => host.query(ask::LinkActions { path, reader }).await,
            None => Ok(Vec::new()),
        }
    };
    let role = MESSAGES.to_owned();
    let (label, role, tie, reaching, unlinked, connection, offers) = futures::try_join!(
        host.query(label),
        host.query(ask::RoleFrom { network, role }),
        host.query(ask::LinkedWith { network }),
        host.query(ask::Reaching { network }),
        host.query(ask::Unlinked { network }),
        host.query(ask::Connection { network }),
        offers,
    )?;
    if label.items.iter().all(|(_, label)| label.is_none()) {
        return Ok(None);
    }
    let unlinked = unlinked.and_then(|unlinked| unlinked.read());
    // Crosspond labels the switch of a network it has a link to or was offered, and only the second is unlinked.
    let is_linked = unlinked.is_none();
    let linked = || connection.map(|connection| crate::ui::named(&connection));
    let Some(name) = unlinked.map(|unlinked| unlinked.name).or_else(linked) else {
        return Ok(None);
    };
    let channel = match role.open.map(pond_channel_id) {
        Some(channel) => opened(host, channel).await?,
        None => None,
    };
    Ok(Some(Chat {
        network,
        name,
        stands: Stands::of(&role, (is_linked, tie.as_ref()), reaching.as_ref()),
        channel,
        offers,
    }))
}

async fn opened(host: &Host, channel: String) -> Result<Option<String>, Error> {
    use chat_contract::{PROGRAM, ask};
    if !is_seated(host, MESSAGES, PROGRAM).await? {
        return Ok(None);
    }
    let asked = ask::Channel {
        channel_id: channel.clone(),
    };
    let stands = host.query_where_known(asked).await?.flatten();
    Ok(stands.map(|_| channel))
}

/// What a motion makes of it, by the part that decides it.
fn turns(motion: &Motion, network: NetworkId) -> Option<Turns> {
    let Motion::Role { role, op } = motion else {
        return None;
    };
    let op = abi::decode::<Op>(op).ok();
    let op = op.filter(|_| role == crosspond_contract::PROGRAM)?;
    let Op::Decide {
        network: of,
        decision,
    } = op
    else {
        return None;
    };
    let (turns, role) = match decision {
        Decision::Take { role, .. } => (Turns::On, role),
        Decision::StopTaking { role } => (Turns::Off, role),
        Decision::Part => return None,
    };
    ((of, role.as_str()) == (network, MESSAGES)).then_some(turns)
}

fn drawn(view: &Links, ladder: &Ladder, theme: &Theme, cx: &mut Context<Links>) -> Div {
    let on = match ui::on(view, ladder, theme, cx) {
        Ok(on) => on,
        Err(waits) => return waits,
    };
    let chat = match ui::read(&view.chat, Links::reads_chat, ladder, theme, cx) {
        Ok(Some(chat)) => chat,
        Ok(None) => return leads_nowhere(on),
        Err(waits) => return waits,
    };
    let network = chat.name.as_str();
    let means = match chat.stands {
        Stands::Off | Stands::Ended => Some(say!(turned_on_both_share_a_channel)),
        Stands::On => Some(say!(everyone_in_both_reads_it)),
        Stands::Connecting | Stands::Failed(_) => None,
    };
    let channel = chat.channel.as_ref().filter(|_| chat.stands == Stands::On);
    let channel = channel
        .and_then(|channel| ducklink::mint(&on.setting.chain, chat_contract::PROGRAM, &[channel]));
    let switch = Switch {
        title: say!(chat_with_network, network),
        state: state(&chat.stands, network),
        means: means.map(str::to_owned),
        offers: &chat.offers,
        vote: vote(on, |motion| turns(motion, chat.network)),
        opens: channel.map(|link| (say!(open_the_channel), link)),
    };
    card(on, switch, cx)
}

pub(crate) fn render(
    view: &Links,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> AnyElement {
    let sections = vec![drawn(view, ladder, theme, cx)];
    ui::screen(view, say!(crosspond), sections, ladder, theme, cx)
}
