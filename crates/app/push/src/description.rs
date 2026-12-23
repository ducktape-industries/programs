//! Describe push changes without displaying sealed enrollment data.
use crate::Op;
use describe::{Description, Value, field};

pub fn describe(op: &Op) -> Description {
    let (title, fields) = match op {
        Op::SetSender { .. } | Op::SetRoute { route: None } => ("Revoke the push sender", vec![]),
        Op::SetRoute { route: Some(route) } => {
            let via = match route.link {
                Some(link) => format!("link {link}"),
                None => "local".into(),
            };
            (
                "Set the push sender",
                vec![
                    field("link", Value::text(via)),
                    field("relay", Value::text(route.relay.at.clone())),
                    field("sender", Value::text(abi::hex(&route.key))),
                ],
            )
        }
        Op::Delegated { key: Some(_) } => ("Accept a peer's push sender", vec![]),
        Op::Delegated { key: None } => ("Revoke a peer's push sender", vec![]),
        Op::Register { .. } | Op::Enroll { .. } => ("Register this device for push", vec![]),
        Op::Unregister => ("Stop push to this device", vec![]),
        Op::Send { wakes, .. } => (
            "Hand the push relay a batch",
            vec![field("wakes", Value::count(wakes.len() as u64))],
        ),
    };
    Description {
        title: title.into(),
        fields,
    }
}
