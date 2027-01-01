//! What a program may do on a computer, in words: what its code asks for beyond what the network lets it,
//! what the vote for that lets, and the placement a computer's owner is asked for.
use ::program::requires::StatedHalo;
use ::program::{Error, QueryCtx};
use abi::AccountNumber;

use crate::given::{self, placing_within, with_all_that_opens};
use crate::{Callers, Capability, Given, Grants, Op, Open, Permitted, ask, listed};

/// Whether an `Op::Place` says `power` by name. The others come with every one of them, unsaid but for its
/// card: a network from before `Op::PlaceWithin` asked no owner for them.
pub fn named_by_place(power: Capability) -> bool {
    !matches!(
        power,
        Capability::Submit | Capability::Lane | Capability::Abroad | Capability::Upload
    )
}

pub fn asks_to(grant: Capability) -> &'static str {
    match grant {
        Capability::Http => "Call out to the web",
        Capability::Secrets => "Keep its keys sealed on that computer",
        Capability::Process => {
            "Run commands in a sandbox there, which can use the internet and the network it is on"
        }
        Capability::Workdir => "Keep a folder of its own",
        Capability::Submit => "Write to the workspace, signed as that computer",
        Capability::Lane => "Connect to other computers, and take connections from them",
        Capability::Abroad => {
            "Connect to computers outside this workspace, which learn that computer's internet address"
        }
        Capability::Upload => {
            "Put files from there on this workspace, where everyone in it can read them"
        }
        Capability::Confined => {
            "Run commands that open only the folders its owner names, and can use the network it is on"
        }
        Capability::Shell => "Run any command as the person who opened the app there",
        Capability::Screen => "See the screen",
        Capability::Input => "Move the mouse and type",
        Capability::Loopback => "Call the servers that listen only inside that computer",
        Capability::Command => "Start the commands a person approved for it there",
        Capability::Counts => {
            "See what each other program there asked of it, how often and how long that took"
        }
        Capability::Other(_) => "Do something too new to name here",
    }
}

/// The op that lets `program` do on computers what its code states, over what it may do as things stand
/// (`Query::Permits`); none where nothing is missing. As at founding, the first vote leaves out
/// optional powers only an owner can offer.
pub fn lacking(program: &str, stated: StatedHalo, stands: Option<Permitted>) -> Option<Op> {
    let unlisted = stands.is_none();
    let stands = stands.unwrap_or_default();
    let row = stands.grants;
    let kept = row.grants.iter().chain(&stated.grants);
    let held: Vec<Capability> = kept.chain(&stands.optional).copied().collect();
    let add = Grants {
        grants: unheld(&row.grants, stated.grants),
        targets: unheld(&row.targets, stated.targets),
    };
    let mut optional = unheld(&held, stated.optional);
    if unlisted {
        optional.retain(|power| !power.is_its_owners_alone());
    }
    let has_all = add == Grants::default() && optional.is_empty();
    let lacks_some = unlisted || !has_all;
    lacks_some.then(|| Op::Permit {
        program: program.to_owned(),
        add,
        optional,
    })
}

/// `Op::Place` for the computer whose key is `node`, as whoever asks its owner for it writes it.
fn placing_by_names(node: &str, program: &str, does: &[Capability], callers: &Callers) -> String {
    let does: Vec<&str> = does.iter().map(|power| power.as_str()).collect();
    let callers = callers.said();
    format!(
        r#"{{"place":{{"node":"{node}","program":"{program}","does":{does:?},"callers":{callers}}}}}"#
    )
}

impl Callers {
    pub(crate) fn said(&self) -> String {
        match self {
            Callers::Everyone => r#""everyone""#.to_owned(),
            Callers::Named(accounts) => format!(r#"{{"named":{accounts:?}}}"#),
        }
    }
}

/// A placement that a computer's owner is asked for, whichever op their network's halo takes it as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placing {
    pub node: Vec<u8>,
    pub program: String,
    /// All it is to do there, as far as that op says it.
    pub gives: Given,
    pub callers: Callers,
    /// It goes as `Op::PlaceWithin`; to a halo from before that, by its powers' names (`Op::Place`).
    pub is_whole: bool,
}

impl From<Placing> for Op {
    fn from(placing: Placing) -> Op {
        let Placing {
            node,
            program,
            gives,
            callers,
            is_whole,
        } = placing;
        match is_whole {
            true => Op::PlaceWithin {
                node,
                program,
                gives: Open::of(&gives),
                callers,
            },
            false => Op::Place {
                node,
                program,
                does: gives.powers,
                callers,
            },
        }
    }
}

impl Permitted {
    /// What the owner gave it on the computer the question named, or what putting it there takes.
    pub fn gives(&self) -> Option<Given> {
        self.given.0.as_ref().and_then(Open::read)
    }

    /// All that the network lets it do, where a computer's owner gives it that.
    pub fn may(&self) -> Given {
        Given {
            powers: [&self.grants.grants[..], &self.optional].concat(),
            targets: self.grants.targets.clone(),
            ..Given::default()
        }
    }

    /// The placement that has `program` do there all this names and `beside`, and answer `callers`: by its
    /// powers' names alone where the network's halo tells no more. `beside` is all that the computer would
    /// open (`given::with_all_that_opens`), or halo refuses the op with the rest of it.
    pub fn placing(
        &self,
        node: Vec<u8>,
        program: String,
        beside: &Given,
        callers: Callers,
    ) -> Placing {
        let given = self.gives();
        let is_whole = given.is_some();
        let gives = given.map_or_else(
            || {
                let named = beside.powers.iter().copied();
                let named = named.filter(|power| named_by_place(*power)).collect();
                given::powers(&[self.does.clone(), unheld(&self.does, named)].concat())
            },
            |given| given::with(given, beside),
        );
        Placing {
            node,
            program,
            gives,
            callers,
            is_whole,
        }
    }
}

/// The op that puts `program` on `node`, or has one that stands there do `beside` what it does, and answer
/// `callers` too. It names all the program does there, since that is what the owner lets them do.
pub fn placing(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
    beside: &Given,
    callers: Callers,
) -> Result<Op, Error> {
    let stands = permitted(ctx, program, Some(node))?.unwrap_or_default();
    let there = listed(ctx, node)?;
    let beside = match there.is_some_and(|there| there.holds_each_to_its_own()) {
        true => beside.clone(),
        false => with_all_that_opens(beside.clone()),
    };
    let placing = stands.placing(node.to_vec(), program.to_owned(), &beside, callers);
    Ok(placing.into())
}

/// That op as text, for a program that turns `caller` away there to ask its owner for: `beside` is what the
/// call turned away needs and the program may not do there yet.
pub fn letting_in(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
    beside: &Given,
    caller: AccountNumber,
) -> Result<String, Error> {
    let callers = Callers::Named(vec![caller]);
    Ok(placing(ctx, node, program, beside, callers)?.written())
}

impl Op {
    /// A placement as whoever asks a computer's owner for it writes it, and the name of any other op.
    pub fn written(&self) -> String {
        match self {
            Op::Place {
                node,
                program,
                does,
                callers,
            } => placing_by_names(&abi::hex(node), program, does, callers),
            Op::PlaceWithin {
                node,
                program,
                gives,
                callers,
            } => {
                let gives = gives.read().unwrap_or_default();
                placing_within(&abi::hex(node), program, &gives, callers)
            }
            other => format!("{other:?}"),
        }
    }
}

/// `Op::Permit` for what of `needs` the vote lets `program` ask for on no computer yet, as whoever asks the
/// validators for it writes it; none where nothing is left out.
pub fn offering(
    ctx: &QueryCtx,
    program: &str,
    needs: &[Capability],
) -> Result<Option<String>, Error> {
    let stands = permitted(ctx, program, None)?.unwrap_or_default();
    let lets = [stands.grants.grants, stands.optional].concat();
    let lacks = unheld(&lets, needs.to_vec());
    let optional: Vec<&str> = lacks.iter().map(|power| power.as_str()).collect();
    Ok((!optional.is_empty()).then(|| {
        format!(
            r#"{{"permit":{{"program":"{program}","add":{{"grants":[],"targets":[]}},"optional":{optional:?}}}}}"#
        )
    }))
}

/// What `program` was given on `node`. None where it stands on none, or where this network's halo is from
/// before an owner gave it part by part.
pub fn given_there(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Option<Given>, Error> {
    let there = permitted(ctx, program, Some(node))?.filter(|there| there.placed);
    Ok(there.and_then(|there| there.gives()))
}

fn permitted(
    ctx: &QueryCtx,
    program: &str,
    node: Option<&[u8]>,
) -> Result<Option<Permitted>, Error> {
    let told = ctx.ask_role(ask::Permits {
        programs: vec![program.to_owned()],
        node: node.map(<[u8]>::to_vec),
    })?;
    Ok(told.into_iter().flatten().find_map(|stands| stands.read()))
}

/// Whether what a program's new code lacks stays out of the vote that brings that code. A program that
/// may run on computers may be on some already, and their owners let it have each new power there, apart
/// from any update. One that may run on none runs on none, so the vote brings what it needs with its code.
pub fn waits_for_owners(stands: Option<&Permitted>, lacks: Option<&Op>) -> bool {
    stands.is_some() && lacks.is_some_and(asks_an_owner)
}

/// Whether `op` lets a program newly do something on a computer or as it, which its owner says.
pub fn asks_an_owner(op: &Op) -> bool {
    match op {
        Op::Permit { add, optional, .. } => *add != Grants::default() || !optional.is_empty(),
        _ => false,
    }
}

/// Each of `stated` that `held` has not, once.
pub fn unheld<T: PartialEq>(held: &[T], stated: Vec<T>) -> Vec<T> {
    let mut lacking = Vec::new();
    for each in stated {
        let known = held.contains(&each) || lacking.contains(&each);
        if !known {
            lacking.push(each);
        }
    }
    lacking
}

/// What the vote for a `Permit` lets the program do, a sentence for each part of it; none for any other
/// op, and for one that lets it do what this code has no word for, since nobody can agree to what is not
/// said.
pub fn allows(op: &Op) -> Option<Vec<String>> {
    let Op::Permit {
        program,
        add,
        optional,
    } = op
    else {
        return None;
    };
    let runs = runs_on_nodes(program, add)?;
    let offered = said(optional)?;
    let offered = (!optional.is_empty())
        .then(|| format!("Let {program}, on a computer whose owner also allows it, {offered}"));
    let adds_nothing_needed = *add == Grants::default();
    let runs = (!adds_nothing_needed || offered.is_none()).then_some(runs);
    Some(runs.into_iter().chain(offered).collect())
}

fn runs_on_nodes(program: &str, add: &Grants) -> Option<String> {
    let there = match add.grants.is_empty() {
        true => String::new(),
        false => format!(" and there {}", said(&add.grants)?),
    };
    let targets = match add.targets.is_empty() {
        true => String::new(),
        false => format!(
            "; it also writes to {}, signed as that computer",
            add.targets.join(", ")
        ),
    };
    Some(format!("Let {program} run on computers{there}{targets}"))
}

/// What the grants let a program do, or none where one of them has no word here.
fn said(grants: &[Capability]) -> Option<String> {
    let has_no_word = |grant: &Capability| matches!(grant, Capability::Other(_));
    let each = grants.iter().map(|grant| asks_to(*grant).to_lowercase());
    let each = each.collect::<Vec<_>>().join(", ");
    (!grants.iter().any(has_no_word)).then_some(each)
}
