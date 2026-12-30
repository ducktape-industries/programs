//! Whether an actor may write or delete a key: one rule over the lists access keeps and the owners
//! the key's program answers.
use crate::{Action, Need, Ownership, Party, Resource, Writers, ancestors};

pub(crate) fn judge<E>(
    program: &str,
    actor: &[Party],
    need: &Need,
    list: impl FnMut(&str) -> Result<Option<Ownership>, E>,
    mut resource: impl FnMut(&str) -> Result<Resource, E>,
) -> Result<Option<String>, E> {
    let writers = writers(&need.key, list, &mut resource)?;
    if writers.allows(actor) {
        return Ok(None);
    }
    let deletes_as_an_owner_above =
        need.action == Action::Delete && owns_above(&need.key, actor, resource)?;
    if deletes_as_an_owner_above {
        return Ok(None);
    }
    Ok(Some(format!(
        "{} may not {} {} in {program}: {}",
        who(actor),
        verb(need.action),
        need.key,
        allowed(&writers)
    )))
}

pub(crate) fn writers<E>(
    key: &str,
    mut list: impl FnMut(&str) -> Result<Option<Ownership>, E>,
    mut resource: impl FnMut(&str) -> Result<Resource, E>,
) -> Result<Writers, E> {
    for at in ancestors(key) {
        let set = list(at)?;
        let Resource { owner, default } = resource(at)?;
        let Some(list) = set.or(default) else {
            continue;
        };
        return Ok(Writers::Listed {
            at: at.to_owned(),
            owner,
            list,
        });
    }
    Ok(Writers::Anyone)
}

fn owns_above<E>(
    key: &str,
    actor: &[Party],
    mut resource: impl FnMut(&str) -> Result<Resource, E>,
) -> Result<bool, E> {
    for at in ancestors(key).skip(1) {
        let owner = resource(at)?.owner;
        let owns = owner.is_some_and(|owner| actor.contains(&owner));
        if owns {
            return Ok(true);
        }
    }
    Ok(false)
}

fn verb(action: Action) -> &'static str {
    match action {
        Action::Write => "write",
        Action::Delete => "delete",
    }
}

fn who(actor: &[Party]) -> String {
    match actor {
        [] => "no one".into(),
        parties => parties
            .iter()
            .map(party)
            .collect::<Vec<_>>()
            .join(", sent by "),
    }
}

fn party(party: &Party) -> String {
    match party {
        Party::Account(number) => format!("account {number}"),
        Party::Program(program) => format!("program {program}"),
    }
}

fn allowed(writers: &Writers) -> String {
    let Writers::Listed { at, owner, list } = writers else {
        return "anyone may".into();
    };
    let owner = owner.as_ref().map(party);
    let listed = list
        .listed()
        .iter()
        .map(party)
        .collect::<Vec<_>>()
        .join(", ");
    let allows = match (list, owner) {
        (Ownership::Anyone, _) => "anyone".to_owned(),
        (Ownership::Owner, Some(owner)) => format!("only its owner, {owner}"),
        (Ownership::Owner, None) => "no one: it has no owner".to_owned(),
        (Ownership::Listed(_), Some(owner)) => format!("its owner, {owner}, and {listed}"),
        (Ownership::Listed(_), None) => listed,
    };
    format!("the list on {at} allows {allows}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_answers_to_the_nearest_list_on_it_or_above_it() {
        assert_eq!(
            ancestors("a/b/c").collect::<Vec<_>>(),
            ["a/b/c", "a/b", "a"]
        );
        assert_eq!(
            ancestors("/home/x").collect::<Vec<_>>(),
            ["/home/x", "/home"]
        );
        let owner = Party::Account(1);
        let resource = |at: &str| -> Result<Resource, ()> {
            Ok(match at {
                "a" => Resource::owned(owner.clone()),
                "a/b/c" => Resource {
                    owner: Some(Party::Account(2)),
                    default: Some(Ownership::Owner),
                },
                _ => Resource::default(),
            })
        };
        let set = |at: &str| -> Result<Option<Ownership>, ()> {
            Ok((at == "a").then_some(Ownership::Owner))
        };
        let above = writers("a/b", set, resource).unwrap();
        assert_eq!(
            above,
            Writers::Listed {
                at: "a".into(),
                owner: Some(owner.clone()),
                list: Ownership::Owner
            }
        );
        assert!(above.allows(std::slice::from_ref(&owner)));
        assert!(!above.allows(&[Party::Program("x".into())]));
        let defaulted = writers("a/b/c", set, resource).unwrap();
        assert!(defaulted.allows(&[Party::Account(2)]));
        assert!(!defaulted.allows(std::slice::from_ref(&owner)));
        assert_eq!(
            writers("z", set, resource).unwrap(),
            Writers::Anyone,
            "no list anywhere is anyone"
        );
    }
}
