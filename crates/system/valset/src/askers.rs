//! Whoever asked for a vote, and how each hears that it ended: by the end of the call they asked with where
//! that waits, else by a notice of their own (README, "What whoever asked hears").
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use awaits_contract::{Ends as _, Ticket, Unhindered};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::CallsAccount as _;
use notifications_trait::Strength;
use notifier_trait::{Actor, Reason, Words};
use scheduler_contract::run_apart;
use store::Map;

use crate::notices::report;
use crate::protocol::START;
use crate::{OBJECT, Op};

/// The object of a notice that tells somebody how what they asked for ended.
pub(crate) const ASK: &str = "ask";

/// A motion, by its name, and an account that asked for it.
type Place = (Vec<u8>, AccountNumber);

pub(crate) const ASKERS: Map<Place, Asker> = Map::new("askers/");

/// How what somebody asked for ended, with whose act ended it where one did.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Came {
    Approved(Option<AccountNumber>),
    /// Approved, and not all of it was done: they hear what was not with whoever votes (`passed`).
    LeftOut,
    Declined(AccountNumber),
    DoneMeanwhile,
    Replaced(Option<AccountNumber>),
    /// Nobody can approve it any more, and why.
    Void(String),
}

impl Came {
    fn by(&self) -> Option<AccountNumber> {
        match self {
            Came::Approved(by) | Came::Replaced(by) => *by,
            Came::Declined(by) => Some(*by),
            Came::LeftOut | Came::DoneMeanwhile | Came::Void(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Asker {
    /// What they asked for, in a line.
    what: String,
    /// The path of what the ask came from, which their notice opens.
    from: Option<String>,
    call: Option<Ticket>,
    came: Option<Came>,
    heard_by_their_call: bool,
    /// What the notice that stands tells them.
    told: Option<Came>,
}

impl Asker {
    /// A decline leaves the motion open, so what comes after it is an end of its own.
    fn waits_for(&self, came: &Came) -> bool {
        match &self.came {
            None => true,
            Some(Came::Declined(_)) => !matches!(came, Came::Declined(_)),
            Some(_) => false,
        }
    }

    fn is_open(&self) -> bool {
        matches!(self.came, None | Some(Came::Declined(_)))
    }

    /// What a notice of theirs has to say now.
    fn notice(&self) -> Option<&Came> {
        let came = self.came.as_ref().filter(|came| **came != Came::LeftOut);
        came.filter(|_| !self.heard_by_their_call)
    }

    fn is_told(&self) -> bool {
        self.notice() == self.told.as_ref()
    }
}

fn of(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Vec<(Place, Asker)>, Error> {
    ASKERS.scan(ctx, ASKERS.prefix_of(id))
}

pub(crate) fn has_asked(ctx: &QueryCtx, id: &[u8], by: AccountNumber) -> bool {
    ASKERS.has(ctx, &(id.to_vec(), by))
}

/// Whether `chain`, out of a link, is this network: by its name and as much of its genesis as the link
/// gives, or by its name alone where it keeps no record of its founding.
fn is_this_network(ctx: &QueryCtx, chain: &ducklink::ChainId) -> Result<bool, Error> {
    let is_called_so = chain.label.as_bytes() == ctx.env().chain_id.as_slice();
    let start = START.get(ctx)?;
    let was_founded_so =
        start.is_none_or(|start| start.founding().genesis.starts_with(&chain.salt));
    Ok(is_called_so & was_founded_so)
}

/// The path of what an ask came from, out of its link. A notice opens a path on this network, so a link
/// into another one would open something else here.
pub(crate) fn place_of(ctx: &QueryCtx, link: &str) -> Result<String, Error> {
    let refused = |why: String| {
        invalid(format!(
            "from is the duck:// link of the page, message or task here that this is asked from: {why}"
        ))
    };
    let read = ducklink::Link::parse(link).map_err(|why| refused(why.sentence))?;
    if !is_this_network(ctx, &read.chain)? {
        return Err(refused(format!("{link} is on another network")));
    }
    let tail: Vec<&str> = read.tail.iter().map(String::as_str).collect();
    let path = ducklink::path(&read.program, &tail).filter(|_| !tail.is_empty());
    path.ok_or_else(|| refused(format!("{link} names only a program")))
}

/// `by` asks for the motion: `what` in a line, and the path it came from. Whoever asked before and was
/// told of a decline waits with them, since the motion is asked for anew.
pub(crate) fn asks(
    ctx: &ExecCtx,
    id: &Vec<u8>,
    by: AccountNumber,
    (what, from): (String, Option<String>),
) -> Result<(), Error> {
    let mut told = None;
    for (place, asker) in of(ctx, id)? {
        if place.1 == by {
            told = asker.told;
            continue;
        }
        if asker.is_open() {
            let waits = Asker {
                came: None,
                heard_by_their_call: false,
                ..asker
            };
            ASKERS.put(ctx, &place, &waits);
        }
    }
    let asker = Asker {
        what,
        from,
        call: Unhindered(ctx).called_as(),
        came: None,
        heard_by_their_call: false,
        told,
    };
    ASKERS.put(ctx, &(id.clone(), by), &asker);
    tell_apart(ctx, id)
}

/// How the motion ended for whoever asked. It is said before the motion's work ends (awaits), since no
/// call waits for that any more afterwards.
pub(crate) fn hear(ctx: &ExecCtx, id: &Vec<u8>, came: &Came) -> Result<(), Error> {
    for (place, asker) in of(ctx, id)? {
        if asker.waits_for(came) {
            let hears = Asker {
                came: Some(came.clone()),
                heard_by_their_call: waits_by_a_call(ctx, &asker),
                ..asker
            };
            ASKERS.put(ctx, &place, &hears);
        }
    }
    tell_apart(ctx, id)
}

fn waits_by_a_call(ctx: &ExecCtx, asker: &Asker) -> bool {
    let ends_later = |ticket| matches!(Unhindered(ctx).ends_later(ticket), Ok(Some(_)));
    asker.call.is_some_and(ends_later)
}

/// The motion is asked for under another name (`asked`), so whoever waits for it waits there.
pub(crate) fn go_on_as(ctx: &ExecCtx, before: &Vec<u8>, now: &[u8]) -> Result<(), Error> {
    for (place, asker) in of(ctx, before)? {
        let there = (now.to_vec(), place.1);
        let goes_on = asker.came.is_none() && !ASKERS.has(ctx, &there);
        if goes_on {
            ASKERS.remove(ctx, &place);
            ASKERS.put(ctx, &there, &asker);
        }
    }
    Ok(())
}

/// Who asked for a vote of which something was left out, and heard that by no call of theirs.
pub(crate) fn told_with_the_voters(
    ctx: &QueryCtx,
    id: &Vec<u8>,
) -> Result<Vec<AccountNumber>, Error> {
    let askers = of(ctx, id)?.into_iter();
    let told = askers.filter(|(_, asker)| {
        let was_left_out = asker.came == Some(Came::LeftOut);
        was_left_out && !asker.heard_by_their_call
    });
    Ok(told.map(|((_, account), _)| account).collect())
}

/// In a run of its own, so that nothing refused there costs the vote.
fn tell_apart(ctx: &ExecCtx, id: &Vec<u8>) -> Result<(), Error> {
    let somebody_tells = notifications_trait::seated(ctx).is_some();
    let is_heard = of(ctx, id)?.iter().all(|(_, asker)| asker.is_told());
    let is_to_tell = somebody_tells && !is_heard;
    if is_to_tell {
        let itself = ctx.env().program.clone();
        run_apart(
            ctx,
            itself,
            abi::encode(&Op::TellAskers { vote: id.clone() }),
        );
    }
    Ok(())
}

/// A relation that stands is told once, so a notice that has something else to say now is taken back
/// first. Those that say what they said stay.
pub(crate) fn tell(ctx: &ExecCtx, id: &Vec<u8>) -> Result<(), Error> {
    let (stay, moved): (Vec<_>, Vec<_>) = of(ctx, id)?
        .into_iter()
        .partition(|(_, asker)| asker.is_told());
    let who_hears = |askers: &[(Place, Asker)]| -> Vec<AccountNumber> {
        let hears = askers.iter().filter(|(_, asker)| asker.notice().is_some());
        hears.map(|((_, account), _)| *account).collect()
    };
    let says = |actor: Actor, to: &[AccountNumber]| {
        let told = (Reason::Result, Strength::Alert);
        report(ctx, (ASK, id.as_slice()), actor, told, to)
    };
    let itself = Actor::Program(ctx.env().program.clone());
    let mut hear = who_hears(&stay);
    if moved.iter().any(|(_, asker)| asker.told.is_some()) {
        says(itself.clone(), &hear)?;
    }
    let anew = who_hears(&moved);
    if !anew.is_empty() {
        hear.extend(anew);
        hear.sort_unstable();
        let mut ended_by = moved.iter().filter_map(|(_, asker)| asker.notice()?.by());
        says(ended_by.next().map_or(itself, Actor::Account), &hear)?;
    }
    for (place, asker) in moved {
        let told = asker.notice().cloned();
        ASKERS.put(ctx, &place, &Asker { told, ..asker });
    }
    Ok(())
}

/// Where they said what they asked from, the notice is under nothing: a list opens the item it keeps a
/// notice under and not the notice's link, so under the vote it would lead away from there.
pub(crate) fn words(
    ctx: &QueryCtx,
    id: &[u8],
    whose: AccountNumber,
) -> Result<Option<Words>, Error> {
    let Some(asker) = ASKERS.get(ctx, &(id.to_vec(), whose))? else {
        return Ok(None);
    };
    let Asker {
        what,
        from,
        told: Some(told),
        ..
    } = asker
    else {
        return Ok(None);
    };
    let nothing_came = format!("Nothing changed. You asked: {what}");
    let (title, body) = match told {
        Came::Approved(Some(by)) => {
            let by = ctx.called(by)?;
            (format!("{by} approved what you asked for"), what.clone())
        }
        Came::Approved(None) => ("What you asked for was approved".to_owned(), what.clone()),
        Came::LeftOut => return Ok(None),
        Came::Declined(by) => {
            let by = ctx.called(by)?;
            (format!("{by} declined what you asked for"), nothing_came)
        }
        Came::DoneMeanwhile => (
            "What you asked for is done already".to_owned(),
            what.clone(),
        ),
        Came::Replaced(_) => (
            "Something newer took the place of what you asked for".to_owned(),
            format!("You asked: {what}"),
        ),
        Came::Void(why) => (
            "What you asked for can't be approved any more".to_owned(),
            format!("{nothing_came}\n{why}"),
        ),
    };
    let item = [OBJECT.to_owned(), abi::hex(id)];
    let words = Words::of(&ctx.env().program, &item, what, title, body);
    Ok(Some(match from {
        None => words,
        Some(from) => Words {
            link: Some(from),
            filed: None,
            ..words
        },
    }))
}
