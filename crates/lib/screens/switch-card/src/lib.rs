//! The card of a switch for one thing two networks do together (README). What a press sends is what the
//! program that keeps the thing offers this reader (crosspond-contract's `offered`), as that wrote it.

#[macro_use(say)]
extern crate view as _;

use ::program::preview::{LinkAction, LinkOp};
use abi::NetworkId;
use crosspond_contract::offered::{GET_NEWER, Stands, TRY_AGAIN, TURN_OFF, TURN_ON};
use crosspond_role::ask::{To, Unlinked};
use crosspond_trait::LinkId;
use ducklink::on_chain;
use setting_view::ui::{On, quiet};
use setting_view::{Keeps, Setting, act};
use validators_role::{Motion, Op};
use view::design::{Kind, space};
use view::host::is_declined;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;
use view::{Div, FontWeight};
use vote_view::open::Vote;
use vote_view::ui::NEEDS_AN_ACCOUNT;
use vote_view::voters::named;

/// The path of the link to a switch of `kind`, where `route` is one. The app decoded the link, so a port
/// stands in the address as it is (`127.0.0.1:8080`), and nothing here decodes it again.
pub fn path_of(route: &str, kind: &str) -> Option<Vec<String>> {
    let path = route.trim_matches('/').split('/').map(str::to_owned);
    let path: Vec<String> = path.collect();
    (path.first()? == kind).then_some(path)
}

/// What a vote makes of the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turns {
    On,
    Off,
}

/// What is known here of the network a switch is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub name: String,
    /// What the last try to link the two networks stopped at, while no link to it is open.
    pub why: Option<String>,
}

/// None for a network that nothing here knows.
pub async fn known(host: &Host, network: NetworkId) -> Result<Option<Known>, Error> {
    let unlinked = host.query_where_offered(Unlinked { network });
    let (linked, unlinked) = futures::try_join!(linked(host, network), unlinked)?;
    let unlinked = unlinked.flatten().and_then(|unlinked| unlinked.read());
    let (called, why) = unlinked.map_or((None, None), |it| (Some(it.name), it.why));
    Ok(linked.or(called).map(|name| Known { name, why }))
}

/// The name of the link that leads to `network`, none where there is no such link.
async fn linked(host: &Host, network: NetworkId) -> Result<Option<String>, Error> {
    let to = To {
        network,
        after: None,
        limit: Some(1),
    };
    let to = host.query_where_offered(to).await?;
    match to.and_then(|(links, _)| links.first().copied()) {
        Some(link) => name(host, link).await.map(Some),
        None => Ok(None),
    }
}

/// What a link's network is called here.
pub async fn name(host: &Host, link: LinkId) -> Result<String, Error> {
    let linked = crosspond_trait::ask::Link { link, role: None };
    let called = host.query(linked).await?.and_then(|linked| linked.called);
    Ok(called.unwrap_or_else(|| say!(link_link, link)))
}

/// The switch as it is drawn, in the words of the reader's language.
pub struct Switch<'a> {
    pub title: String,
    /// How it stands: [`state`], or the view's own words for it.
    pub state: String,
    /// What it does while it is on, or what turning it on would.
    pub means: Option<String>,
    pub offers: &'a [LinkAction],
    /// The open vote that turns it.
    pub vote: Option<(Turns, &'a Vote)>,
    /// The way to what it turned on, by its label.
    pub opens: Option<(&'static str, String)>,
}

pub fn state(stands: &Stands, network: &str) -> String {
    match stands {
        Stands::Off => say!(it_is_off).to_owned(),
        Stands::Ended => say!(it_has_stopped, network),
        Stands::Connecting => say!(connecting_to_network, network),
        Stands::Failed(why) => say!(could_not_connect_to_network, network, why),
        Stands::On => say!(it_is_on).to_owned(),
    }
}

/// The open vote that turns the switch, as `reads` tells it by the part of the motion that decides it.
pub fn vote<'a>(on: On<'a>, reads: impl Fn(&Motion) -> Option<Turns>) -> Option<(Turns, &'a Vote)> {
    let mut votes = on.open.votes.iter();
    votes.find_map(|vote| {
        let motions = vote.motions();
        let turns = motions.iter().find_map(&reads)?;
        Some((turns, vote))
    })
}

/// What stands where a link names a network that the program knows nothing of.
pub fn leads_nowhere(on: On) -> Div {
    quiet(say!(this_leads_to_no_network), on)
}

pub fn card<V: Keeps>(on: On, switch: Switch, cx: &mut Context<V>) -> Div {
    let title = design::row_title(switch.title.clone(), on.ladder, on.theme);
    let title = title.font_weight(FontWeight::MEDIUM);
    let (means, verbs) = match switch.vote {
        Some((turns, vote)) => (Some(waits(on, turns, vote)), request(on, vote)),
        None => (switch.means.clone(), presses(on, &switch, cx)),
    };
    let says = [Some(switch.state.clone()), means, asked_first(on, &switch)];
    let says: Vec<String> = says.into_iter().flatten().collect();
    let says = div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.muted)
        .child(says.join(" "));
    let opens = switch.opens.map(|(label, link)| {
        let opens = design::open_button("switch-opens", label, link, on.ladder, on.theme);
        opens.kind(Kind::Outline).into_any_element()
    });
    let verbs = div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .children(opens)
        .children(verbs);
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(space::MD)
        .child(design::row_words(title).child(says))
        .child(verbs)
}

/// What the vote still takes: the reader's own approval, where that is asked for, before anybody else's.
fn waits(on: On, turns: Turns, vote: &Vote) -> String {
    let reader = on.setting.reader.account;
    let request = vote.request.as_ref();
    let people = request.map_or(&[][..], |request| request.waits_on.as_slice());
    let words = match turns {
        Turns::On if vote.waits_on(reader) => say!(turning_it_on_waits_for_you),
        Turns::On if people.is_empty() => say!(turning_it_on_waits),
        Turns::On => return say!(turning_it_on_waits_for, names = named(people, reader)),
        Turns::Off if vote.waits_on(reader) => say!(turning_it_off_waits_for_you),
        Turns::Off if people.is_empty() => say!(turning_it_off_waits),
        Turns::Off => return say!(turning_it_off_waits_for, names = named(people, reader)),
    };
    words.to_owned()
}

/// The way to where the reader approves the vote, or where it waits on somebody else to where it is shown.
fn request(on: On, vote: &Vote) -> Vec<AnyElement> {
    let answered_at = vote.answered_at.as_ref();
    let theirs = answered_at.filter(|_| vote.waits_on(on.setting.reader.account));
    let page = theirs.or(vote.page.as_ref());
    let link = page.and_then(|page| on_chain(&on.setting.chain, page));
    let opens = link.map(|link| {
        let opens = design::open_button(
            "switch-request",
            say!(see_the_request),
            link,
            on.ladder,
            on.theme,
        );
        opens.kind(Kind::Outline).into_any_element()
    });
    opens.into_iter().collect()
}

/// The vote an offer casts or asks for; none for what anybody sends at once.
fn voted(offer: &LinkAction) -> Option<Op> {
    let turns = matches!(offer.label.as_str(), TURN_ON | TURN_OFF);
    let sent = offer.sends.first().filter(|_| turns)?;
    abi::decode(&sent.op).ok()
}

/// Whose approval a press asks for where the reader's own vote is not all it takes, or why it offers a
/// reader without an account nothing.
fn asked_first(on: On, switch: &Switch) -> Option<String> {
    if on.setting.reader.account.is_none() {
        return Some(NEEDS_AN_ACCOUNT.said().to_owned());
    }
    let mut offers = switch.offers.iter().filter_map(voted);
    let asks = offers.any(|op| matches!(op, Op::Propose { .. }));
    (asks & switch.vote.is_none()).then(|| {
        let asked = on.voters.are_asked(on.setting.reader.account);
        format!("{} {asked}", say!(it_changes_once_approved))
    })
}

fn presses<V: Keeps>(on: On, switch: &Switch, cx: &mut Context<V>) -> Vec<AnyElement> {
    let presses = switch.offers.iter().enumerate();
    let presses = presses.map(|(at, offer)| press(on, &switch.title, (at, offer), cx));
    presses.collect()
}

fn press<V: Keeps>(
    on: On,
    title: &str,
    (at, offer): (usize, &LinkAction),
    cx: &mut Context<V>,
) -> AnyElement {
    let (label, kind) = match offer.label.as_str() {
        TURN_ON => (say!(turn_on), Kind::Primary),
        TURN_OFF => (say!(turn_off), Kind::Outline),
        TRY_AGAIN => (say!(try_again), Kind::Primary),
        GET_NEWER => (say!(get_whats_new), Kind::Outline),
        theirs => (theirs, Kind::Outline),
    };
    let id = format!("switch-press-{at}");
    let is_on_its_way = on.setting.is_busy_with(&id);
    let pressed = {
        let (id, title, offer) = (id.clone(), title.to_owned(), offer.clone());
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
            let done = comes(view.setting(), &title, &offer);
            let sent = sent(cx.host(), offer.clone());
            act(view, id.clone(), done, sent, cx);
        })
    };
    design::button(id, label.to_owned(), on.ladder, on.theme, pressed)
        .kind(kind)
        .named(format!("{label}, {title}"))
        .enabled(!on.setting.is_busy())
        .busy(is_on_its_way)
        .into_any_element()
}

/// What a screen reader hears once the press is through: what its own vote does, or that others are asked.
fn comes(setting: &Setting, title: &str, offer: &LinkAction) -> String {
    match (offer.label.as_str(), voted(offer)) {
        (TRY_AGAIN, _) => say!(trying_again, title),
        (GET_NEWER, _) => say!(getting_whats_new, title),
        (TURN_ON, Some(Op::Vote(_))) => say!(turning_it_on, title),
        (TURN_OFF, Some(Op::Vote(_))) => say!(turning_it_off, title),
        _ => setting.asked_for(title),
    }
}

/// Sends what a press offers, and answers why it was not kept, or a refusal where the reader declined it.
async fn sent(host: Host, offer: LinkAction) -> Result<Vec<String>, Error> {
    let vote = voted(&offer).filter(|op| matches!(op, Op::Vote(_)));
    let mut whys = Vec::new();
    for LinkOp { program, op } in offer.sends {
        let call = Call {
            target: program.clone(),
            body: op,
        };
        let answer = match host.ask::<NamedSubmit>(call).await {
            Err(refusal) if is_declined(&refusal) => return Err(refusal),
            answer => answer,
        };
        let why = match vote.clone() {
            Some(vote) => {
                let undone = vote_view::submitted(&host, vote, answer).await.err();
                undone.map(|undone| undone.why)
            }
            None => design::ended(&host.ended(&program, answer).await),
        };
        whys.extend(why);
    }
    Ok(whys)
}

view::sentences!();
