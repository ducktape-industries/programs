//! [`describe`]: an op as a person reads it, a title and its fields. The
//! source of the `ducktape.describe` module this program ships
//! (`make wasm-programs`); the explorer shows it for every chat op.
use std::collections::BTreeMap;

use describe::{Description, Field, Value, field};

use crate::{Op, PostPolicy, Principal, dm_peers, is_direct};

#[allow(deprecated)]
pub fn describe(op: &Op) -> Description {
    let (title, channel, fields) = match op {
        Op::CreateChannel {
            channel_id,
            name,
            post_policy,
        } => ("Create channel", channel_id, created(name, post_policy)),
        Op::CreateDmChannel { counterpart, name } => {
            return Description {
                title: "Open a DM".into(),
                fields: vec![
                    field("with", Value::Account(*counterpart)),
                    field("name", Value::text(name)),
                ],
            };
        }
        Op::CreateForeignDm { counterpart, name } => {
            return Description {
                title: "Open a DM with a user of another network".into(),
                fields: vec![
                    field("with", Value::Account(*counterpart)),
                    field("name", Value::text(name)),
                ],
            };
        }
        Op::RenameChannel { channel_id, name } => (
            "Rename channel",
            channel_id,
            vec![field("name", Value::text(name))],
        ),
        Op::SetChannelArchived {
            channel_id,
            archived,
        } => (
            if *archived {
                "Archive channel"
            } else {
                "Unarchive channel"
            },
            channel_id,
            vec![],
        ),
        Op::SetMembership {
            channel_id,
            principal: who,
            member,
        } => (
            if *member {
                "Add member"
            } else {
                "Remove member"
            },
            channel_id,
            vec![field("member", principal_description(who))],
        ),
        Op::Join { channel_id, joined } => (
            if *joined {
                "Join channel"
            } else {
                "Leave channel"
            },
            channel_id,
            vec![],
        ),
        Op::CreateChannelInviting {
            channel_id,
            name,
            post_policy,
            meta,
            invited,
        } => {
            let mut fields = created(name, post_policy);
            fields.push(field("meta", entries(meta)));
            for who in invited {
                fields.push(field("invited", principal_description(who)));
            }
            ("Create channel", channel_id, fields)
        }
        Op::CreateChannelWithMeta {
            channel_id,
            name,
            post_policy,
            meta,
        } => {
            let mut fields = created(name, post_policy);
            fields.push(field("meta", entries(meta)));
            ("Create channel", channel_id, fields)
        }
        Op::SetChannelMeta {
            channel_id,
            key,
            value,
        } => (
            "Set channel meta",
            channel_id,
            vec![
                field("key", Value::text(key)),
                field("value", Value::text(value)),
            ],
        ),
        Op::SetChannelMetaOver {
            channel_id,
            key,
            value: Some(value),
            ..
        } => (
            "Set channel meta",
            channel_id,
            vec![
                field("key", Value::text(key)),
                field("value", Value::text(value)),
            ],
        ),
        Op::RemoveChannelMeta { channel_id, key }
        | Op::SetChannelMetaOver {
            channel_id,
            key,
            value: None,
            ..
        } => (
            "Remove channel meta",
            channel_id,
            vec![field("key", Value::text(key))],
        ),
        Op::AdoptOwners { kind, .. } => {
            return Description {
                title: format!("Record the owners of {kind} items"),
                fields: vec![field("kind", Value::text(kind))],
            };
        }
        Op::SetPostPolicy {
            channel_id,
            post_policy,
        } => (
            "Set posting",
            channel_id,
            vec![field("posting", Value::text(posting(post_policy)))],
        ),
        Op::Link { channel_id, peer } => match peer {
            Some(peer) => (
                "Link channel",
                channel_id,
                vec![
                    field("link", Value::text(peer.link.to_string())),
                    field("peer", Value::text(format!("#{}", peer.channel_id))),
                ],
            ),
            None => ("Unlink channel", channel_id, vec![]),
        },
        Op::Delivered {
            channel_id,
            message_id,
            delivery,
        } => {
            let became = match &delivery.result {
                Ok(_) => "delivered",
                Err(_) => "not delivered",
            };
            let fields = vec![
                field("message", Value::text(message_id)),
                field("to the peer", Value::text(became)),
            ];
            ("Tell what became of a post", channel_id, fields)
        }
        Op::SeatsDelivered {
            channel_id,
            account,
            after,
            delivery,
        } => {
            let became = match &delivery.result {
                Ok(_) => "delivered",
                Err(_) => "not delivered",
            };
            let fields = vec![
                field("for", Value::Account(*account)),
                field("after", Value::Account(*after)),
                field("to the peer", Value::text(became)),
            ];
            ("Tell what became of a page of seats", channel_id, fields)
        }
        Op::Pond { link, .. } => {
            return Description {
                title: "Open a joined network's pond room and greet it".into(),
                fields: vec![field("link", Value::text(link.to_string()))],
            };
        }
        Op::OpenPond { link } => {
            return Description {
                title: "Open a link's pond room".into(),
                fields: vec![field("link", Value::text(link.to_string()))],
            };
        }
        Op::CarryOn => {
            return Description {
                title: "Move chat's older rows on by a page".into(),
                fields: Vec::new(),
            };
        }
        Op::WriteDelivered {
            channel_id,
            write,
            delivery,
        } => {
            let became = match &delivery.result {
                Ok(_) => "taken",
                Err(_) => "not taken",
            };
            let mut fields = vec![field("by the peer", Value::text(became))];
            let message = write.message_id();
            fields.extend(message.map(|id| field("message", Value::text(id))));
            ("Tell what became of a write sent on", channel_id, fields)
        }
        Op::SetNewcomersRoom { channel_id } => {
            let (title, room) = match channel_id {
                Some(id) => ("Seat each new person in a room", room(id)),
                None => ("Seat new people in no room", Value::text("—")),
            };
            return Description {
                title: title.into(),
                fields: vec![field("channel", room)],
            };
        }
        Op::LetDirect { network, may } => {
            let title = match may {
                true => "Let another network's people write to people here directly",
                false => "Let another network's people write in the shared room alone",
            };
            return Description {
                title: title.into(),
                fields: vec![field("network", Value::bytes(network))],
            };
        }
        Op::Hear {
            channel_id,
            address,
            on,
        } => {
            let title = match on {
                true => "Have a room told what happens somewhere",
                false => "Tell a room no more what happens somewhere",
            };
            let fields = vec![field("where", Value::text(address))];
            (title, channel_id, fields)
        }
        Op::Announced(activity) => {
            return Description {
                title: format!("Hear activity {}", activity.n),
                fields: vec![field("what happened", Value::text(&activity.text))],
            };
        }
        Op::Transferred { event } => {
            let crate::KeyEvent::Transferred { key } = event;
            return Description {
                title: "Hear that a room was handed to another owner".into(),
                fields: vec![field("key", Value::bytes(key))],
            };
        }
        Op::News(told) => (
            "Tell the other network of a sealed direct room",
            &told.id,
            vec![field("with", Value::Account(told.theirs))],
        ),
        Op::NewsDelivered {
            channel_id,
            delivery,
            ..
        } => {
            let became = match &delivery.result {
                Ok(_) => "taken",
                Err(_) => "not taken",
            };
            let fields = vec![field("by the other network", Value::text(became))];
            (
                "Tell what became of a sealed room's news",
                channel_id,
                fields,
            )
        }
        Op::Fetched { request, .. } => {
            return Description {
                title: "Hear what became of a chunk fetched for a write from afar".into(),
                fields: vec![field("request", Value::text(request.to_string()))],
            };
        }
        Op::WithdrawOffers { channel_id, .. } => (
            "Withdraw the files offered to a room's former link",
            channel_id,
            Vec::new(),
        ),
        Op::Told(told) => (
            "Hear a write in a room",
            &told.id,
            vec![field("message", Value::text(&told.message_id))],
        ),
        Op::Written(written) => (
            "Hear a write in a room",
            &written.id,
            vec![field("message", Value::text(&written.message_id))],
        ),
        Op::DeleteMessage { channel_id, .. } => (
            "Delete a message as the room's moderator",
            channel_id,
            vec![],
        ),
        Op::Handed { .. } => {
            return Description {
                title: "Let go of history conversations took over".into(),
                fields: vec![],
            };
        }
    };
    let (shown, held) = match op {
        Op::CreateChannel { name, .. }
        | Op::CreateChannelWithMeta { name, .. }
        | Op::CreateChannelInviting { name, .. } => {
            (format!("#{name}"), Value::Text(room_title(channel)))
        }
        _ => (room_title(channel), room(channel)),
    };
    let mut all = vec![field("channel", held)];
    all.extend(between(channel));
    all.extend(fields);
    Description {
        title: format!("{title} · {shown}"),
        fields: all,
    }
}

fn posting(post_policy: &PostPolicy) -> &'static str {
    match post_policy {
        PostPolicy::Open => "open",
        PostPolicy::MembersOnly => "members only",
    }
}

fn created(name: &str, post_policy: &PostPolicy) -> Vec<Field> {
    vec![
        field("name", Value::text(name)),
        field("posting", Value::text(posting(post_policy))),
    ]
}

fn entries(meta: &BTreeMap<String, String>) -> Value {
    Value::List(
        meta.iter()
            .map(|(key, value)| Value::text(format!("{key}: {value}")))
            .collect(),
    )
}

fn room_title(channel_id: &str) -> String {
    match is_direct(channel_id) {
        true => "DM".into(),
        false => format!("#{channel_id}"),
    }
}

fn room(channel_id: &str) -> Value {
    let said = room_title(channel_id);
    match is_direct(channel_id) {
        true => Value::Text(said),
        false => Value::Item {
            program: crate::PROGRAM.to_owned(),
            path: vec![channel_id.to_owned()],
            said,
        },
    }
}

fn between(channel_id: &str) -> Option<Field> {
    let (one, other) = dm_peers(channel_id)?;
    let peers = vec![Value::Account(one), Value::Account(other)];
    Some(field("between", Value::List(peers)))
}

fn principal_description(principal: &Principal) -> Value {
    match principal {
        Principal::Account(number) => Value::Account(*number),
        Principal::Root => Value::text("system"),
    }
}
