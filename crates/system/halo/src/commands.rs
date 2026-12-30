//! The commands a person approved a program to start on a computer (`Op::ApproveCommand`): one file, the
//! words after it, its folder and its ports each. The computer reads the row itself at each start (core's
//! `Approved`), so the program says no more than which one. An approval is the yes to `command` spelled out
//! and stands only beside it: `may` writes every yes, and ends here what a yes no longer covers.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, unexpected_reply};
use abi::open::Open;
use abi::role::halo::Approved;
use halo_contract::tables::APPROVED;
use identity_contract::{AccountNumber, AsksAccount as _, Kind};
use store::Map;

use crate::may;
use crate::placements::{FOLLOWING, ask_its_owner, cut_page, listed_node, page_size};
use crate::{ApprovedCommand, Capability, Command, MAX_NAME, Node};

type Named = (Vec<u8>, String, String);

/// The block each command was approved in. The row beside it is core's and holds only what a computer
/// needs to start it.
pub(crate) const APPROVED_AT: Map<Named, u64> = Map::new("approved-at/");

pub(crate) fn approve(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    name: String,
    command: Command,
) -> Result<(), Error> {
    may::settled(ctx)?;
    let listed = listed_node(ctx, &node)?;
    let by = the_person(ctx, &listed)?;
    identity_contract::in_person_or_agreed(ctx)?;
    shows_whole(&name, &command)?;
    let mut now = may::may(ctx, &node, &program)?;
    if !now.contains(&Capability::Command) {
        now.push(Capability::Command);
    }
    may::says(ctx, &listed, program.clone(), now)?;
    let Command {
        file,
        words,
        parts,
        sha256,
        folder,
        connect,
    } = command;
    let approved = Approved {
        file,
        words,
        parts,
        sha256,
        folder,
        connect,
        by,
    };
    stands(ctx, &(node, program, name), &approved, ctx.env().height);
    Ok(())
}

fn stands(ctx: &ExecCtx, named: &Named, approved: &Approved, at: u64) {
    APPROVED.put(ctx, named, approved);
    APPROVED_AT.put(ctx, named, &at);
}

fn goes(ctx: &ExecCtx, named: &Named) {
    APPROVED.remove(ctx, named);
    APPROVED_AT.remove(ctx, named);
}

fn at(ctx: &QueryCtx, named: &Named) -> Result<u64, Error> {
    Ok(APPROVED_AT.get(ctx, named)?.unwrap_or_default())
}

pub(crate) fn take_back(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    name: String,
) -> Result<(), Error> {
    let listed = listed_node(ctx, &node)?;
    let by_its_owner = listed.owner == Some(ctx.sender_account()?);
    if !by_its_owner {
        the_person(ctx, &listed)?;
    }
    let former = FOLLOWING.get(ctx, &program)?;
    for program in std::iter::once(program).chain(former) {
        goes(ctx, &(node.clone(), program, name.clone()));
    }
    Ok(())
}

/// The sender, where they are the person who answers for the computer. Such a command acts with what is a
/// person's own there, and nobody asks them again once it may start, so no agent and no vote approves one.
fn the_person(ctx: &ExecCtx, node: &Node) -> Result<AccountNumber, Error> {
    let by = ctx.sender_account()?;
    let person = match node.owner {
        Some(owner) => person_behind(ctx, owner)?,
        None => None,
    };
    if person == Some(by) {
        return Ok(by);
    }
    let ask = match (person, node.owner) {
        (Some(person), _) => ctx.ask_account_to_sign(person, "this op")?,
        (None, Some(owner)) => format!(
            "No person manages account {owner}, which owns it: SetManager in identity gives it one"
        ),
        (None, None) => ask_its_owner(ctx, None, "this op")?,
    };
    Err(unauthorized(format!(
        "only a person approves what a program starts on node {}: whoever owns that computer, or manages the agent that owns it. {ask}",
        abi::hex(&node.key)
    )))
}

/// The account itself where it is a person's, else the person its managers end at.
fn person_behind(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<AccountNumber>, Error> {
    let mut passed = Vec::new();
    let mut at = account;
    while !passed.contains(&at) {
        passed.push(at);
        at = match kind(ctx, at)? {
            Some(Kind::User) => return Ok(Some(at)),
            Some(Kind::Program { manager, .. }) => manager,
            Some(Kind::System(_) | Kind::Foreign { .. }) | None => return Ok(None),
        };
    }
    Ok(None)
}

fn kind(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Kind>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Profile { number };
    match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::Profile(profile) => Ok(profile.map(|profile| profile.kind)),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

/// A person agrees to what their card shows, so a command names nothing that would not show there, or that
/// is another place than it reads as.
fn shows_whole(name: &str, command: &Command) -> Result<(), Error> {
    if !(1..=MAX_NAME).contains(&name.len()) {
        return Err(invalid(format!(
            "a command is approved under a name of 1 to {MAX_NAME} bytes, which the program calls it by"
        )));
    }
    let paths = [
        Some(&command.file),
        command.parts.as_ref(),
        Some(&command.folder),
    ];
    let paths: Vec<&str> = paths.into_iter().flatten().map(String::as_str).collect();
    let words = command.words.iter().map(String::as_str);
    let mut said = paths.iter().copied().chain(words).chain([name]);
    if let Some(hiding) = said.find(|said| !shows(said)) {
        return Err(invalid(format!(
            "{hiding:?} holds a character that would not show on the card a person approves it by"
        )));
    }
    if let Some(path) = paths.iter().find(|path| !is_whole(path)) {
        return Err(invalid(format!(
            "{path:?} is no whole path: it starts with / and goes down folder by folder, with no . or .. and nothing empty on the way"
        )));
    }
    match command.connect.contains(&0) {
        true => Err(invalid(
            "no server answers at port 0: connect names each port from 1 to 65535",
        )),
        false => Ok(()),
    }
}

fn shows(said: &str) -> bool {
    let bare = said.replace(['"', '\'', '\\'], "");
    bare.escape_debug().eq(bare.chars())
}

fn is_whole(path: &str) -> bool {
    let down = path.strip_prefix('/').map(|down| down.split('/'));
    down.is_some_and(|mut down| down.all(|part| !["", ".", ".."].contains(&part)))
}

type Row = (Named, Approved);

fn of(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Row>, Error> {
    let of_the_program = APPROVED.prefix_of(&(node.to_vec(), program.to_owned()));
    APPROVED.scan(ctx, of_the_program)
}

pub(crate) fn end(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    for (named, _) in of(ctx, node, program)? {
        goes(ctx, &named);
    }
    Ok(())
}

/// What was approved under the id a program had goes to the one it has now, with its yes.
pub(crate) fn follow(ctx: &ExecCtx, node: &[u8], from: &str, to: &str) -> Result<(), Error> {
    for (named, approved) in of(ctx, node, from)? {
        let at = at(ctx, &named)?;
        goes(ctx, &named);
        let (node, _, name) = named;
        stands(ctx, &(node, to.to_owned(), name), &approved, at);
    }
    Ok(())
}

type Next = Option<(String, String)>;

pub(crate) fn listed(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Next,
    limit: Option<u32>,
) -> Result<(Vec<Open<ApprovedCommand>>, Next), Error> {
    let mut range = APPROVED.prefix_of(&node);
    if let Some((program, name)) = after {
        range = range.after(APPROVED.key(&(node, program, name)));
    }
    let mut rows = APPROVED.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let last = cut_page(&mut rows, page_size(limit));
    let next = last.map(|((_, program, name), _)| (program.clone(), name.clone()));
    let commands = rows.into_iter().map(|(named, approved)| {
        let at = at(ctx, &named)?;
        let (_, program, name) = named;
        let Approved {
            file,
            words,
            parts,
            sha256,
            folder,
            connect,
            by,
        } = approved;
        let command = Command {
            file,
            words,
            parts,
            sha256,
            folder,
            connect,
        };
        Ok(Open::of(&ApprovedCommand {
            program,
            name,
            command,
            by,
            at,
        }))
    });
    Ok((commands.collect::<Result<_, Error>>()?, next))
}
