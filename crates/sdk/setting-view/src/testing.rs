//! A network of votes for the tests of a setting's screen: its validators, one of them the reader's, who agreed to what, and
//! what a press asks for.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Open;
use identity_role::{Contract as Identity, Ground, Kind, Known, Profile, Reference, mock};
use validators_role::{
    Contract as Validators, Motion, Op, PageResponse, Part, Query as Ask, Reply, Request,
    VoteStands, Voter, WhichVotes,
};
use view::design;
use view::methods::{HostSession, Query, Session, Submit};
use view::testing::{TestAppContext, applied};
use vote_view::open;

pub const READER: u64 = 21;
const HEIGHT: u64 = 10;
const COMPUTERS: u64 = 1000;

pub type Held = Rc<RefCell<Votes>>;

/// The votes that are open. The first validator is the reader's, where they have an account, and each other one a person's
/// of its own.
#[derive(Clone, Debug)]
pub struct Votes {
    pub account: Option<u64>,
    pub validators: usize,
    pub needed: usize,
    pub open: Vec<Cast>,
    /// Who agreed ahead to whatever the reader asks of them.
    pub agreed: Vec<u64>,
    /// Who said no to all the reader asked of them.
    pub declined: Vec<u64>,
    /// The accounts of the programs a test asks about.
    pub programs: Vec<(&'static str, u64)>,
    /// What the computers a test asks about are called, by their keys.
    pub computers: Vec<(Vec<u8>, &'static str)>,
}

/// One vote: which validators agreed, by their place, and whose answers are waited on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cast {
    pub motion: Motion,
    pub voters: Vec<usize>,
    pub waits_on: Vec<u64>,
}

impl Votes {
    pub fn alone() -> Self {
        Self {
            account: Some(READER),
            validators: 1,
            needed: 1,
            open: Vec::new(),
            agreed: Vec::new(),
            declined: Vec::new(),
            programs: Vec::new(),
            computers: Vec::new(),
        }
    }

    pub fn of_five() -> Self {
        Self {
            validators: 5,
            needed: 4,
            ..Self::alone()
        }
    }

    /// A vote the second validator's person cast, with the reader's answer waited on.
    pub fn waits_for(motion: Motion) -> Self {
        let cast = Cast {
            motion,
            voters: vec![1],
            waits_on: vec![READER],
        };
        Self {
            open: vec![cast],
            ..Self::of_five()
        }
    }

    fn asks(&mut self, motion: Motion) {
        self.open.retain(|cast| cast.motion != motion);
        let waits_on = (0..self.validators).map(person).collect();
        self.open.push(Cast {
            motion,
            voters: Vec::new(),
            waits_on,
        });
    }

    /// What the validators' role answers of the votes.
    pub fn validators(&self, query: &Ask) -> Reply {
        match query {
            Ask::Votes {
                of: WhichVotes::Open,
                ..
            } => {
                let declined = &self.declined;
                let open = self.open.iter();
                let open = open.map(|cast| Open::of(&cast.stands(declined)));
                Reply::Votes {
                    needed: self.needed as u64,
                    page: page(open.collect()),
                }
            }
            Ask::Voters => {
                let voters = (0..self.validators).map(|validator| {
                    Open::of(&Voter {
                        key: key(validator),
                        computer: Some(person(validator)),
                        votes: Some(person(validator)),
                    })
                });
                Reply::Voters(voters.collect())
            }
            other => {
                panic!("a setting's screen asks of the validators only their votes: {other:?}")
            }
        }
    }

    /// The account of a computer by one of its keys, numbered from `COMPUTERS` on.
    fn computer(&self, named: &Reference) -> Option<Known> {
        let mut computers = self.computers.iter().zip(COMPUTERS..);
        let ((_, name), number) =
            computers.find(|((key, _), _)| *named == Reference::Key(key.clone()))?;
        Some(Known::from(Profile {
            number,
            name: (*name).to_owned(),
            kind: Kind::User,
        }))
    }

    pub fn identity(&self, query: &identity_role::Query) -> identity_role::Reply {
        use identity_role::{Query as Ask, Reply};
        let programs = self.programs.iter().map(|(program, number)| {
            Known::from(Profile {
                number: *number,
                name: (*program).to_owned(),
                kind: Kind::System((*program).to_owned()),
            })
        });
        let programs: Vec<Known> = programs.collect();
        let answer = match query {
            Ask::ActsAs { among, on } => {
                let agreed = matches!(on, Ground::Agreed(READER));
                let among = among.iter().copied().filter(|_| agreed);
                let agreed = among.filter(|account| self.agreed.contains(account));
                Some(Reply::MayActFor(agreed.collect()))
            }
            Ask::Who { are } if matches!(are.as_slice(), [Reference::Program(_)]) => {
                mock::found(&programs, query)
            }
            Ask::Who { are } if matches!(are.as_slice(), [Reference::Key(_), ..]) => {
                let known = are
                    .iter()
                    .map(|named| self.computer(named).as_ref().map(Open::of));
                Some(Reply::Known(known.collect()))
            }
            query => mock::people(|number| format!("person-{number}"), query),
        };
        answer
            .unwrap_or_else(|| panic!("a setting's screen asks identity only who votes: {query:?}"))
    }
}

impl Cast {
    fn stands(&self, declined: &[u64]) -> VoteStands {
        let id = design::unhex(&open::id(&abi::encode(&self.motion)));
        let asked = self.waits_on.iter().copied();
        let (declined, waits_on) = asked.partition(|account| declined.contains(account));
        let request = Request {
            by: READER,
            note: String::new(),
            waits_on,
            declined,
        };
        VoteStands {
            id: id.expect("a vote's id is hex"),
            motion: Some(Open::of(&self.motion)),
            voters: self.voters.iter().copied().map(key).collect(),
            from: None,
            asked: (!self.waits_on.is_empty()).then_some(request),
            passed: None,
        }
    }
}

fn person(validator: usize) -> u64 {
    match validator {
        0 => READER,
        other => other as u64 + 1,
    }
}

pub fn key(validator: usize) -> Vec<u8> {
    vec![validator as u8 + 1; 32]
}

pub fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: HEIGHT,
        items,
        next: None,
    }
}

/// One op a role's program is sent, as a part of a vote and as a vote of its own.
pub fn part(role: &str, op: Vec<u8>) -> Part {
    open::of_a_role(role, op)
}

/// The host answers for these votes from now on, and takes what a press asks for.
pub fn answers(cx: &TestAppContext, votes: Votes) -> Held {
    let held = Rc::new(RefCell::new(votes));
    let votes = held.clone();
    cx.host()
        .handle::<Query<Validators>>(move |query| Ok(votes.borrow().validators(&query)));
    let votes = held.clone();
    cx.host()
        .handle::<Query<Identity>>(move |query| Ok(votes.borrow().identity(&query)));
    cx.host()
        .handle::<Query<approvals_trait::Asked>>(|_| Ok(approvals_trait::Reply::Open(None)));
    let votes = held.clone();
    cx.host().handle::<Submit<Validators>>(move |op| {
        let Op::Propose { motion, .. } = op else {
            panic!("the page asks for votes and casts none: {op:?}")
        };
        votes.borrow_mut().asks(motion);
        Ok(applied(Vec::new()))
    });
    held
}

/// Whoever `held` says reads now.
pub fn seated(cx: &mut TestAppContext, held: &Held) {
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: "wasabi#725bcad1".into(),
        signer: "ab".into(),
        account: held.borrow().account,
        ..Session::default()
    });
    cx.run_until_parked();
}

/// Enough validators agree to `motion`, and the block that carries the last vote does what `does` does.
pub fn passes(cx: &mut TestAppContext, held: &Held, motion: &Motion, does: impl FnOnce()) {
    let mut votes = held.borrow_mut();
    let stood = votes.open.len();
    votes.open.retain(|cast| cast.motion != *motion);
    assert_eq!(votes.open.len() + 1, stood, "no such vote is open");
    drop(votes);
    does();
    cx.host().landed();
    cx.run_until_parked();
}

/// The motions the presses of the page asked for.
pub fn asked(cx: &TestAppContext) -> Vec<Motion> {
    let sent = cx.host().requests::<Submit<Validators>>().into_iter();
    let motions = sent.map(|op| match op {
        Op::Propose { motion, .. } => motion,
        op => panic!("the page asks for votes and casts none: {op:?}"),
    });
    motions.collect()
}

pub fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

/// `words` told to who listens, as what a press came to is, which no page shows as text.
pub fn hears(cx: &TestAppContext, words: &str) {
    let heard = cx.heard();
    assert!(
        heard.iter().any(|heard| heard.contains(words)),
        "{words}: {heard:?}"
    );
}

pub fn reads(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

pub fn has_none(cx: &TestAppContext, ids: &[&str]) {
    for id in ids {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}
