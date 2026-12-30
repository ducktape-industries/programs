//! What a card says of an op of this program before it goes (the `confirming` trait): whom it changes and
//! into what, by name. An op may name an account that an earlier step of the same press is about to make:
//! no account has that number yet, so it reads as the new one.
use ::program::{Error, QueryCtx};
use confirming_trait::{Confirming, Said, Sending, Words, in_each, listed, utc_day};
use resource_trait::What;

use crate::finding::called_apart;
use crate::program::Identity;
use crate::rules::kept;
use crate::sentences::PACK;
use crate::{AccountNumber, Op, Ownership, Party, Rights, Script};

impl Confirming for Identity {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        Ok(match &op {
            Op::CreateAgent { name } => in_each(&PACK, || {
                Words::of(say!(makes_an_agent_called_name, name))
                    .follows(say!(you_manage_it))
                    .follows(say!(it_answers_anyone_until))
            }),
            Op::SetName { account, name } => {
                let who = Who::of(ctx, *account)?;
                in_each(&PACK, || {
                    Words::of(say!(who_goes_by_name, who = who.first(), name))
                })
            }
            Op::SetScript {
                account,
                script: Some(Script { calls, config }),
            } => {
                let who = Who::of(ctx, *account)?;
                in_each(&PACK, || {
                    Words::of(say!(program_runs_who, program = calls, who = who.said()))
                        .fact(say!(its_settings), config)
                })
            }
            Op::SetOwnership { account, ownership } => {
                let who = Who::of(ctx, *account)?;
                let heard = match ownership {
                    Ownership::Listed(parties) => {
                        let named = parties.iter().map(|party| Who::party(ctx, party));
                        named.collect::<Result<Vec<_>, Error>>()?
                    }
                    Ownership::Owner | Ownership::Anyone => Vec::new(),
                };
                in_each(&PACK, || {
                    let who = who.first();
                    let heard: Vec<String> = heard.iter().map(Who::said).collect();
                    Words::of(match (ownership, heard.as_slice()) {
                        (Ownership::Anyone, _) => say!(who_answers_anyone, who),
                        (_, []) => say!(who_answers_its_manager_alone, who),
                        (_, heard) => say!(who_answers_these_alone, who, these = listed(heard)),
                    })
                })
            }
            Op::NarrowTo { account, party } => {
                let (who, party) = (Who::of(ctx, *account)?, Who::party(ctx, party)?);
                in_each(&PACK, || {
                    let (who, these) = (who.first(), party.said());
                    Words::of(say!(who_answers_these_alone, who, these))
                        .follows(say!(whom_it_was_told_before_stay))
                })
            }
            Op::AnswerParty {
                account,
                party,
                answered,
            } => {
                let (who, party) = (Who::of(ctx, *account)?, Who::party(ctx, party)?);
                in_each(&PACK, || {
                    let (who, party) = (who.first(), party.said());
                    Words::of(match answered {
                        true => say!(who_answers_party_too, who, party),
                        false => say!(who_answers_party_no_longer, who, party),
                    })
                })
            }
            Op::SetManager { account, manager } => {
                let (who, manager) = (Who::of(ctx, *account)?, Who::of(ctx, *manager)?);
                in_each(&PACK, || {
                    let (who, manager) = (who.said(), manager.first());
                    Words::of(say!(manager_manages_who, manager, who))
                        .follows(say!(they_alone_decide_over_it))
                })
            }
            Op::Resume { account } => {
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
            Op::Invite { .. } => in_each(&PACK, || {
                Words::of(say!(whoever_has_the_invite_comes_in)).follows(say!(it_works_once))
            }),
            Op::WithdrawInvite { .. } => {
                in_each(&PACK, || Words::of(say!(the_invite_lets_nobody_in)))
            }
            Op::AddEphemeralKey {
                place,
                rights,
                until,
                ..
            } => {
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
                        .fact(say!(open_until), utc_day(*until))
                })
            }
            Op::RemoveEphemeralKey { .. } => {
                in_each(&PACK, || Words::of(say!(the_link_opens_nothing)))
            }
            _ => Vec::new(),
        })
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
