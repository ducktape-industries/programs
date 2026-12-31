//! What a card says of a request for the validators' votes, or of a vote, before it goes (the `confirming`
//! trait): what changes, in the words of the program it changes, and first of all whose approval it still
//! waits for. Whoever reads it may never have heard of a validator, so it names the people.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, QueryCtx};
use abi::kernel::validators::PREPARATION_BYTES;
use confirming_trait::{
    Confirming, Fact, Said, Sending, Words, in_blocks, in_each, in_language, listed, takes_effect,
    takes_effect_by, words_of,
};
use identity_role::CallsAccount as _;
use sentence::kit::spoken;

use crate::notices::{computer, first_digits, seconds, voters_of};
use crate::program::Valset;
use crate::protocol::{Source, TURNS, Upgrade};
use crate::rules::{VOTES, block_time, member_cap, preparation_memory, quorum, validators};
use crate::sentences::PACK;
use crate::web::WEB;
use crate::{
    CoreUpdate, Few, Motion, Op, Open, Part, QueryPolicy, Setting, entrusted, stops_after,
    taken_out,
};

impl Confirming for Valset {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        let (motion, note, votes) = match &op {
            Op::Ask { motion, note }
            | Op::AskFrom { motion, note, .. }
            | Op::Propose { motion, note, .. } => (motion, note.trim(), false),
            Op::Vote(motion) | Op::VoteSince { motion, .. } => (motion, "", true),
            _ => return Ok(Vec::new()),
        };
        let left = Left::of(ctx, motion, sending.by, votes)?;
        let reads = Reads {
            ctx,
            by: sending.by,
            once_approved: left.needed > 0,
        };
        let changes = reads.motion(motion)?;
        let few = stops_after(&validators(ctx)?, motion);
        Ok(in_each(&PACK, || {
            let mut words = changes();
            words.follows.insert(0, left.said());
            words.follows.extend(few.map(stops));
            match note {
                "" => words,
                note => words.fact(say!(note), note),
            }
        }))
    }
}

/// The approvals a motion still lacks once whoever reads the card has said yes to it.
struct Left {
    needed: usize,
    /// Each person who can still give some, with how many.
    people: Vec<Person>,
}

struct Person {
    name: String,
    approvals: usize,
    is_the_reader: bool,
}

impl Left {
    /// `votes` where the yes is a vote itself. What people entrusted to the reader is cast with it.
    fn of(
        ctx: &QueryCtx,
        motion: &Motion,
        reader: Option<AccountNumber>,
        votes: bool,
    ) -> Result<Left, Error> {
        let mut with_the_yes = match reader {
            Some(reader) => entrusted::lent_to(ctx, motion, reader)?,
            None => Vec::new(),
        };
        with_the_yes.extend(reader.filter(|_| votes));
        let cast = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
        let validators = validators(ctx)?;
        let voters_of = voters_of(ctx)?;
        let mut needed = quorum(validators.len());
        let mut people: BTreeMap<AccountNumber, usize> = BTreeMap::new();
        for validator in &validators {
            let voter = voters_of.voter_for(validator);
            let is_cast = cast.contains(validator);
            if is_cast || voter.is_some_and(|voter| with_the_yes.contains(&voter)) {
                needed = needed.saturating_sub(1);
            } else if let Some(voter) = voter {
                *people.entry(voter).or_default() += 1;
            }
        }
        let people = people.into_iter().map(|(person, approvals)| {
            Ok(Person {
                name: ctx.called(person)?,
                approvals,
                is_the_reader: Some(person) == reader,
            })
        });
        Ok(Left {
            needed,
            people: people.collect::<Result<_, Error>>()?,
        })
    }

    fn said(&self) -> String {
        let people = &self.people;
        let all: usize = people.iter().map(|person| person.approvals).sum();
        let everybody_has_to = people
            .iter()
            .all(|person| all - person.approvals < self.needed);
        let one_each = people.iter().all(|person| person.approvals == 1);
        let names: Vec<String> = people.iter().map(|person| person.name.clone()).collect();
        let names = listed(&names);
        if self.needed == 0 {
            return say!(it_needs_no_other_approval).to_owned();
        }
        if all < self.needed {
            return say!(until_whoever_approves_does).to_owned();
        }
        match people.as_slice() {
            [only] if only.is_the_reader => say!(until_you_approve).to_owned(),
            people if everybody_has_to => say!(until_names_approve, names, n = people.len()),
            people if one_each => {
                say!(
                    until_n_of_names_approve,
                    n = self.needed,
                    all = people.len(),
                    names
                )
            }
            _ => say!(until_enough_of_names_approve, names),
        }
    }
}

fn stops(few: Few) -> String {
    let (n, left) = (few.validators, few.left());
    match few.spare {
        0 => say!(n_computers_keep_it_and_none_may_be_off, n),
        spare => say!(n_computers_keep_it_and_one_may_be_off, n, spare, left),
    }
}

/// What a motion changes, read and then worded once a language.
type Worded = Box<dyn Fn() -> Words>;

struct Reads<'a> {
    ctx: &'a QueryCtx,
    by: Option<AccountNumber>,
    once_approved: bool,
}

impl Reads<'_> {
    fn motion(&self, motion: &Motion) -> Result<Worded, Error> {
        let ctx = self.ctx;
        Ok(match motion {
            Motion::Promote { key } => {
                let computer = computer(ctx, key)?;
                Box::new(move || {
                    Words::of(say!(computer_comes_to_keep_the_network, computer))
                        .follows(say!(it_does_once_it_has_caught_up))
                })
            }
            Motion::Demote { key } => {
                let computer = computer(ctx, key)?;
                Box::new(move || {
                    Words::of(say!(computer_no_longer_keeps_the_network, computer))
                        .follows(say!(it_stays_as_an_ordinary_computer))
                })
            }
            Motion::Remove { key } => self.takes_out(key)?,
            Motion::Door { open: true } => Box::new(|| Words::of(say!(any_computer_can_join))),
            Motion::Door { open: false } => {
                Box::new(|| Words::of(say!(computers_join_by_invite_only)))
            }
            Motion::End { ended: true } => Box::new(|| {
                Words::of(say!(this_network_ends_for_everyone))
                    .follows(say!(everyone_here_is_told_who_ended_it))
            }),
            Motion::End { ended: false } => {
                Box::new(|| Words::of(say!(this_network_goes_on_after_all)))
            }
            Motion::Queries { policy } => {
                let policy = *policy;
                Box::new(move || {
                    Words::of(match policy {
                        QueryPolicy::Signed => say!(anyone_with_a_key_can_read),
                        QueryPolicy::Open => say!(anyone_can_read),
                        QueryPolicy::Closed => say!(only_people_here_can_read),
                    })
                })
            }
            Motion::ImportProtocol(_) => {
                Box::new(|| Words::of(say!(the_first_rules_are_put_on_record)).in_part())
            }
            Motion::Upgrade(Upgrade { previous, next }) => {
                let begins = next.from.saturating_sub(ctx.env().height);
                self.rules(previous.version, next.version, Some(begins))?
            }
            Motion::UpgradeVouched(Upgrade { previous, next }) => {
                let begins = next.from.saturating_sub(ctx.env().height);
                let rules = self.rules(previous.version, next.version, Some(begins))?;
                Box::new(move || rules().in_part())
            }
            Motion::Begin(begin) => self.rules(begin.previous.version, begin.version, None)?,
            Motion::Core(_) => Box::new(|| core().in_part()),
            Motion::CoreUpdate(update) => self.core_update(update)?,
            Motion::Web { archive } => self.web(*archive)?,
            Motion::WebUpdate(update) => self.web(update.archive)?,
            Motion::Role { role, op } => match taken_out(role, op) {
                Some(key) => self.takes_out(&key)?,
                None => self.theirs(role, op)?,
            },
            Motion::Setting(setting) => self.setting(*setting)?,
            Motion::Together(parts) => match parts.as_slice() {
                [part] => self.part(part)?,
                parts => {
                    let each = parts.iter().map(|part| self.part(part));
                    let each = each.collect::<Result<Vec<Worded>, Error>>()?;
                    Box::new(move || together(&each))
                }
            },
        })
    }

    fn part(&self, part: &Part) -> Result<Worded, Error> {
        let changes = self.motion(&part.motion())?;
        let apps = part.goes_with().to_vec();
        Ok(match apps.is_empty() {
            true => changes,
            false => Box::new(move || {
                changes().follows(say!(only_if_these_change_too, apps = listed(&apps)))
            }),
        })
    }

    fn takes_out(&self, key: &[u8]) -> Result<Worded, Error> {
        let computer = computer(self.ctx, key)?;
        Ok(Box::new(move || {
            Words::of(say!(takes_computer_out_of_the_network, computer))
        }))
    }

    /// Another program's op, in that program's words.
    fn theirs(&self, role: &str, op: &[u8]) -> Result<Worded, Error> {
        let program = self.ctx.env().role(role).ok().cloned();
        let sending = Sending {
            op: op.to_vec(),
            by: self.by,
            once_approved: self.once_approved,
            block_time: block_time(self.ctx)?.now,
        };
        let said = program.as_ref().map(|it| words_of(self.ctx, it, sending));
        let said = said.unwrap_or_default();
        let program = program.unwrap_or_else(|| role.to_owned());
        Ok(Box::new(move || {
            match in_language(&said, spoken().language()) {
                Some(words) => words.clone(),
                None => Words::of(say!(something_changes_in_program, program)).in_part(),
            }
        }))
    }

    /// `begins` in so many blocks, where the motion names the one.
    fn rules(&self, now: u64, next: u64, begins: Option<u64>) -> Result<Worded, Error> {
        let block_time = block_time(self.ctx)?.now;
        let once_approved = self.once_approved;
        Ok(Box::new(move || {
            let when = match begins {
                Some(blocks) => takes_effect_by(in_blocks(blocks, block_time), once_approved),
                None => takes_effect(None, once_approved),
            };
            Words::of(say!(the_network_follows_other_rules))
                .follows(say!(rules_never_go_back))
                .fact(say!(runs_now), say!(version_n, n = now))
                .fact(say!(would_run), say!(version_n, n = next))
                .facts([when])
        }))
    }

    fn core_update(&self, update: &Open<CoreUpdate>) -> Result<Worded, Error> {
        let turns = TURNS.get(self.ctx)?;
        let runs = turns.and_then(|turns| turns.source);
        let runs = runs.and_then(|source| source.read());
        let update = update.read();
        let platforms = update.iter().flat_map(|update| &update.platforms);
        let platforms: Vec<String> = platforms.map(|platform| platform.name.clone()).collect();
        let next = update.and_then(|update| update.source.0);
        let next = next.and_then(|source| source.read());
        Ok(Box::new(move || {
            let runs = runs
                .as_ref()
                .map(|runs| Fact::new(say!(runs_now), built_from(runs)));
            let words = core().facts(runs);
            let words = match &next {
                Some(next) => words.fact(say!(would_run), built_from(next)),
                None => words
                    .fact(say!(would_run), say!(source_not_stated))
                    .in_part(),
            };
            let comes_for = Fact::new(say!(comes_for), listed(&platforms));
            words.facts((!platforms.is_empty()).then_some(comes_for))
        }))
    }

    fn web(&self, archive: abi::BlobId) -> Result<Worded, Error> {
        let runs = WEB
            .get(self.ctx)?
            .map(|web| first_digits(web.archive.digest()));
        let next = first_digits(archive.digest());
        Ok(Box::new(move || {
            let runs = runs.as_ref().map(|runs| Fact::new(say!(runs_now), runs));
            Words::of(say!(the_web_app_changes))
                .facts(runs)
                .fact(say!(would_run), &next)
        }))
    }

    fn setting(&self, setting: Setting) -> Result<Worded, Error> {
        let ctx = self.ctx;
        Ok(match setting {
            Setting::Limits(Some(_)) => {
                Box::new(|| Words::of(say!(how_much_work_it_takes_changes)).in_part())
            }
            Setting::Limits(None) => Box::new(|| Words::of(say!(it_takes_any_amount_of_work))),
            Setting::MemberCap { members } => {
                let now = member_cap(ctx)?;
                Box::new(move || {
                    Words::of(say!(at_most_n_computers_can_be_here, n = members))
                        .fact(say!(now), say!(n_computers, n = now))
                })
            }
            Setting::BlockTime { millis } => {
                let now = block_time(ctx)?.now.map(seconds);
                Box::new(move || {
                    let every = |n: &String| Fact::new(say!(now), say!(every_n_seconds, n));
                    Words::of(say!(changes_land_every_n_seconds, n = seconds(millis)))
                        .facts(now.as_ref().map(every))
                })
            }
            Setting::PreparationMemory { bytes } => {
                let now = preparation_memory(ctx)?.now.unwrap_or(PREPARATION_BYTES);
                Box::new(move || {
                    Words::of(say!(updates_get_n_megabytes, n = bytes >> 20))
                        .fact(say!(now), say!(n_megabytes, n = now >> 20))
                })
            }
        })
    }
}

fn core() -> Words {
    Words::of(say!(every_computer_here_changes_its_core)).follows(say!(each_restarts_by_itself))
}

fn built_from(source: &Source) -> String {
    let commit = first_digits(source.commit.digest());
    say!(commit_of_repo, commit, repo = source.repository)
}

/// Each change under its number, with what it says of itself below it.
fn together(each: &[Worded]) -> Words {
    let each: Vec<Words> = each.iter().map(|worded| worded()).collect();
    let is_whole = each.iter().all(|words| words.is_whole);
    let title = say!(n_changes_are_made_together, n = each.len());
    let words = Words::of(title).follows(say!(one_that_cannot_be_made_is_left_out));
    let facts = each
        .into_iter()
        .zip(1..)
        .flat_map(|(words, n): (Words, usize)| {
            let does = match words.follows.as_slice() {
                [] => words.title,
                follows => format!("{} {}", words.title_as_sentence(), follows.join(" ")),
            };
            std::iter::once(Fact::new(n.to_string(), does)).chain(words.facts)
        });
    let words = words.facts(facts);
    match is_whole {
        true => words,
        false => words.in_part(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Left, Person};

    fn said(needed: usize, approvals: &[usize]) -> String {
        let people = ["Ada", "Bob", "Cy"].iter().zip(approvals);
        let people = people.map(|(name, approvals)| Person {
            name: (*name).to_owned(),
            approvals: *approvals,
            is_the_reader: false,
        });
        let people = people.collect();
        Left { needed, people }.said()
    }

    #[test]
    fn it_names_who_has_to_approve_and_how_many_of_them() {
        let all = "Nothing changes until Ada, Bob and Cy approve.";
        assert_eq!(said(3, &[1, 1, 1]), all);
        let two = "Nothing changes until 2 of these 3 approve: Ada, Bob and Cy.";
        assert_eq!(said(2, &[1, 1, 1]), two);
        let enough = "Nothing changes until enough of these approve: Ada, Bob and Cy.";
        assert_eq!(said(3, &[2, 1, 1]), enough);
        assert_eq!(said(1, &[1]), "Nothing changes until Ada approves.");
        assert_eq!(said(0, &[1]), "It needs no other approval.");
        let nobody_to_name = "Nothing changes until whoever approves changes here does.";
        assert_eq!(said(2, &[1]), nobody_to_name);
    }
}
