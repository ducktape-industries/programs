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
        Op::RaiseCard { address, .. } => (
            "Put a card on this device's lock screen",
            vec![field("of", Value::text(address.clone()))],
        ),
        Op::LowerCard { address } => (
            "Take a card off this device's lock screen",
            vec![field("of", Value::text(address.clone()))],
        ),
        Op::Announced(activity) => (
            "Move the cards of what happened",
            vec![field("what", Value::text(activity.text.clone()))],
        ),
        Op::DropCards { cards } => (
            "Drop cards nothing can be sent to",
            vec![field("cards", Value::count(cards.len() as u64))],
        ),
        Op::DropDevices { devices } => (
            "Drop devices whose enrollment does not read",
            vec![field("devices", Value::count(devices.len() as u64))],
        ),
        Op::Seen { .. } => ("Say what was seen on this device", vec![]),
        Op::DropSeen { seen } => (
            "Take in what devices said was seen",
            vec![field("devices", Value::count(seen.len() as u64))],
        ),
        Op::Wait { waits } => (
            "Keep alerts back until they were seen or a minute passed",
            vec![field("accounts", Value::count(waits.len() as u64))],
        ),
        Op::Waited { waits } => (
            "Let the alerts go that waited long enough",
            vec![field("accounts", Value::count(waits.len() as u64))],
        ),
        Op::Send { wakes, .. } | Op::SendBatch { wakes, .. } => (
            "Hand the push relay a batch",
            vec![field("wakes", Value::count(wakes.len() as u64))],
        ),
    };
    Description {
        title: title.into(),
        fields,
    }
}
