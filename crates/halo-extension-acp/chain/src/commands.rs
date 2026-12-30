//! By which command an agent runs. Nobody says so: it is looked up in halo as a turn is asked for, among
//! what the person who manages the agent approved for this program, on whichever computers. So nobody puts
//! an agent on somebody else's computer, and whoever is handed an agent, or hands one on, has it run on no
//! computer of the other's. A talk stays with the command it began by, which keeps its session. An agent
//! stays on the computer that took its first talk, where its files and what it knows of them are: a new
//! talk begins there and nowhere else while a command that fits stands approved there, also while that
//! computer is off.
use std::collections::BTreeSet;

use ::program::within::{call_of, filled_by};
use ::program::{Error, ExecCtx, QueryCtx, unauthorized, unexpected_reply, wrong_state};
use approvals_trait::{Op as Asked, ToSign};
use halo_contract::ApprovedCommand;
use identity_contract::{AsksAccount as _, CallsAccount as _, Kind, Ownership, Standing};

use crate::{
    ASKED_FOR, AccountNumber, Adapter, AskedFor, HOMES, Handed, SESSIONS, Stage, adapters, turns,
};

/// A command somebody approved, on the computer it is on.
pub(crate) struct Place {
    pub node: Vec<u8>,
    pub command: ApprovedCommand,
}

/// Where the next turn of a talk runs.
pub(crate) enum Stands {
    /// By the command the talk began by.
    At(Box<Place>),
    /// By any of these, since the talk begins with it. All of them start the same product, and are on the
    /// computer the agent stays on where it has one.
    AnyOf { product: String, places: Vec<Place> },
    /// By none yet. It waits until somebody does what the sentence says.
    Awaits(String),
    /// By none, and none is waited for.
    Refused(String),
}

impl Stands {
    /// The computer the turn runs on, where no other may take it.
    pub(crate) fn one_computer(&self) -> Option<&[u8]> {
        let places = match self {
            Stands::At(place) => std::slice::from_ref(&**place),
            Stands::AnyOf { places, .. } => places,
            Stands::Awaits(_) | Stands::Refused(_) => &[],
        };
        let (first, others) = places.split_first()?;
        let is_the_one = others.iter().all(|place| place.node == first.node);
        is_the_one.then_some(first.node.as_slice())
    }
}

/// What the file of an approved command is to an agent whose settings name `provider`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fits<'a> {
    /// What this adapter knows.
    Known(&'a Adapter),
    /// An agent nobody here knows, which the settings take by naming this program itself.
    Unknown,
    /// Another than the one the settings name.
    Another,
    /// More than one adapter says it is theirs, and the settings name neither.
    Claimed(&'a Adapter, &'a Adapter),
}

fn name_of(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

/// `own` is the name of this program, and `adapters` are those there are to ask: the one the settings name,
/// or every one.
pub fn fits<'a>(own: &str, provider: &str, file: &str, adapters: &'a [Adapter]) -> Fits<'a> {
    let is_named = provider != own;
    let claims = |adapter: &&Adapter| {
        let is_asked = !is_named || adapter.program == provider;
        is_asked && adapter.files.iter().any(|known| known == name_of(file))
    };
    let mut claim = adapters.iter().filter(claims);
    match (claim.next(), claim.next()) {
        (None, _) if is_named => Fits::Another,
        (None, _) => Fits::Unknown,
        (Some(one), None) => Fits::Known(one),
        (Some(one), Some(other)) => Fits::Claimed(one, other),
    }
}

fn identity(
    ctx: &QueryCtx,
    asked: &identity_contract::Query,
) -> Result<identity_contract::Reply, Error> {
    ctx.query(ctx.env().role(abi::role::IDENTITY)?.clone(), asked)
}

fn unexpected<T>(asked: &str, reply: &identity_contract::Reply) -> Result<T, Error> {
    Err(unexpected_reply(identity_contract::PROGRAM, asked, reply))
}

fn manager(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<AccountNumber>, Error> {
    let asked = identity_contract::Query::Profile { number: agent };
    let profile = match identity(ctx, &asked)? {
        identity_contract::Reply::Profile(profile) => profile,
        other => return unexpected("Profile", &other),
    };
    Ok(match profile.map(|profile| profile.kind) {
        Some(Kind::Program { manager, .. }) => Some(manager),
        Some(Kind::User | Kind::System(_) | Kind::Foreign { .. }) | None => None,
    })
}

/// Whether the agent acts for whoever manages it: not where they were handed it and never said that they
/// want it.
fn is_wanted(ctx: &QueryCtx, agent: AccountNumber, manager: AccountNumber) -> Result<bool, Error> {
    let asked = identity_contract::Query::ActsFor {
        account: agent,
        any_of: vec![manager],
    };
    match identity(ctx, &asked)? {
        identity_contract::Reply::ActsFor(acts_for) => Ok(acts_for),
        other => unexpected("ActsFor", &other),
    }
}

pub(crate) fn is_whose(
    ctx: &QueryCtx,
    agent: AccountNumber,
    by: AccountNumber,
) -> Result<bool, Error> {
    Ok(manager(ctx, agent)? == Some(by) && is_wanted(ctx, agent, by)?)
}

fn answers_anyone(ctx: &QueryCtx, agent: AccountNumber) -> Result<bool, Error> {
    let asked = identity_contract::Query::Answers { account: agent };
    match identity(ctx, &asked)? {
        identity_contract::Reply::Answers(answers) => Ok(answers == Some(Ownership::Anyone)),
        other => unexpected("Answers", &other),
    }
}

fn standing(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<Standing>, Error> {
    let asked = identity_contract::Query::Standings {
        accounts: vec![agent],
    };
    match identity(ctx, &asked)? {
        identity_contract::Reply::Standings(standings) => {
            Ok(standings.into_iter().flatten().next())
        }
        other => unexpected("Standings", &other),
    }
}

/// The person on whose computers the agent may run, or how it stands with one that runs on nobody's.
fn whose(ctx: &QueryCtx, agent: AccountNumber) -> Result<Result<AccountNumber, Stands>, Error> {
    let Some(by) = manager(ctx, agent)? else {
        return Ok(Err(Stands::Refused(format!(
            "account {agent} is no agent, so it runs on nobody's computer"
        ))));
    };
    match standing(ctx, agent)? {
        Some(Standing::Suspended) => {
            return Ok(Err(Stands::Awaits(format!(
                "{} is paused, and goes on once it is resumed (identity's Resume)",
                ctx.called(agent)?
            ))));
        }
        Some(Standing::Revoked) => {
            return Ok(Err(Stands::Refused(format!(
                "{} was ended for good",
                ctx.called(agent)?
            ))));
        }
        Some(Standing::Active) | None => {}
    }
    if !is_wanted(ctx, agent, by)? {
        let (agent, by) = (ctx.called(agent)?, ctx.called(by)?);
        return Ok(Err(Stands::Refused(format!(
            "{agent} was handed to {by}, who has not said yet that they want it, so it runs on no computer of theirs. {by} says so with identity's SetManager, naming themselves"
        ))));
    }
    if answers_anyone(ctx, agent)? {
        return Ok(Err(Stands::Refused(format!(
            "{} answers anyone, and it works on somebody's own computer with their sign-in: name whom it answers first (identity's SetOwnership)",
            ctx.called(agent)?
        ))));
    }
    Ok(Ok(by))
}

/// The sender, where they manage the agent.
pub(crate) fn its_manager(
    ctx: &ExecCtx,
    agent: AccountNumber,
    what: &str,
) -> Result<AccountNumber, Error> {
    let by = ctx.sender_account()?;
    let Some(manager) = manager(ctx, agent)? else {
        return Err(unauthorized(format!(
            "account {agent} is no agent, so nobody manages it"
        )));
    };
    if manager == by {
        return Ok(by);
    }
    let ask = ctx.ask_account_to_sign(manager, "this op")?;
    Err(unauthorized(format!(
        "only whoever manages account {agent} {what}. {ask}"
    )))
}

/// Whether the command a turn was handed to is its agent's still: the agent runs on the computers of the
/// person who had approved it, and they approve it there.
pub(crate) fn is_its_agents(ctx: &QueryCtx, node: &[u8], handed: &Handed) -> Result<bool, Error> {
    if !matches!(whose(ctx, handed.agent)?, Ok(by) if by == handed.by) {
        return Ok(false);
    }
    let approved = approved(ctx, node, &handed.command)?;
    Ok(approved.is_some_and(|command| command.by == handed.by))
}

fn halo(ctx: &QueryCtx, asked: &halo_contract::Query) -> Result<halo_contract::Reply, Error> {
    ctx.query(ctx.env().role(abi::role::HALO)?.clone(), asked)
}

/// Whether this program is placed on a computer, also while that can't run it, as before it has a core new
/// enough: what is there waits for it.
fn is_placed_on(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let asked = halo_contract::Query::PlacedSlot {
        program: ctx.env().program.clone(),
        node: node.to_vec(),
    };
    match halo(ctx, &asked)? {
        halo_contract::Reply::PlacedSlot(slot) => Ok(slot.is_some()),
        other => Err(unexpected_reply(abi::role::HALO, "PlacedSlot", &other)),
    }
}

/// The computers this program runs on.
fn computers(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let mut computers = Vec::new();
    let mut after = None;
    loop {
        let asked = halo_contract::Query::SlotsOf {
            program: ctx.env().program.clone(),
            after,
            limit: None,
        };
        let (placements, next) = match halo(ctx, &asked)? {
            halo_contract::Reply::SlotsOf {
                placements, next, ..
            } => (placements, next),
            other => return Err(unexpected_reply(abi::role::HALO, "SlotsOf", &other)),
        };
        computers.extend(placements.into_iter().map(|placement| placement.node));
        match next {
            Some(next) => after = Some(next),
            None => return Ok(computers),
        }
    }
}

/// What was approved for this program on a computer.
fn commands_on(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<ApprovedCommand>, Error> {
    let own = &ctx.env().program;
    let mut ours = Vec::new();
    let mut after = Some((own.clone(), String::new()));
    loop {
        let asked = halo_contract::Query::Commands {
            node: node.to_vec(),
            after,
            limit: None,
        };
        let (commands, next) = match halo(ctx, &asked)? {
            halo_contract::Reply::Commands { commands, next, .. } => (commands, next),
            other => return Err(unexpected_reply(abi::role::HALO, "Commands", &other)),
        };
        let read = commands.iter().filter_map(|found| found.read());
        ours.extend(read.take_while(|found| found.program == *own));
        after = next.filter(|(program, _)| program == own);
        if after.is_none() {
            return Ok(ours);
        }
    }
}

pub(crate) fn approved(
    ctx: &QueryCtx,
    node: &[u8],
    command: &str,
) -> Result<Option<ApprovedCommand>, Error> {
    let commands = commands_on(ctx, node)?;
    Ok(commands.into_iter().find(|found| found.name == command))
}

/// What a person approved on the computers this program runs on, and on `home` also while that can't run it.
fn approved_by(
    ctx: &QueryCtx,
    by: AccountNumber,
    home: Option<&Vec<u8>>,
) -> Result<Vec<Place>, Error> {
    let mut computers = computers(ctx)?;
    if let Some(home) = home.filter(|home| !computers.contains(home))
        && is_placed_on(ctx, home)?
    {
        computers.push(home.clone());
    }
    let mut places = Vec::new();
    for node in computers {
        let commands = commands_on(ctx, &node)?;
        let theirs = commands.into_iter().filter(|command| command.by == by);
        places.extend(theirs.map(|command| Place {
            node: node.clone(),
            command,
        }));
    }
    Ok(places)
}

/// The command a talk began by, while it still stands for the agent's person where this program is placed.
fn began_by(
    ctx: &QueryCtx,
    agent: AccountNumber,
    talk: &str,
    by: AccountNumber,
) -> Result<Option<Place>, Error> {
    let Some(session) = SESSIONS.get(ctx, &(agent, talk.to_owned()))? else {
        return Ok(None);
    };
    let node = session.node;
    if !is_placed_on(ctx, &node)? {
        return Ok(None);
    }
    let command = approved(ctx, &node, &session.command)?;
    let theirs = command.filter(|command| command.by == by);
    Ok(theirs.map(|command| Place { node, command }))
}

fn claimed(place: &Place, one: &Adapter, other: &Adapter) -> Stands {
    Stands::Refused(format!(
        "both {} and {} say that {} is the agent they know: name the right one as the provider in this agent's settings",
        one.program, other.program, place.command.command.file
    ))
}

fn called(adapter: &Adapter) -> &str {
    adapter.name.as_ref().unwrap_or(&adapter.program)
}

fn none_approved(
    ctx: &QueryCtx,
    by: AccountNumber,
    provider: &str,
    adapters: &[Adapter],
) -> Result<Stands, Error> {
    let own = &ctx.env().program;
    let is_named = provider != own;
    let what = match adapters.first().filter(|_| is_named) {
        Some(adapter) => called(adapter),
        None => "a coding agent",
    };
    Ok(Stands::Awaits(format!(
        "{} has approved no command yet that starts {what} on a computer that runs {own}. Its SetUp answers the line that installs it and the command to approve, and halo's PlaceFor has a computer run {own}",
        ctx.called(by)?
    )))
}

/// Where the next turn of an agent's talk runs, by what its settings name as the provider: an adapter, or
/// this program for the one coding agent its person approved, whichever it is.
pub(crate) fn stands(
    ctx: &QueryCtx,
    agent: AccountNumber,
    provider: &str,
    talk: Option<&str>,
) -> Result<Stands, Error> {
    let by = match whose(ctx, agent)? {
        Ok(by) => by,
        Err(stands) => return Ok(stands),
    };
    let own = ctx.env().program.clone();
    let adapters = match provider == own {
        true => adapters::every(ctx)?,
        false => {
            let named = adapters::named(ctx, provider)?;
            if let Some(off) = named.off {
                return Ok(Stands::Awaits(off));
            }
            vec![named]
        }
    };
    let fits_here = |place: &Place| fits(&own, provider, &place.command.command.file, &adapters);
    let begun = talk
        .map(|talk| began_by(ctx, agent, talk, by))
        .transpose()?;
    if let Some(place) = begun.flatten() {
        match fits_here(&place) {
            Fits::Known(_) | Fits::Unknown => return Ok(Stands::At(Box::new(place))),
            Fits::Claimed(one, other) => return Ok(claimed(&place, one, other)),
            Fits::Another => {}
        }
    }
    let home = HOMES.get(ctx, &agent)?;
    let mut places = Vec::new();
    let mut known = BTreeSet::new();
    for place in approved_by(ctx, by, home.as_ref())? {
        let name = match fits_here(&place) {
            Fits::Known(adapter) => called(adapter),
            Fits::Unknown => name_of(&place.command.command.file),
            Fits::Claimed(one, other) => return Ok(claimed(&place, one, other)),
            Fits::Another => continue,
        };
        known.insert(name.to_owned());
        places.push(place);
    }
    if known.len() > 1 {
        let known: Vec<String> = known.into_iter().collect();
        return Ok(Stands::Refused(format!(
            "{} approved more than one coding agent ({}), and this agent's settings say {own} without naming one: name its adapter as the provider (Adapters lists them)",
            ctx.called(by)?,
            known.join(", ")
        )));
    }
    let Some(product) = known.pop_first() else {
        return none_approved(ctx, by, provider, &adapters);
    };
    let is_at_home = |place: &Place| home.as_ref() == Some(&place.node);
    if places.iter().any(is_at_home) {
        places.retain(is_at_home);
    }
    Ok(Stands::AnyOf { product, places })
}

/// Asks the person who approved a command to approve it with the file that is on their computer now.
/// Whatever they answer, they are not asked for that file again while the same approval stands.
pub(crate) fn changed(ctx: &ExecCtx, id: u64, sha256: [u8; 32]) -> Result<(), Error> {
    let (call, turn) = turns::mine(ctx, id)?;
    if turn.stage != Stage::Handed {
        return Err(wrong_state(format!("the command of turn {id} runs")));
    }
    let handed = turns::handed_of(&call)?;
    let Some(approved) = approved(ctx, &call.node, &handed.command)? else {
        return Ok(());
    };
    let command = (call.node.clone(), handed.command);
    let asks = AskedFor {
        approved_at: approved.at,
        sha256,
    };
    let is_known = ASKED_FOR.get(ctx, &command)?.as_ref() == Some(&asks);
    let is_approved = approved.command.sha256 == Some(sha256);
    if is_known || is_approved {
        return Ok(());
    }
    let seat = filled_by::<Asked>(ctx);
    let Some((seat, from)) = seat.zip(profile_of(ctx, turn.agent)) else {
        return Ok(());
    };
    ASKED_FOR.put(ctx, &command, &asks);
    let why = why(&command.1, approved.command.sha256.is_some());
    let approve = halo_contract::Op::ApproveCommand {
        node: command.0,
        program: approved.program,
        name: approved.name,
        command: halo_contract::Command {
            sha256: Some(sha256),
            ..approved.command
        },
    };
    let to_sign = ToSign {
        program: ctx.env().role(abi::role::HALO)?.clone(),
        op: abi::encode(&approve),
        why,
        signers: vec![approved.by],
        from,
    };
    call_of(ctx, seat, &Asked::AskToSign(to_sign));
    Ok(())
}

fn why(command: &str, had_a_file: bool) -> String {
    match had_a_file {
        true => format!(
            "Let the command {command:?} start on your computer again\nIts file there is another one than you approved, as after an update of its own, so it doesn't start. Approving allows the file as it is now, under all that you approved before. If you didn't update it, look at that computer first. You can take it back at any time."
        ),
        false => format!(
            "Let the command {command:?} start on your computer\nYou approved it before anybody knew which file it is, so nothing has started yet. Your computer has now said which one is there. Approving lets exactly that file start, under all that you approved before. You can take it back at any time."
        ),
    }
}

fn profile_of(ctx: &QueryCtx, agent: AccountNumber) -> Option<String> {
    let chain = messaging_trait::this_chain(ctx)?;
    let identity = ctx.env().role(abi::role::IDENTITY).ok()?.clone();
    let path = ducklink::path(&identity, &[&agent.to_string()])?;
    ducklink::on_chain(&chain.authority(), &path)
}
