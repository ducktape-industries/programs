//! The commands a person approved a program to start on a computer (`Op::ApproveCommand`): one file, the
//! words after it, its folder and its ports each, and the one place on that computer's own network it reaches
//! where they said one (`Op::ApproveCommandThatReaches`). The computer reads the rows itself at each start
//! (core's `Approved` and `ApprovedPlace`), so the program says no more than which one. An approval is the yes
//! to `command` spelled out and stands only beside it: `may` writes every power, and ends here what none
//! covers any more.
use crate::tables::{APPROVED, APPROVED_PLACES};
use ::program::{Error, ExecCtx, QueryCtx, unauthorized, unexpected_reply};
use abi::open::{Later, Open};
use abi::role::halo::{Approved, ApprovedPlace};
use halo_role::given::with;
use halo_role::{place_named, place_said};
use identity_role::{AccountNumber, AsksAccount as _, Kind};
use store::Map;

use crate::gave;
use crate::placements::{FOLLOWING, ask_its_owner, cut_page, listed_node, page_size};
use crate::{ApprovedCommand, Capability, Command, Given, Node};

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
    reaches: Option<String>,
) -> Result<(), Error> {
    gave::settled(ctx)?;
    let listed = listed_node(ctx, &node)?;
    let by = the_person(ctx, &listed)?;
    identity_role::in_person_or_agreed(ctx)?;
    command.shows_whole(&name)?;
    let place = reaches.as_deref().map(place_named).transpose()?;
    let starts = Given {
        powers: vec![Capability::Command],
        ..Given::default()
    };
    let now = with(gave::given(ctx, &node, &program)?, &starts);
    gave::says(ctx, &listed, program.clone(), now)?;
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
    let stands = Stands {
        approved,
        place: place.map(|place| Open::of(&place)),
        at: ctx.env().height,
    };
    stands.put(ctx, &(node, program, name));
    Ok(())
}

/// All that is kept of one approval.
struct Stands {
    approved: Approved,
    place: Option<Open<ApprovedPlace>>,
    at: u64,
}

impl Stands {
    fn beside(ctx: &QueryCtx, named: &Named, approved: Approved) -> Result<Stands, Error> {
        Ok(Stands {
            approved,
            place: APPROVED_PLACES.get(ctx, named)?,
            at: APPROVED_AT.get(ctx, named)?.unwrap_or_default(),
        })
    }

    fn put(&self, ctx: &ExecCtx, named: &Named) {
        APPROVED.put(ctx, named, &self.approved);
        APPROVED_AT.put(ctx, named, &self.at);
        match &self.place {
            Some(place) => APPROVED_PLACES.put(ctx, named, place),
            None => APPROVED_PLACES.remove(ctx, named),
        }
    }
}

fn goes(ctx: &ExecCtx, named: &Named) {
    APPROVED.remove(ctx, named);
    APPROVED_PLACES.remove(ctx, named);
    APPROVED_AT.remove(ctx, named);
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
    let asked = identity_role::Query::Profile { number };
    match ctx.query(identity.clone(), &asked)? {
        identity_role::Reply::Profile(profile) => Ok(profile.map(|profile| profile.kind)),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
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
        let stands = Stands::beside(ctx, &named, approved)?;
        goes(ctx, &named);
        let (node, _, name) = named;
        stands.put(ctx, &(node, to.to_owned(), name));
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
        let Stands {
            approved,
            place,
            at,
        } = Stands::beside(ctx, &named, approved)?;
        let place = place.and_then(|place| place.read());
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
            reaches: Later(place.map(place_said)),
        }))
    });
    Ok((commands.collect::<Result<_, Error>>()?, next))
}
