//! The record for all requests. The signature-only replies have closed enums: those
//! callers must never meet a decision tag. Their projection is here, not a second store.
use crate::{
    Answer, Answered, AnsweredRequest, Approval, Decision, ProgramId, ProgramOp, Target, as_one,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub type Request = Approval<Subject, Response>;
pub type PastAnswer = AnsweredRequest<Response>;

/// Keep the first four tags identical to Target: they are in the original stored rows.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Subject {
    Op {
        program: ProgramId,
        payload: Vec<u8>,
    },
    Vote {
        role: String,
        op: Vec<u8>,
    },
    Choice {
        program: ProgramId,
        key: String,
        approve: Vec<u8>,
        decline: Vec<u8>,
    },
    Ops(Vec<ProgramOp>),
    Decision(Decision),
}

impl From<Target> for Subject {
    fn from(target: Target) -> Self {
        match target {
            Target::Op { program, payload } => Self::Op { program, payload },
            Target::Vote { role, op } => Self::Vote { role, op },
            Target::Choice {
                program,
                key,
                approve,
                decline,
            } => Self::Choice {
                program,
                key,
                approve,
                decline,
            },
            Target::Ops(ops) => Self::Ops(ops),
        }
    }
}

/// As in Subject, the first six tags are already stored, as Answered.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Response {
    Sent,
    Applied { height: u64 },
    Failed { why: String },
    Declined,
    Ran,
    Approved,
    Decided { yes: Vec<u32> },
    Said { at: String },
    Wrote { text: String },
    Cleared,
}

impl Response {
    fn signature(self) -> Option<Answered> {
        Some(match self {
            Self::Sent => Answered::Sent,
            Self::Applied { height } => Answered::Applied { height },
            Self::Failed { why } => Answered::Failed { why },
            Self::Declined => Answered::Declined,
            Self::Ran => Answered::Ran,
            Self::Approved => Answered::Approved,
            Self::Decided { .. } | Self::Said { .. } | Self::Wrote { .. } | Self::Cleared => {
                return None;
            }
        })
    }
}

impl Request {
    pub fn signature(self) -> Option<Approval> {
        let target = match self.target {
            Subject::Op { program, payload } => Target::Op { program, payload },
            Subject::Vote { role, op } => Target::Vote { role, op },
            Subject::Choice {
                program,
                key,
                approve,
                decline,
            } => Target::Choice {
                program,
                key,
                approve,
                decline,
            },
            Subject::Ops(ops) => Target::Ops(ops),
            Subject::Decision(_) => return None,
        };
        let answers = self
            .answers
            .into_iter()
            .map(|a| {
                Some(Answer {
                    by: a.by,
                    height: a.height,
                    answered: a.answered.signature()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Approval {
            n: self.n,
            asker: self.asker,
            target,
            why: self.why,
            signers: self.signers,
            height: self.height,
            state: self.state,
            answers,
        })
    }
}

impl PastAnswer {
    pub fn signature(self) -> Option<AnsweredRequest> {
        Some(AnsweredRequest {
            n: self.n,
            asker: self.asker,
            why: self.why,
            height: self.height,
            answered: self.answered.signature()?,
        })
    }
}

enum Signing<'a> {
    Op(&'a ProgramId, &'a [u8]),
    Choice(&'a ProgramId, &'a [u8]),
    Ops(&'a [ProgramOp]),
    Vote(&'a str, &'a [u8]),
}

impl Signing<'_> {
    fn sent<E>(
        self,
        asked_at: u64,
        validators: impl FnOnce() -> Result<ProgramId, E>,
    ) -> Result<(ProgramId, Vec<u8>), E> {
        match self {
            Signing::Op(program, bytes) | Signing::Choice(program, bytes) => {
                Ok((program.clone(), bytes.to_vec()))
            }
            Signing::Ops(ops) => Ok(as_one(ops.iter().cloned())),
            Signing::Vote(role, op) => {
                let vote = validators_role::Op::VoteSince {
                    motion: validators_role::Motion::Role {
                        role: role.to_owned(),
                        op: op.to_vec(),
                    },
                    since: asked_at.saturating_sub(1),
                };
                Ok((validators()?, ::abi::encode(&vote)))
            }
        }
    }

    fn may_be_passed_on(self) -> bool {
        matches!(self, Self::Op(..) | Self::Ops(_))
    }
}

impl Target {
    fn signing(&self) -> Signing<'_> {
        match self {
            Self::Op { program, payload } => Signing::Op(program, payload),
            Self::Choice {
                program, approve, ..
            } => Signing::Choice(program, approve),
            Self::Ops(ops) => Signing::Ops(ops),
            Self::Vote { role, op } => Signing::Vote(role, op),
        }
    }

    pub fn sent<E>(
        &self,
        asked_at: u64,
        validators: impl FnOnce() -> Result<ProgramId, E>,
    ) -> Result<(ProgramId, Vec<u8>), E> {
        self.signing().sent(asked_at, validators)
    }

    pub fn may_be_passed_on(&self) -> bool {
        self.signing().may_be_passed_on()
    }
}

impl Subject {
    fn signing(&self) -> Option<Signing<'_>> {
        Some(match self {
            Self::Op { program, payload } => Signing::Op(program, payload),
            Self::Choice {
                program, approve, ..
            } => Signing::Choice(program, approve),
            Self::Ops(ops) => Signing::Ops(ops),
            Self::Vote { role, op } => Signing::Vote(role, op),
            Self::Decision(_) => return None,
        })
    }

    pub fn sent<E>(
        &self,
        asked_at: u64,
        validators: impl FnOnce() -> Result<ProgramId, E>,
    ) -> Result<Option<(ProgramId, Vec<u8>)>, E> {
        self.signing()
            .map(|s| s.sent(asked_at, validators))
            .transpose()
    }

    pub fn may_be_passed_on(&self) -> bool {
        self.signing().is_some_and(Signing::may_be_passed_on)
    }
}
