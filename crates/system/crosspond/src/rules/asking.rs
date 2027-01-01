//! The networks that wait for this one's people, and how those are asked. A network somebody here named
//! is asked about at once. The rest stand in one line, and only the first of it is before anyone, so no
//! number of strangers rings a phone more than one at a time. What is asked is answered by any change of
//! what the network may use here, whoever makes it, and a later answer to it decides nothing.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use awaits_role::CallBrought;
use scheduler_role::run_apart;

use super::holders::{self, Question, quoted};
use super::{allowing, carriage, deciding, joined_by, steward};
use crate::admit::MOST_WAITING;
use crate::queries::{newest_confirmed, usable_role};
use crate::state::{
    CALLED_HERE, HOLDER, KNOCKS, Knock, LINE, NEXT_REQUEST, REFUSED, REQUESTS, Request, THEIRS,
};
use crate::{Allows, Answer, Holder, LinkId, NetworkId, Op, Position};

/// What a network asks to use here that nobody has answered, of the roles a program fills here. One that
/// waits to join asks for all its join names. A connected one asks for what it lets this one use and gets
/// no yes for in return, but for a role its program takes from every link and one that works with a yes
/// from one side alone.
pub(super) fn wanted(ctx: &QueryCtx, network: &NetworkId) -> Result<Vec<String>, Error> {
    let knock = KNOCKS.get(ctx, network)?;
    let joins = knock.is_some();
    let asked = match knock {
        Some(knock) => knock.asks.roles,
        None if newest_confirmed(ctx, *network)?.is_some() => {
            let theirs = THEIRS.get(ctx, network)?.map(|(_, theirs)| theirs);
            theirs
                .unwrap_or_default()
                .open()
                .map(str::to_owned)
                .collect()
        }
        None => Vec::new(),
    };
    let ours = allowing::allows(ctx, network)?;
    let mut wanted = Vec::new();
    for role in asked {
        let is_new = ours.answer(&role).is_none() && !wanted.contains(&role);
        let Some(usable) = usable_role(ctx, &role)?.filter(|_| is_new) else {
            continue;
        };
        let takes_two = !usable.one_sided && carriage::to_every_link(ctx, &role)?.is_none();
        if joins || takes_two {
            wanted.push(role);
        }
    }
    Ok(wanted)
}

/// Asks about a network where something of what it asks for is unanswered and nothing about it is
/// asked yet.
pub(super) fn look(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    if REQUESTS.has(ctx, &network) || REFUSED.has(ctx, &network) {
        return Ok(());
    }
    let roles = wanted(ctx, &network)?;
    if roles.is_empty() {
        return Ok(());
    }
    let is_named = allowing::allows(ctx, &network)?.names_any();
    let line = LINE.all(ctx)?;
    if !is_named && line.len() >= MOST_WAITING {
        return Ok(());
    }
    let asked = NEXT_REQUEST.get(ctx)?.unwrap_or(1);
    NEXT_REQUEST.put(ctx, &asked.saturating_add(1));
    let request = Request {
        asked,
        roles,
        since: ctx.env().time,
        card: None,
    };
    REQUESTS.put(ctx, &network, &request);
    if !is_named {
        LINE.put(ctx, &asked, &network);
    }
    if is_named || line.is_empty() {
        put_before_owners(ctx, network, asked);
    }
    Ok(())
}

fn put_before_owners(ctx: &ExecCtx, network: NetworkId, asked: u64) {
    let op = Op::AskOwners { network, asked };
    run_apart(ctx, ctx.env().program.clone(), abi::encode(&op));
}

/// A join that waits for a yes. Kept anew where the network joins again under other validators, while
/// what is asked about it stays as it was.
pub(super) fn waits(ctx: &ExecCtx, network: NetworkId, knock: &Knock) -> Result<(), Error> {
    KNOCKS.put(ctx, &network, knock);
    look(ctx, network)?;
    if REQUESTS.has(ctx, &network) {
        return Ok(());
    }
    let ours = allowing::allows(ctx, &network)?;
    let was_answered = |role: &String| ours.answer(role).is_some();
    Err(match knock.asks.roles.iter().any(was_answered) {
        true => unauthorized("this network's people said no to what yours asks for"),
        false => invalid("this network runs none of the apps yours asks for"),
    })
}

pub(super) fn waiting(ctx: &QueryCtx) -> Result<usize, Error> {
    Ok(LINE.all(ctx)?.len())
}

/// Refuses an answer to a request that is over.
pub(super) fn is_open(
    ctx: &QueryCtx,
    network: &NetworkId,
    asked: Option<u64>,
) -> Result<(), Error> {
    let Some(asked) = asked else {
        return Ok(());
    };
    let open = REQUESTS.get(ctx, network)?.map(|request| request.asked);
    match open == Some(asked) {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "request {asked} was answered or taken back already: Connection says how that network stands now"
        ))),
    }
}

/// Lets a network use `roles` here, and shuts to it whatever else it asks for. One that waits to join
/// is linked at once.
pub(crate) fn accept(
    ctx: &ExecCtx,
    network: NetworkId,
    roles: Vec<String>,
    asked: Option<u64>,
) -> Result<(), Error> {
    steward(ctx)?;
    allowing::linking(ctx)?;
    is_open(ctx, &network, asked)?;
    let mut list = allowing::allows(ctx, &network)?;
    allowing::known(ctx, &list, &roles)?;
    if roles.is_empty() {
        return Err(invalid(
            "name at least one role it may use: Decline and Refuse say no",
        ));
    }
    voted_yes(ctx, &network, &roles, asked)?;
    asked_in_vain(ctx, &network, &mut list)?;
    allowing::named(ctx, &network, &mut list, &roles);
    match KNOCKS.get(ctx, &network)? {
        Some(knock) => let_in(ctx, network, knock, list).map(drop),
        None => allowing::changed(ctx, network, list),
    }
}

/// No to all it asks for, before what it may use is named.
pub(super) fn asked_in_vain(
    ctx: &QueryCtx,
    network: &NetworkId,
    list: &mut Allows,
) -> Result<(), Error> {
    for role in wanted(ctx, network)? {
        if carriage::to_every_link(ctx, &role)?.is_none() {
            list.say(&role, Answer::Declined);
        }
    }
    Ok(())
}

/// Where the vote a request waits on runs this very yes, there is nothing left to take back.
fn voted_yes(
    ctx: &ExecCtx,
    network: &NetworkId,
    roles: &[String],
    asked: Option<u64>,
) -> Result<(), Error> {
    let Some(request) = REQUESTS.get(ctx, network)? else {
        return Ok(());
    };
    let is_this_yes = asked == Some(request.asked) && request.roles == roles;
    if is_this_yes && holders::is_its_vote(ctx, request.card.as_ref()) {
        let card = None;
        REQUESTS.put(ctx, network, &Request { card, ..request });
    }
    Ok(())
}

/// Opens the link of a network that waits, with what it may now use.
pub(super) fn let_in(
    ctx: &ExecCtx,
    network: NetworkId,
    knock: Knock,
    list: Allows,
) -> Result<LinkId, Error> {
    KNOCKS.remove(ctx, &network);
    allowing::changed(ctx, network, list)?;
    let Knock {
        row,
        relays,
        pairing,
        since,
        ..
    } = knock;
    joined_by(ctx, &row, &relays, &pairing, since)
}

pub(crate) fn decline(ctx: &ExecCtx, network: NetworkId, asked: u64) -> Result<(), Error> {
    steward(ctx)?;
    is_open(ctx, &network, Some(asked))?;
    turned_down(ctx, network)
}

/// No to what is asked: whoever asked to connect is kept out, and a linked network does without the
/// roles it asked for.
fn turned_down(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    if KNOCKS.has(ctx, &network) {
        return deciding::kept_out(ctx, network);
    }
    let mut list = allowing::allows(ctx, &network)?;
    for role in wanted(ctx, &network)? {
        list.say(&role, Answer::Declined);
    }
    allowing::changed(ctx, network, list)
}

/// What the network may use here changed: what was asked about it is answered, and what it still asks
/// for is asked anew.
pub(super) fn answered(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    let list = allowing::allows(ctx, &network)?;
    let said_yes = |request: &Request| request.roles.iter().any(|role| list.lets(role));
    if let Some(request) = REQUESTS.get(ctx, &network)? {
        let yes = said_yes(&request);
        over(ctx, network, request, yes)?;
    }
    look(ctx, network)
}

/// Forgets a network that waits, and what was asked about it.
pub(super) fn dropped(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    KNOCKS.remove(ctx, &network);
    match REQUESTS.get(ctx, &network)? {
        Some(request) => over(ctx, network, request, false),
        None => Ok(()),
    }
}

/// A link to the network stands, and its trust says who speaks for it from here on: a request judged
/// without that link is over, and whoever waits joins again and is judged by it.
pub(super) fn waits_no_more(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    match KNOCKS.has(ctx, &network) {
        true => dropped(ctx, network),
        false => Ok(()),
    }
}

/// The door was moved. Whoever waits joins again and is judged by the door as it stands; behind a shut
/// one no network that nobody here named is asked about either.
pub(super) fn door_moved(ctx: &ExecCtx, position: &Position) -> Result<(), Error> {
    for (_, network) in LINE.all(ctx)? {
        let goes = KNOCKS.has(ctx, &network) || *position == Position::Shut;
        if goes {
            dropped(ctx, network)?;
        }
    }
    Ok(())
}

fn over(ctx: &ExecCtx, network: NetworkId, request: Request, yes: bool) -> Result<(), Error> {
    REQUESTS.remove(ctx, &network);
    if let Some(card) = &request.card {
        holders::over(ctx, key(request.asked), card, yes);
    }
    let first = LINE.batch(ctx, None, 1)?.rows.into_iter().next();
    let was_first = first.is_some_and(|(asked, _)| asked == request.asked);
    LINE.remove(ctx, &request.asked);
    if !was_first {
        return Ok(());
    }
    if let Some((asked, next)) = LINE.batch(ctx, None, 1)?.rows.into_iter().next() {
        put_before_owners(ctx, next, asked);
    }
    Ok(())
}

fn key(asked: u64) -> String {
    format!("request-{asked}")
}

/// Puts a request before whoever holds this network's links.
pub(crate) async fn ask_owners(ctx: &Ctx, network: NetworkId, asked: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let Some(request) = REQUESTS.get(ctx, &network)? else {
        return Ok(());
    };
    if request.asked != asked || request.card.is_some() {
        return Ok(());
    }
    let question = Question {
        key: key(asked),
        yes: yes(network, &request),
        no: abi::encode(&Op::Decline { network, asked }),
        why: why(ctx, network, &request)?,
        from: from(ctx, network)?,
    };
    let holder = HOLDER.get(ctx)?.unwrap_or(Holder::Vote);
    let voted = CallBrought::to_op(|brought| Op::Voted {
        network,
        asked,
        brought,
    });
    let card = holders::ask(ctx, holder, question, voted).await?;
    let open = REQUESTS.get(ctx, &network)?;
    if let Some(open) = open.filter(|open| open.asked == asked) {
        let card = Some(card);
        REQUESTS.put(ctx, &network, &Request { card, ..open });
    }
    Ok(())
}

fn yes(network: NetworkId, request: &Request) -> Vec<u8> {
    abi::encode(&Op::Accept {
        network,
        roles: request.roles.clone(),
        asked: Some(request.asked),
    })
}

/// How the vote on a request ended. A no answers it as a no of theirs by hand would, and one that
/// decided nothing leaves it for somebody to answer.
pub(crate) fn voted(
    ctx: &ExecCtx,
    network: NetworkId,
    asked: u64,
    brought: CallBrought,
) -> Result<(), Error> {
    let request = REQUESTS.get(ctx, &network)?;
    let Some(request) = request.filter(|open| open.asked == asked) else {
        return Ok(());
    };
    let yes = yes(network, &request);
    match holders::said_no(ctx, yes, brought)? {
        true => turned_down(ctx, network),
        false => Ok(()),
    }
}

/// The network's page on the Crosspond screen, where whoever is asked reads more than the card holds.
fn from(ctx: &QueryCtx, network: NetworkId) -> Result<String, Error> {
    let here = super::ends::network(ctx)?;
    let path = ducklink::path(
        &ctx.env().program,
        &["network", &crate::admit::hex(&network)],
    );
    path.and_then(|path| ducklink::on_chain(&here, &path))
        .ok_or_else(|| wrong_state("this network's name is no chain label, so no link leads here"))
}

fn why(ctx: &QueryCtx, network: NetworkId, request: &Request) -> Result<String, Error> {
    let mut titles = Vec::new();
    for role in &request.roles {
        let title = usable_role(ctx, role)?.map(|usable| usable.title);
        titles.push(title.unwrap_or_else(|| role.clone()));
    }
    let apps = titles.join(", ");
    let first_digits: String = crate::admit::hex(&network).chars().take(8).collect();
    let words = match KNOCKS.get(ctx, &network)? {
        Some(knock) => {
            let name = quoted(&knock.row.name);
            let said = quoted(&knock.asks.why);
            let says = match said.is_empty() {
                true => said,
                false => format!(" It says: “{said}”"),
            };
            format!(
                "Connect with the workspace {name}\nIt asks to use {apps} here.{says}\nIts id begins with {first_digits}. A yes lets it use what it asks for, and its page lets you choose. A no keeps it out. Either can be changed later."
            )
        }
        None => {
            let called = CALLED_HERE.get(ctx, &network)?;
            let name = called.unwrap_or(first_digits);
            format!(
                "Let {name} use {apps} too\nYou are connected with it, and it lets you use this there already. A yes lets it do so here, and after a no everything else goes on as it is. Either can be changed later.",
            )
        }
    };
    Ok(words)
}
