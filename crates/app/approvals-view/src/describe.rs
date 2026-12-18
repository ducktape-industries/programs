//! The op a request suggests, in its program's own words: the host's describe of it, else its
//! variant and arguments as the program's interface reads them. A vote's op is the op its role's
//! program runs once the validators carry it.
use approvals::Target;
use view::Host;
use view::methods::{Description, ProgramDescribe, Value};
use view::prelude::*;

use crate::words;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Said {
    Described {
        program: String,
        vote: Option<String>,
        title: String,
        fields: Vec<(String, String)>,
    },
    Unread(String),
}

pub(crate) async fn target(host: &Host, target: &Target) -> Said {
    let (program, vote, bytes) = match target {
        Target::Op { program, payload } => (program.clone(), None, payload.clone()),
        Target::Choice {
            program, approve, ..
        } => (program.clone(), None, approve.clone()),
        Target::Vote { role, op } => match role_program(host, role).await {
            Ok(program) => (program, Some(role.clone()), op.clone()),
            Err(why) => return Said::Unread(why),
        },
    };
    match described(host, &program, &bytes).await {
        Ok(description) => Said::Described {
            program,
            vote,
            title: description.title,
            fields: (description.fields.into_iter())
                .map(|field| (field.label, shown(&field.value)))
                .collect(),
        },
        Err(why) => Said::Unread(why),
    }
}

async fn role_program(host: &Host, role: &str) -> Result<String, String> {
    let roles = host.query(programs::ask::Roles).await;
    let roles = roles.map_err(|refusal| design::sentence(&refusal))?;
    roles
        .get(role)
        .cloned()
        .ok_or_else(|| words::role_unbound(role))
}

async fn described(host: &Host, program: &str, bytes: &[u8]) -> Result<Description, String> {
    let asked = host.ask::<ProgramDescribe>((program.to_owned(), bytes.to_vec()));
    if let Some(said) = asked.await.ok().flatten() {
        return Ok(said);
    }
    let interface = view::schema::read(host, program)
        .await
        .map_err(|unread| words::unread(&unread))?;
    let decoded = interface
        .decode_op(bytes)
        .map_err(|fault| fault.to_string())?;
    Ok(read_by_schema(program, decoded))
}

pub(crate) fn read_by_schema(program: &str, decoded: serde_json::Value) -> Description {
    let (variant, arguments) = match decoded {
        serde_json::Value::String(name) => (name, serde_json::Value::Null),
        serde_json::Value::Object(only) => only.into_iter().next().unwrap_or_default(),
        other => (String::new(), other),
    };
    let fields = match arguments {
        serde_json::Value::Null => Vec::new(),
        serde_json::Value::Object(named) => (named.into_iter())
            .map(|(label, value)| view::methods::Field {
                label,
                value: Value::Text(argument(value)),
            })
            .collect(),
        whole => vec![view::methods::Field {
            label: words::ARGUMENTS.to_owned(),
            value: Value::Text(argument(whole)),
        }],
    };
    Description {
        title: words::op_of(program, &variant),
        fields,
    }
}

fn argument(value: serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}

pub(crate) fn shown(value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Account(number) => words::account(*number),
        Value::Key(bytes) | Value::Hash(bytes) => design::preview(bytes),
        Value::Program(name) => name.clone(),
        Value::Amount { value, decimals } => amount(*value, *decimals),
        Value::Time(millis) => design::day(*millis),
        Value::Bytes { len, preview } => words::bytes_of(*len, &design::preview(preview)),
        Value::List(items) => {
            let items: Vec<String> = items.iter().map(shown).collect();
            items.join(", ")
        }
    }
}

fn amount(value: u128, decimals: u8) -> String {
    let width = usize::from(decimals);
    match 10u128.checked_pow(u32::from(decimals)) {
        Some(scale) if decimals > 0 => format!("{}.{:0width$}", value / scale, value % scale),
        _ => value.to_string(),
    }
}
