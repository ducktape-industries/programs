//! What a card says of an op of this program before it goes (the `confirming` trait): whom it changes and
//! into what, by name. An op may name an account that an earlier step of the same press is about to make:
//! no account has that number yet, so it reads as the new one.
use ::program::{Error, QueryCtx};
use confirming_trait::{
    Confirming, Said, Sending, Words, in_each, in_language, listed, utc_day, words_of,
};
use identity_contract::LONGEST_INVITE_MINUTES;
use resource_trait::What;

use crate::finding::called_apart;
use crate::program::Identity;
use crate::rules::kept;
use crate::sentences::PACK;
use crate::{
    AccountNumber, Answering, Change, Doing, Op, Opening, Ownership, Party, ResourceAddress,
    Rights, Script,
};

impl Confirming for Identity {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        Ok(match &op {
            Op::ActFor {
                account,
                program,
                op,
            } => carried(ctx, &sending, *account, std::iter::once((program, op)))?,
            Op::ActAs {
                account,
                what: Doing::Ops(ops),
                ..
            }
            | Op::DoAgreed { account, ops, .. } => carried(
                ctx,
                &sending,
                *account,
                ops.iter().map(|one| (&one.program, &one.op)),
            )?,
            Op::CreateAgent { name } => makes(ctx, &sending, name, None, &[])?,
            Op::MakeAgent {
                name,
                manager,
                changes,
            } => makes(ctx, &sending, name, *manager, changes)?,
            Op::SetAccount { account, changes } => sets(ctx, *account, changes)?,
            Op::SetName { account, name } => sets(ctx, *account, &[Change::Name(name.clone())])?,
            Op::SetScript {
                account,
                script: Some(script),
            } => sets(ctx, *account, &[Change::Script(Some(script.clone()))])?,
            Op::SetOwnership { account, ownership } => {
                let answers = Answering::Whole(ownership.clone());
                sets(ctx, *account, &[Change::Answers(answers)])?
            }
            Op::NarrowTo { account, party } => {
                let answers = Answering::NarrowedTo(party.clone());
                sets(ctx, *account, &[Change::Answers(answers)])?
            }
            Op::AnswerParty {
                account,
                party,
                answered,
            } => {
                let answers = Answering::One {
                    party: party.clone(),
                    answered: *answered,
                };
                sets(ctx, *account, &[Change::Answers(answers)])?
            }
            Op::SetManager { account, manager } => {
                let (who, manager) = (Who::of(ctx, *account)?, Who::of(ctx, *manager)?);
                in_each(&PACK, || {
                    let (who, manager) = (who.said(), manager.first());
                    Words::of(say!(manager_manages_who, manager, who))
                        .follows(say!(they_alone_decide_over_it))
                })
            }
            Op::Resume { account }
            | Op::Pause {
                account,
                paused: false,
            } => {
                let who = Who::of(ctx, *account)?;
                in_each(&PACK, || {
                    Words::of(say!(who_goes_on_again, who = who.first()))
                })
            }
            Op::Block { account, blocked } => {
                let who = Who::of(ctx, *account)?;
                in_each(&PACK, || {
                    let who = who.first();
                    match blocked {
                        true => Words::of(say!(who_reaches_you_no_longer, who))
                            .follows(say!(anyone_can_see_whom_you_block)),
                        false => Words::of(say!(who_can_reach_you_again, who)),
                    }
                })
            }
            Op::Invite { .. } => invites(LONGEST_INVITE_MINUTES),
            Op::InviteFor { minutes, .. } => invites(*minutes),
            Op::WithdrawInvite { .. } => {
                in_each(&PACK, || Words::of(say!(the_invite_lets_nobody_in)))
            }
            Op::AddEphemeralKey {
                place,
                rights,
                until,
                ..
            }
            | Op::SetEphemeralKey {
                opens:
                    Some(Opening {
                        place,
                        rights,
                        until,
                        ..
                    }),
                ..
            } => opens(ctx, place, rights, *until),
            Op::RemoveEphemeralKey { .. } | Op::SetEphemeralKey { opens: None, .. } => {
                in_each(&PACK, || Words::of(say!(the_link_opens_nothing)))
            }
            _ => Vec::new(),
        })
    }
}

fn carried<'a>(
    ctx: &QueryCtx,
    sending: &Sending,
    account: AccountNumber,
    ops: impl Iterator<Item = (&'a String, &'a Vec<u8>)>,
) -> Result<Vec<Said>, Error> {
    let who = Who::of(ctx, account)?;
    let mut lines = in_each(&PACK, || Words::of(say!(acts_as_who, who = who.said())));
    for (program, op) in ops {
        let named = crate::entrusted::named_op(ctx, program, op).ok();
        let inner = if ctx.same_program(program, &ctx.env().program)? {
            Vec::new()
        } else {
            words_of(
                ctx,
                program,
                Sending {
                    op: op.clone(),
                    by: Some(account),
                    once_approved: sending.once_approved,
                    block_time: sending.block_time,
                },
            )
        };
        let what = in_each(&PACK, || match &named {
            Some(named) => {
                let (op, program) = named.spoken();
                Words::of(say!(sent_op_to_program, op, program))
            }
            None => Words::of(say!(sent_to_program, program)).in_part(),
        });
        lines = lines
            .into_iter()
            .zip(what)
            .map(|(mut line, step)| {
                line.words.is_whole &= step.words.is_whole;
                line.words.follows.push(step.words.title);
                match in_language(&inner, &line.language) {
                    Some(words) => line.words = then(line.words, words.clone()),
                    None => line.words.is_whole = false,
                }
                line
            })
            .collect();
    }
    Ok(lines)
}

/// An invite says for how long whoever has it can come in, in the unit its maker chose it by.
fn invites(minutes: u32) -> Vec<Said> {
    const HOUR: u32 = 60;
    const DAY: u32 = 24 * HOUR;
    in_each(&PACK, || {
        let works = match (minutes % DAY, minutes % HOUR) {
            (0, _) => say!(it_works_once_within_n_days, n = minutes / DAY),
            (_, 0) => say!(it_works_once_within_n_hours, n = minutes / HOUR),
            _ => say!(it_works_once_within_n_minutes, n = minutes),
        };
        Words::of(say!(whoever_has_the_invite_comes_in)).follows(works)
    })
}

fn opens(ctx: &QueryCtx, place: &ResourceAddress, rights: &Rights, until: u64) -> Vec<Said> {
    let what = What::Object {
        kind: place.kind.clone(),
        id: place.id.clone(),
        part: Vec::new(),
    };
    let described = resource_trait::describe(ctx, &place.program, what).ok();
    let label = described.flatten().flatten().and_then(|it| it.label);
    let thing = label.map_or_else(|| place.id.clone(), |label| label.title);
    let whole = format!("{} · {} {}", place.program, place.kind, place.id);
    in_each(&PACK, || {
        let words = match rights {
            Rights::Read => Words::of(say!(whoever_has_the_link_can_read_thing, thing)),
            Rights::Other(_) => {
                Words::of(say!(whoever_has_the_link_can_use_thing, thing)).in_part()
            }
        };
        words
            .follows(say!(they_need_no_account))
            .fact(say!(what_it_opens), &whole)
            .fact(say!(open_until), utc_day(until))
    })
}

fn makes(
    ctx: &QueryCtx,
    sending: &Sending,
    name: &str,
    manager: Option<AccountNumber>,
    changes: &[Change],
) -> Result<Vec<Said>, Error> {
    let manager = manager.filter(|manager| Some(*manager) != sending.by);
    let manager = manager.map(|manager| Who::of(ctx, manager)).transpose()?;
    let changes = Changes::of(ctx, changes)?;
    let made = Who(Some(name.to_owned()));
    Ok(in_each(&PACK, || {
        let words = Words::of(say!(makes_an_agent_called_name, name));
        let words = match &manager {
            None if changes.say_whom_it_answers() => words.follows(say!(you_manage_it)),
            None => words
                .follows(say!(you_manage_it))
                .follows(say!(it_answers_anyone_until)),
            Some(manager) => {
                let manager = manager.first();
                then(
                    words,
                    Words::of(say!(manager_manages_who, manager, who = name)),
                )
            }
        };
        changes.after(words, &changes.said, &made)
    }))
}

/// None where these words say none of the changes.
fn sets(ctx: &QueryCtx, account: AccountNumber, changes: &[Change]) -> Result<Vec<Said>, Error> {
    let who = Who::of(ctx, account)?;
    let changes = Changes::of(ctx, changes)?;
    let Some((first, others)) = changes.said.split_first() else {
        return Ok(Vec::new());
    };
    Ok(in_each(&PACK, || {
        changes.after(first.words(&who), others, &who)
    }))
}

/// What else is done in the same step, after what `words` say.
fn then(words: Words, next: Words) -> Words {
    let title = next.title_as_sentence();
    let follows = std::iter::once(title).chain(next.follows);
    let words = follows.fold(words, Words::follows).facts(next.facts);
    match next.is_whole {
        true => words,
        false => words.in_part(),
    }
}

/// The changes of an account that these words say.
struct Changes {
    said: Vec<Changed>,
    is_whole: bool,
}

enum Changed {
    Name(String),
    RunBy(Script),
    AnswersAnyone,
    AnswersItsManagerAlone,
    Answers(Vec<Who>),
    NarrowedTo(Who),
    AnswersOne { party: Who, answered: bool },
}

impl Changes {
    fn of(ctx: &QueryCtx, changes: &[Change]) -> Result<Changes, Error> {
        let said = changes.iter().map(|change| Changed::of(ctx, change));
        let said = said.filter_map(Result::transpose);
        let said = said.collect::<Result<Vec<_>, Error>>()?;
        let is_whole = said.len() == changes.len();
        Ok(Changes { said, is_whole })
    }

    fn say_whom_it_answers(&self) -> bool {
        self.said.iter().any(|changed| match changed {
            Changed::AnswersAnyone
            | Changed::AnswersItsManagerAlone
            | Changed::Answers(_)
            | Changed::NarrowedTo(_)
            | Changed::AnswersOne { .. } => true,
            Changed::Name(_) | Changed::RunBy(_) => false,
        })
    }

    fn after(&self, words: Words, others: &[Changed], who: &Who) -> Words {
        let others = others.iter().map(|changed| changed.words(who));
        let words = others.fold(words, then);
        match self.is_whole {
            true => words,
            false => words.in_part(),
        }
    }
}

impl Changed {
    fn of(ctx: &QueryCtx, change: &Change) -> Result<Option<Changed>, Error> {
        Ok(Some(match change {
            Change::Name(name) => Changed::Name(name.clone()),
            Change::Script(Some(script)) => Changed::RunBy(script.clone()),
            Change::Answers(Answering::Whole(Ownership::Anyone)) => Changed::AnswersAnyone,
            Change::Answers(Answering::Whole(Ownership::Owner)) => Changed::AnswersItsManagerAlone,
            Change::Answers(Answering::Whole(Ownership::Listed(parties))) => {
                let named = parties.iter().map(|party| Who::party(ctx, party));
                match named.collect::<Result<Vec<_>, Error>>()? {
                    nobody if nobody.is_empty() => Changed::AnswersItsManagerAlone,
                    these => Changed::Answers(these),
                }
            }
            Change::Answers(Answering::NarrowedTo(party)) => {
                Changed::NarrowedTo(Who::party(ctx, party)?)
            }
            Change::Answers(Answering::One { party, answered }) => Changed::AnswersOne {
                party: Who::party(ctx, party)?,
                answered: *answered,
            },
            Change::Avatar(_)
            | Change::Bio(_)
            | Change::Status(_)
            | Change::Look { .. }
            | Change::Script(None) => return Ok(None),
        }))
    }

    fn words(&self, whose: &Who) -> Words {
        let who = whose.first();
        match self {
            Changed::Name(name) => Words::of(say!(who_goes_by_name, who, name)),
            Changed::RunBy(Script { calls, config }) => {
                Words::of(say!(program_runs_who, program = calls, who = whose.said()))
                    .fact(say!(its_settings), config)
            }
            Changed::AnswersAnyone => Words::of(say!(who_answers_anyone, who)),
            Changed::AnswersItsManagerAlone => Words::of(say!(who_answers_its_manager_alone, who)),
            Changed::Answers(these) => {
                let these: Vec<String> = these.iter().map(Who::said).collect();
                Words::of(say!(who_answers_these_alone, who, these = listed(&these)))
            }
            Changed::NarrowedTo(these) => {
                let these = these.said();
                Words::of(say!(who_answers_these_alone, who, these))
                    .follows(say!(whom_it_was_told_before_stay))
            }
            Changed::AnswersOne { party, answered } => {
                let party = party.said();
                Words::of(match answered {
                    true => say!(who_answers_party_too, who, party),
                    false => say!(who_answers_party_no_longer, who, party),
                })
            }
        }
    }
}

/// Whom an op names, by name; none for a number nobody has yet.
struct Who(Option<String>);

impl Who {
    fn of(ctx: &QueryCtx, account: AccountNumber) -> Result<Who, Error> {
        let account = kept(ctx, account)?;
        let called = account.map(|account| called_apart(ctx, &account));
        Ok(Who(called.transpose()?))
    }

    fn party(ctx: &QueryCtx, party: &Party) -> Result<Who, Error> {
        match party {
            Party::Account(account) => Who::of(ctx, *account),
            Party::Program(program) => Ok(Who(Some(program.clone()))),
        }
    }

    fn said(&self) -> String {
        match &self.0 {
            Some(name) => name.clone(),
            None => say!(the_new_account).to_owned(),
        }
    }

    /// Where a sentence begins with it.
    fn first(&self) -> String {
        match self.0 {
            Some(_) => self.said(),
            None => say!(the_new_account_first).to_owned(),
        }
    }
}
