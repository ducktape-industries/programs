//! Where the files' contents are as blobs lists it, what each storage's program says of its place, and what the reader
//! could add or has asked for.
use abi::role;
use abi::stowed::{Amount, Stowage};
use blobs_contract::Op;
use blobs_contract::storage::{Label, Storage, Stowing};
use halo_role::Capability;
use storage_words::{Form, Place};
use validators_role::{Motion, Part};
use vote_view::open::{Open, Vote, of_a_role};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) copies: u32,
    pub(crate) stowing: Option<Stowing>,
    pub(crate) each: Vec<Listed>,
    /// Each program that offers a kind of storage, and what the kind is called.
    pub(crate) titles: Vec<(String, String)>,
    /// Those of them that say how one is added.
    pub(crate) kinds: Vec<Kind>,
    /// The programs that would lose the files with the network's first storage.
    pub(crate) readers: Vec<String>,
    /// The reader's computers.
    pub(crate) mine: Vec<Own>,
    /// Whether somebody is asked for a change a page of this view starts.
    pub(crate) asks_somebody: bool,
    /// Whether the reader is one of them.
    pub(crate) is_asked: bool,
}

/// A storage of the list, and what its program says of its place, none where that did not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    pub(crate) storage: Storage,
    pub(crate) stopped: Option<String>,
    pub(crate) form: Option<Form>,
    pub(crate) place: Option<Place>,
}

/// A kind of storage the network can add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kind {
    pub(crate) program: String,
    pub(crate) form: Form,
    /// The network has yet to let its code do what that needs on a computer, which Software asks for.
    pub(crate) waits: bool,
    pub(crate) there: Vec<There>,
}

/// How a kind's program stands on one of the reader's computers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct There {
    pub(crate) key: Vec<u8>,
    pub(crate) place: Option<Place>,
    pub(crate) runs: bool,
    /// All it does there once its owner puts it there or lets it do more; none where nothing is left to say yes to.
    pub(crate) placing: Option<Vec<Capability>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Own {
    pub(crate) key: Vec<u8>,
    /// The key of the node beside it, where that is another.
    pub(crate) beside: Option<Vec<u8>>,
    /// What it is called, where no other of theirs goes by that.
    pub(crate) name: Option<String>,
    pub(crate) validates: bool,
}

/// A storage the network has yet to list: its vote is open, or everybody declined it and its place still stands as the
/// reader set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Wanted<'a> {
    pub(crate) storage: Storage,
    pub(crate) vote: &'a Vote,
    pub(crate) was_declined: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Doing {
    Stopped(String),
    Taking,
    Giving,
    Full,
    Unknown,
}

impl Doing {
    pub(crate) fn is_stopped(&self) -> bool {
        matches!(self, Doing::Stopped(_))
    }
}

impl Own {
    pub(crate) fn is(&self, key: &[u8]) -> bool {
        self.key == key || self.beside.as_deref() == Some(key)
    }
}

fn plus(one: Amount, other: Amount) -> Amount {
    Amount {
        blobs: one.blobs + other.blobs,
        bytes: one.bytes + other.bytes,
    }
}

fn past(one: Amount, other: Amount) -> Amount {
    Amount {
        blobs: one.blobs.saturating_sub(other.blobs),
        bytes: one.bytes.saturating_sub(other.bytes),
    }
}

pub(crate) fn has(stowage: &Stowage, label: &Label) -> Amount {
    stowage.at(label).map(|at| at.has).unwrap_or_default()
}

pub(crate) fn lacks(stowage: &Stowage, label: &Label) -> Amount {
    past(plus(stowage.here, stowage.gone), has(stowage, label))
}

impl Kept {
    pub(crate) fn named(&self, name: &str) -> Option<&Listed> {
        self.each.iter().find(|listed| listed.storage.name == name)
    }

    pub(crate) fn title<'a>(&'a self, program: &'a str) -> &'a str {
        let mut titles = self.titles.iter();
        let offered = titles.find(|(offering, _)| offering == program);
        offered.map_or(program, |(_, title)| title.as_str())
    }

    /// The reader's computer that `key` is of, its node's too.
    pub(crate) fn own(&self, key: &[u8]) -> Option<&Own> {
        self.mine.iter().find(|own| own.is(key))
    }

    /// Whether every file of the network is counted: those from before its first storage are looked at a page at a time.
    pub(crate) fn counted(&self) -> bool {
        !matches!(self.stowing, Some(Stowing::Past { .. }))
    }

    pub(crate) fn doing(&self, listed: &Listed, stowage: Option<&Stowage>) -> Doing {
        let label = &listed.storage.label;
        let at = stowage.and_then(|now| now.at(label));
        let silent = at.and_then(|at| at.unanswered);
        if let Some(why) = listed.stopped.clone().or(silent) {
            return Doing::Stopped(why);
        }
        let Some(stowage) = stowage else {
            return Doing::Unknown;
        };
        let gives_back = (self.copies == 0) & (stowage.gone.blobs > 0);
        let has_all = self.counted() & (lacks(stowage, label).blobs == 0);
        match (gives_back, has_all) {
            (true, _) => Doing::Giving,
            (false, true) => Doing::Full,
            (false, false) => Doing::Taking,
        }
    }

    /// Another storage that has every file, so taking this one out loses none.
    pub(crate) fn stands_in(&self, name: &str, stowage: &Stowage) -> Option<&Listed> {
        let others = self.each.iter().filter(|other| other.storage.name != name);
        let mut full = others.filter(|other| self.doing(other, Some(stowage)) == Doing::Full);
        full.next()
    }

    /// The most that only this storage may have: what is not on this node's disk and no other storage told it to have.
    pub(crate) fn alone(&self, name: &str, stowage: &Stowage) -> Amount {
        let others = self.each.iter().filter(|other| other.storage.name != name);
        let lacked = others.map(|other| lacks(stowage, &other.storage.label));
        let each = lacked.chain([stowage.gone]);
        each.min_by_key(|lacked| lacked.bytes).unwrap_or_default()
    }

    /// How many storages are left once one is taken out.
    pub(crate) fn left(&self) -> u32 {
        self.each.len().saturating_sub(1) as u32
    }

    /// Takes `name` off the list, and lowers the rule where fewer storages are left than it wants, after that, so no
    /// file is deleted on the word of the one that leaves.
    pub(crate) fn taking_out(&self, name: &str) -> Option<Motion> {
        let copies = self.left();
        let fewer = (self.copies > copies).then_some(Op::Copies { copies });
        let out = Op::Unlist { name: name.into() };
        motion([out].into_iter().chain(fewer))
    }

    /// The storages the network has yet to list. One it lists by now came there by another vote, and one that was asked for
    /// anew is shown once, as the open vote it is.
    pub(crate) fn wanted<'a>(&self, open: &'a Open, reader: Option<u64>) -> Vec<Wanted<'a>> {
        let asked = open.votes.iter();
        let mut wanted: Vec<Wanted> = asked.flat_map(|vote| wanted_by(vote, false)).collect();
        for declined in open.declined.iter().flat_map(|vote| wanted_by(vote, true)) {
            let label = declined.storage.label;
            let is_asked_anew = wanted.iter().any(|open| open.storage.label == label);
            if self.is_of(&declined.storage, reader) & !is_asked_anew {
                wanted.push(declined);
            }
        }
        let listed: Vec<Label> = self.each.iter().map(|each| each.storage.label).collect();
        wanted.retain(|wanted| !listed.contains(&wanted.storage.label));
        wanted
    }

    /// Whether `reader` asked for `wanted`: the place it names on a computer of theirs stands as they set it.
    fn is_of(&self, wanted: &Storage, reader: Option<u64>) -> bool {
        let mut kinds = self.kinds.iter();
        let kind = kinds.find(|kind| kind.program == wanted.program);
        let there = kind.and_then(|kind| kind.on(&wanted.node));
        let place = there.and_then(|there| there.place.as_ref());
        place.is_some_and(|place| (Some(place.by), place.label) == (reader, Some(wanted.label)))
    }

    /// Whether a storage has `name`, or is to have it once its vote passes. The network keeps one of a name, so listing a
    /// second would take the first off the list, with nobody told.
    pub(crate) fn has_a_storage_named(&self, name: &str, open: &Open) -> bool {
        let mut asked = open.votes.iter().flat_map(|vote| wanted_by(vote, false));
        self.named(name).is_some() || asked.any(|asked| asked.storage.name == name)
    }

    /// The reader's computers on which `kind` keeps nothing yet: one has one place of each. One the network is asked to
    /// list has its files there as that says, so it is taken too.
    pub(crate) fn free<'a>(&self, kind: &'a Kind, open: &Open) -> Vec<&'a There> {
        let listed = self.each.iter().map(|each| each.storage.clone());
        let asked = open.votes.iter().flat_map(|vote| wanted_by(vote, false));
        let taken = listed.chain(asked.map(|asked| asked.storage));
        let taken = taken.filter(|storage| storage.program == kind.program);
        let taken: Vec<Vec<u8>> = taken.map(|storage| storage.node).collect();
        let free = kind
            .there
            .iter()
            .filter(|there| !taken.contains(&there.key));
        free.collect()
    }
}

impl Kind {
    pub(crate) fn on(&self, key: &[u8]) -> Option<&There> {
        self.there.iter().find(|there| there.key == key)
    }

    /// The reader's computers it runs on and keeps nothing on.
    pub(crate) fn idle(&self) -> Vec<&There> {
        let idle = self.there.iter();
        idle.filter(|there| there.runs & there.place.is_none())
            .collect()
    }
}

/// The ops of `blobs` as the one motion they are approved as.
pub(crate) fn motion(ops: impl IntoIterator<Item = Op>) -> Option<Motion> {
    let parts = ops
        .into_iter()
        .map(|op| of_a_role(role::BLOBS, abi::encode(&op)));
    updating::motion_of(parts.collect::<Vec<Part>>())
}

/// What a vote does to where files are kept.
pub(crate) fn does(vote: &Vote) -> Vec<Op> {
    let of_blobs = |motion: Motion| match motion {
        Motion::Role { role, op } if role == role::BLOBS => abi::decode(&op).ok(),
        _ => None,
    };
    vote.motions().into_iter().filter_map(of_blobs).collect()
}

/// When validators delete a file once `vote` passed, none where it leaves that as it is.
pub(crate) fn rules(vote: &Vote) -> Option<u32> {
    does(vote).into_iter().find_map(|op| match op {
        Op::Copies { copies } => Some(copies),
        _ => None,
    })
}

fn wanted_by(vote: &Vote, was_declined: bool) -> Vec<Wanted<'_>> {
    let listing = does(vote).into_iter().filter_map(|op| match op {
        Op::List { storage } => Some(storage),
        _ => None,
    });
    let wanted = listing.map(|storage| Wanted {
        storage,
        vote,
        was_declined,
    });
    wanted.collect()
}
