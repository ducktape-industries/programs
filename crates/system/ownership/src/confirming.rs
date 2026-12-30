//! What a card says of an op of this program before it goes (the `confirming` trait): who can change what
//! from then on, each by name. A policy is said by whom it lets in, since its name is its owner's word.
use ::program::{AccountNumber, Error, ProgramId, QueryCtx};
use confirming_trait::{Confirming, Fact, Said, Sending, Words, in_each, listed};
use identity_role::CallsAccount as _;

use crate::links::group_label;
use crate::program::Ownership;
use crate::rules::{effective, policy_of};
use crate::sentences::PACK;
use crate::{GroupId, Letting, Op, Party, PolicyId, Writers, visible_text_of};

impl Confirming for Ownership {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        let called = |parties: &[Party]| Called::of(ctx, parties);
        let people = |accounts: &[AccountNumber]| {
            let parties: Vec<Party> = accounts.iter().copied().map(Party::Account).collect();
            Called::of(ctx, &parties)
        };
        let sender = match ctx.env().authority() {
            Ok(()) => Some(Party::Vote),
            Err(_) => sending.by.map(Party::Account),
        };
        Ok(match &op {
            Op::Create { name, write } => {
                let lets_in = LetsIn::by(ctx, sender.as_ref(), write)?;
                in_each(&PACK, || {
                    Words::of(say!(makes_a_list_called_name, name)).facts([lets_in.fact()])
                })
            }
            Op::CreateFor { owner, name, write } => {
                let lets_in = LetsIn::by(ctx, Some(owner), write)?;
                let owner = called(std::slice::from_ref(owner))?;
                in_each(&PACK, || {
                    Words::of(say!(makes_a_list_called_name, name))
                        .fact(say!(belongs_to), owner.said())
                        .facts([lets_in.fact()])
                })
            }
            Op::Edit {
                policy,
                name,
                write,
            } => {
                let now = policy_of(ctx, *policy)?;
                let lets_in = LetsIn::by(ctx, now.as_ref().map(|now| &now.owner), write)?;
                let stays = now.as_ref().is_some_and(|now| now.write == *write);
                let now = now.map_or_else(|| name.clone(), |now| now.name);
                in_each(&PACK, || {
                    Words::of(match stays && now != *name {
                        true => say!(the_list_gets_another_name, name = now),
                        false => say!(who_can_change_all_under_name, name = now),
                    })
                    .facts(new_name(&now, name))
                    .facts([lets_in.fact()])
                })
            }
            Op::Amend {
                policy,
                name,
                add,
                remove,
            } => {
                let now = policy_of(ctx, *policy)?;
                let now = now.map_or_else(|| policy.to_string(), |now| now.name);
                let name = name.as_ref().unwrap_or(&now);
                let (add, remove) = (called(add)?, called(remove)?);
                in_each(&PACK, || {
                    let title = match add.0.is_empty() && remove.0.is_empty() {
                        true => say!(the_list_gets_another_name, name = now),
                        false => say!(who_can_change_all_under_name, name = now),
                    };
                    Words::of(title)
                        .facts(new_name(&now, name))
                        .facts(add_and_remove(&add, &remove))
                })
            }
            Op::Relink {
                program,
                key,
                policy,
            } => {
                let lets_in = LetsIn::kept(ctx, *policy)?;
                item(program, key, |item| match &lets_in {
                    Some(lets_in) => {
                        Words::of(say!(item_goes_by_a_list, item)).facts([lets_in.fact()])
                    }
                    None => Words::of(say!(item_goes_by_the_new_list, item)),
                })
            }
            Op::SetItem {
                program,
                key,
                write,
                ..
            }
            | Op::LetWrite {
                program,
                key,
                to: Letting::Whole(write),
                ..
            } => {
                let lets_in = LetsIn::by(ctx, sender.as_ref(), write)?;
                item(program, key, |item| {
                    Words::of(say!(who_can_change_item, item)).facts([lets_in.fact()])
                })
            }
            Op::AmendItem {
                program,
                key,
                add,
                remove,
                ..
            }
            | Op::LetWrite {
                program,
                key,
                to: Letting::Amended { add, remove },
                ..
            } => {
                let (add, remove) = (called(add)?, called(remove)?);
                item(program, key, |item| {
                    Words::of(say!(who_can_change_item, item)).facts(add_and_remove(&add, &remove))
                })
            }
            Op::Transfer { program, key, to } => {
                let to = called(std::slice::from_ref(to))?;
                item(program, key, |item| {
                    Words::of(say!(item_belongs_to_whom, item, whom = to.said()))
                        .follows(say!(they_decide_who_can_change_it))
                })
            }
            Op::CreateGroup {
                name,
                manager,
                members,
            } => {
                let manager = called(std::slice::from_ref(manager))?;
                let members = people(members)?;
                in_each(&PACK, || {
                    Words::of(say!(makes_a_group_called_name, name))
                        .fact(say!(members), members.said())
                        .fact(say!(managed_by), manager.said())
                })
            }
            Op::SetMembers {
                group: id,
                add,
                remove,
            } => {
                let name = group_called(ctx, *id)?;
                let (add, remove) = (people(add)?, people(remove)?);
                in_each(&PACK, || {
                    Words::of(say!(who_is_in_group_changes, group = name))
                        .facts(add_and_remove(&add, &remove))
                })
            }
            Op::NameOwners { group: id } => {
                let name = group_called(ctx, *id)?;
                in_each(&PACK, || {
                    Words::of(say!(group_owns_the_network, group = name))
                        .follows(say!(whoever_is_in_it_is_an_owner))
                })
            }
            _ => Vec::new(),
        })
    }
}

/// Words about the thing under a program's key, with where that is: two programs may keep things of one
/// name. A key that no letter stands in names nothing to a reader.
fn item(program: &ProgramId, key: &[u8], words: impl Fn(&str) -> Words) -> Vec<Said> {
    // The table a key is in comes first, as in `guarded/`.
    let (table, named) = match visible_text_of(key).map(|key| (key, key.split_once('/'))) {
        Some((_, Some((table, name)))) if !name.is_empty() => (Some(table), Some(name)),
        Some((key, _)) => (None, Some(key)),
        None => (None, None),
    };
    let kept_in = match table {
        Some(table) => format!("{program} · {table}"),
        None => program.clone(),
    };
    in_each(&PACK, || {
        let words = match named {
            Some(name) => words(name),
            None => words(say!(something_without_a_name)).in_part(),
        };
        words.fact(say!(kept_in), &kept_in)
    })
}

/// A group's number stands with its name, since another may go by the same one.
fn group_called(ctx: &QueryCtx, id: GroupId) -> Result<String, Error> {
    Ok(group_label(ctx, id)?.unwrap_or_else(|| Party::Group(id).to_string()))
}

fn new_name(now: &str, name: &str) -> Option<Fact> {
    (now != name).then(|| Fact::new(say!(new_name), name))
}

fn add_and_remove(add: &Called, remove: &Called) -> Vec<Fact> {
    let added = (!add.0.is_empty()).then(|| Fact::new(say!(added), add.said()));
    let removed = (!remove.0.is_empty()).then(|| Fact::new(say!(removed), remove.said()));
    added.into_iter().chain(removed).collect()
}

/// Parties by name, the validators' vote as none.
struct Called(Vec<Option<String>>);

impl Called {
    fn of(ctx: &QueryCtx, parties: &[Party]) -> Result<Called, Error> {
        let named = parties.iter().map(|party| {
            Ok(match party {
                Party::Account(account) => Some(ctx.called_apart(*account)?),
                Party::Program(program) => Some(program.clone()),
                Party::Group(id) => Some(group_called(ctx, *id)?),
                Party::Vote => None,
            })
        });
        Ok(Called(named.collect::<Result<_, Error>>()?))
    }

    fn said(&self) -> String {
        let vote = || say!(whoever_approves_changes_here).to_owned();
        let names = self.0.iter().map(|name| name.clone().unwrap_or_else(vote));
        match names.collect::<Vec<_>>().as_slice() {
            [] => say!(nobody).to_owned(),
            names => listed(names),
        }
    }
}

/// Whom a policy lets change what is under it.
enum LetsIn {
    Everyone,
    These(Called),
}

impl LetsIn {
    fn by(ctx: &QueryCtx, owner: Option<&Party>, write: &Writers) -> Result<LetsIn, Error> {
        let listed = match write {
            Writers::Anyone => return Ok(LetsIn::Everyone),
            Writers::Owner => &[],
            Writers::Listed(parties) => parties.as_slice(),
        };
        let mut parties: Vec<Party> = owner.into_iter().chain(listed).cloned().collect();
        parties.dedup();
        Called::of(ctx, &parties).map(LetsIn::These)
    }

    /// None for a policy that an earlier step of the same press is about to make.
    fn kept(ctx: &QueryCtx, policy: PolicyId) -> Result<Option<LetsIn>, Error> {
        if policy_of(ctx, policy)?.is_none() {
            return Ok(None);
        }
        let governs = effective(ctx, policy)?;
        LetsIn::by(ctx, Some(&governs.owner), &governs.write).map(Some)
    }

    fn fact(&self) -> Fact {
        let who = match self {
            LetsIn::Everyone => say!(anyone_here).to_owned(),
            LetsIn::These(called) => called.said(),
        };
        Fact::new(say!(can_change_it), who)
    }
}
