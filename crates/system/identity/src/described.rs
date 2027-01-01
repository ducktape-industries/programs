//! How a person reads what several ops say alike: a change of an account, a computer's account, and what
//! is done as somebody who let another do it.
use abi::BlobId;
use describe::{Field, To, Value, field};

use crate::{AccountNumber, Answering, Change, Ownership, Party, WholeOp};

type Told = (String, Vec<Field>);

pub(crate) fn changed(number: AccountNumber, changes: &[Change]) -> Told {
    let told: Vec<Told> = changes.iter().map(change).collect();
    let title = match told.as_slice() {
        [(title, _)] => title.clone(),
        _ => "Change an account".to_owned(),
    };
    let fields = told.into_iter().flat_map(|(_, fields)| fields);
    let account = field("account", Value::Account(number));
    (title, std::iter::once(account).chain(fields).collect())
}

pub(crate) fn change(change: &Change) -> Told {
    let text = |text: &Option<String>| Value::text(text.as_deref().unwrap_or("—"));
    match change {
        Change::Name(name) => (
            format!("Set name · {name}"),
            vec![field("name", Value::text(name))],
        ),
        Change::Avatar(picture) => ("Set picture".into(), vec![field("avatar", shown(picture))]),
        Change::Bio(bio) => ("Set bio".into(), vec![field("bio", text(bio))]),
        Change::Status(status) => (
            match status.as_deref().map(str::trim) {
                None | Some("") => "Clear custom status".into(),
                Some(_) => "Set custom status".into(),
            },
            vec![field("status", text(status))],
        ),
        Change::Look { look, picture } => (
            format!("Set look · {look:?}"),
            vec![field("picture", shown(picture))],
        ),
        Change::Script(Some(script)) => (
            "Set script".into(),
            vec![
                field("calls", Value::Program(script.calls.clone())),
                field("config", Value::text(&script.config)),
            ],
        ),
        Change::Script(None) => ("Set script".into(), vec![field("script", Value::text("—"))]),
        Change::Answers(answering) => answered(answering),
    }
}

fn answered(answering: &Answering) -> Told {
    let (title, party) = match answering {
        Answering::Whole(ownership) => {
            let answers = field("answers", answers(ownership));
            return ("Set who it answers".into(), vec![answers]);
        }
        Answering::One {
            party,
            answered: true,
        } => ("Answer one more", party),
        Answering::One {
            party,
            answered: false,
        } => ("Stop answering", party),
        Answering::NarrowedTo(party) => ("Answer only whom it is told", party),
    };
    (title.into(), vec![field("party", named(party))])
}

fn shown(picture: &Option<BlobId>) -> Value {
    match picture {
        Some(blob) => Value::Hash(blob.digest().to_vec()),
        None => Value::text("—"),
    }
}

fn named(party: &Party) -> Value {
    match party {
        Party::Account(number) => Value::Account(*number),
        Party::Program(program) => Value::Program(program.clone()),
    }
}

fn answers(ownership: &Ownership) -> Value {
    let its_manager = Value::text("its manager");
    match ownership {
        Ownership::Owner => its_manager,
        Ownership::Listed(parties) => {
            let parties = parties.iter().map(named);
            Value::List(std::iter::once(its_manager).chain(parties).collect())
        }
        Ownership::Anyone => Value::text("anyone"),
    }
}

pub(crate) fn node(key: &[u8], acts: bool) -> Told {
    let fields = vec![
        field("key", Value::Key(key.to_vec())),
        field("acts", Value::Text(acts.to_string())),
    ];
    ("Computer account".into(), fields)
}

/// Ops sent as `person`: by whoever was entrusted with them, or for `by`, whom they agreed to ahead.
pub(crate) fn done_as(person: AccountNumber, by: Option<AccountNumber>, ops: &[WholeOp]) -> Told {
    let title = match by {
        Some(_) => "Do what someone agreed to ahead",
        None => "Act as someone who let you",
    };
    let told = |WholeOp { program, op }: &WholeOp| Value::Op {
        to: To::Program(program.clone()),
        op: op.clone(),
    };
    let ops = match ops {
        [one] => field("op", told(one)),
        several => field("ops", Value::List(several.iter().map(told).collect())),
    };
    let asked = by.map(|by| field("asked by", Value::Account(by)));
    let person = field("as", Value::Account(person));
    let fields = std::iter::once(person).chain(asked).chain([ops]);
    (title.into(), fields.collect())
}

/// An op of the program that sends this, done as `person` for `by`.
pub(crate) fn used(person: AccountNumber, by: Option<AccountNumber>, op: &str) -> Told {
    let person = field("as", Value::Account(person));
    let by = by.map(|by| field("by", Value::Account(by)));
    let op = field("op", Value::text(op));
    let fields = std::iter::once(person).chain(by).chain([op]);
    ("Use what someone was let do".into(), fields.collect())
}
