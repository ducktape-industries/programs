//! How a vote starts on this network: valset asks its validators' people or, where the valset or the
//! programs that runs is from before this page, each of them votes on it by a press (README).
use programs_contract::{Op as Programs, Step};
use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use updates_contract::{Brought, Op as Updates};
use valset_contract::{Motion, Op as Valset};
use view::bulk;
use view::methods::{BulkStep, Bulked};
use view::prelude::*;
use vote_view::Undone;
use vote_view::open::{self, Counted, Vote};

use crate::{Busy, Went};

pub const NEEDS_A_VOICE: &str = "This network cannot send its validators' people a request for this yet, so only one of them can start a vote, on this page.";
pub const RULES_FIRST: &str = "It goes only together with others, and this network's rules are from before one press could send several changes. Its validators begin newer rules under Network settings first.";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Voting {
    #[default]
    Asks,
    Here(Here),
}

/// `first` is what has to be updated before valset can ask, and `voices` the validators the reader
/// votes for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Here {
    pub first: Vec<String>,
    pub voices: Vec<Vec<u8>>,
}

pub async fn read(
    host: &Host,
    reader: &Reader,
    valset_asks: bool,
    programs_takes_sets: bool,
) -> Result<Voting, Error> {
    let runs = [
        (valset_contract::PROGRAM, valset_asks),
        (programs_contract::PROGRAM, programs_takes_sets),
    ];
    let older = runs.into_iter().filter(|(_, is_new_enough)| !is_new_enough);
    let first: Vec<String> = older.map(|(program, _)| program.to_owned()).collect();
    if first.is_empty() {
        return Ok(Voting::Asks);
    }
    Ok(Voting::Here(Here {
        first,
        voices: schedule_view::voices(host, reader).await?,
    }))
}

impl Voting {
    pub fn here(&self) -> Option<&Here> {
        match self {
            Self::Asks => None,
            Self::Here(here) => Some(here),
        }
    }

    /// The way a press of `busy` votes here, none where valset asks for it: a set of changes waits for
    /// both programs, and a press that brings none for valset alone.
    pub fn casts(&self, busy: Busy) -> Option<&Here> {
        let brings_no_set = matches!(
            busy,
            Busy::AskingForTheCore | Busy::TakingBack | Busy::Allowing
        );
        self.here()
            .filter(|here| here.valset_is_older() || !brings_no_set)
    }

    /// Whether `vote` is one that a press here casts, and nobody was asked for.
    pub fn is_cast_here(&self, vote: &Vote) -> bool {
        let is_unasked = vote.request.is_none();
        self.here().is_some_and(|here| {
            is_unasked && (here.valset_is_older() || vote.motions().iter().any(changes_programs))
        })
    }

    /// Whether `vote` still waits for the reader's own press here.
    pub fn waits_for_the_reader(&self, vote: &Vote) -> bool {
        self.here().is_some_and(|here| {
            let has_a_say = !here.voices.is_empty();
            has_a_say && self.is_cast_here(vote) && !vote.has_every_vote_of(&here.voices)
        })
    }
}

impl Here {
    fn valset_is_older(&self) -> bool {
        self.first
            .iter()
            .any(|first| first == valset_contract::PROGRAM)
    }
}

fn changes_programs(motion: &Motion) -> bool {
    matches!(motion, Motion::Role { role, .. } if role == abi::role::PROGRAMS)
}

/// A vote for one thing, and the code it puts under a name where it does.
struct Apart {
    motion: Motion,
    brings: Option<Brought>,
}

/// What `motion` carries, each a vote that a valset and a programs from before sets take.
fn apart(motion: &Motion) -> Vec<Apart> {
    let each = open::motions(motion).into_iter();
    each.flat_map(|motion| match steps(&motion) {
        Some(set) => set,
        None => vec![Apart {
            motion,
            brings: None,
        }],
    })
    .collect()
}

fn steps(motion: &Motion) -> Option<Vec<Apart>> {
    let Motion::Role { role, op } = motion else {
        return None;
    };
    let op = abi::decode(op)
        .ok()
        .filter(|_| role == abi::role::PROGRAMS)?;
    let Programs::ScheduleTogether { blocks, changes } = op else {
        return None;
    };
    let each = changes.into_iter().map(|step| {
        let Step {
            change, expected, ..
        } = step;
        let brings = change.lands().zip(change.code());
        let brings = brings.map(|(program, code)| Brought {
            program: program.to_owned(),
            code,
        });
        let alone = Programs::ScheduleOverIn {
            blocks,
            change,
            expected,
        };
        Apart {
            motion: Motion::Role {
                role: role.clone(),
                op: abi::encode(&alone),
            },
            brings,
        }
    });
    Some(each.collect())
}

fn step(program: &str, body: Vec<u8>) -> BulkStep {
    BulkStep {
        target: program.to_owned(),
        body,
        fills: Vec::new(),
    }
}

/// The op that undoes the votes beside it where they would schedule only some of what they bring.
fn closing(votes: &[Apart], counted: &Counted, voices: &[Vec<u8>]) -> Option<BulkStep> {
    let bringing = votes.iter().filter(|vote| vote.brings.is_some());
    let mut each = bringing.clone();
    let passes = each.all(|vote| counted.passes_with(voices, &vote.motion));
    let changes: Vec<Brought> = bringing.filter_map(|vote| vote.brings.clone()).collect();
    let whole = Updates::WholeNow { changes, passes };
    let is_needed = votes.iter().any(|vote| vote.brings.is_some());
    is_needed.then(|| step(updates_contract::PROGRAM, abi::encode(&whole)))
}

/// Casts the reader's votes for all that `motion` carries and they have not voted for yet, kept whole
/// or not at all.
pub async fn cast(host: &Host, here: &Here, bulks: bool, motion: &Motion) -> Result<Went, Error> {
    if here.voices.is_empty() {
        return Ok(Went::Refused(vec![NEEDS_A_VOICE.to_owned()]));
    }
    let counted = open::counted(host).await?;
    let votes = apart(motion);
    let left = votes.iter();
    let left = left.filter(|vote| !counted.has_every_vote_of(&here.voices, &vote.motion));
    let left = left.map(|vote| {
        let vote = Valset::Vote(vote.motion.clone());
        step(valset_contract::PROGRAM, abi::encode(&vote))
    });
    let mut left: Vec<BulkStep> = left.collect();
    if left.is_empty() {
        return Ok(Went::Through);
    }
    match bulks {
        true => left.extend(closing(&votes, &counted, &here.voices)),
        false if left.len() > 1 => return Ok(Went::Refused(vec![RULES_FIRST.to_owned()])),
        false => {}
    }
    let sent = bulk::send(host, left).await.map(Bulked::submitted);
    let undone: Vec<Undone> = Undone::of(&sent).into_iter().collect();
    Ok(undone.into())
}
