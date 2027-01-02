//! Describe push changes without displaying sealed enrollment data.
use crate::Op;
use describe::{Description, Value, field};

pub fn describe(op: &Op) -> Description {
    let (title, fields) = match op {
        Op::SetRoute { route: None } => ("Revoke the push sender", vec![]),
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
        Op::Enroll { .. } => ("Register this device for push", vec![]),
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
        Op::RouteThrough { network, key } => (
            "Send phone notices through a linked workspace's relay",
            vec![
                field("network", Value::text(abi::hex(network))),
                field("sender", Value::text(abi::hex(key))),
            ],
        ),
        Op::RelaySaid { delivery } => (
            "Take a linked workspace's answer about its relay",
            vec![field("link", Value::count(delivery.to))],
        ),
        Op::AskOver { link } => (
            "Ask a linked workspace for its relay",
            vec![field("link", Value::count(*link))],
        ),
        Op::SetLimit { a_day, network } => {
            let title = match (a_day, network) {
                (Some(_), None) => {
                    "Limit the phone notifications each connected workspace may send"
                }
                (Some(_), Some(_)) => {
                    "Limit the phone notifications one connected workspace may send"
                }
                (None, None) => "Take off the limit on connected workspaces' phone notifications",
                (None, Some(_)) => "Hold one connected workspace to the limit all of them have",
            };
            let most = a_day.map(|most| field("a day", Value::count(most)));
            let of = network.map(|network| field("network", Value::text(abi::hex(&network))));
            (title, most.into_iter().chain(of).collect())
        }
        Op::Tally { of } => (
            "Say how many phone notifications connected workspaces sent",
            vec![field("workspaces", Value::count(of.len() as u64))],
        ),
        Op::SendBatch { wakes, .. } => (
            "Hand the push relay a batch",
            vec![field("wakes", Value::count(wakes.len() as u64))],
        ),
    };
    Description {
        title: title.into(),
        fields,
    }
}
