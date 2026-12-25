//! [`describe`]: an op as a person reads it, a title and its fields. The
//! source of the `ducktape.describe` module this program ships
//! (`make wasm-programs`); the explorer shows it for every chat op.
use std::collections::BTreeMap;

use describe::{Description, Field, Value, field};

use conversations_contract::{notice_text, plain_text};

use crate::{Op, PeerMessage, PeerWrite, PostPolicy, Principal, dm_peers, is_direct};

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
        Op::JoinEveryone { .. } => {
            return Description {
                title: "Join every account to the rooms open to every poster".to_owned(),
                fields: vec![],
            };
        }
        Op::UnjoinRevoked { .. } => {
            return Description {
                title: "Take back the seats JoinEveryone gave accounts that hold no key".to_owned(),
                fields: vec![],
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
        Op::FromPeer { channel_id, write } => {
            let (title, fields) = from_peer(write);
            (title, channel_id, fields)
        }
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
        Op::RegisterExisting { .. } => {
            return Description {
                title: "Register the rooms made before with the workspace".into(),
                fields: Vec::new(),
            };
        }
        Op::NoteOpened { .. } => {
            return Description {
                title: "Note which rooms are not archived".into(),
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
                Some(id) => ("Seat each new person in a room", room_title(id)),
                None => ("Seat new people in no room", "—".to_owned()),
            };
            return Description {
                title: title.into(),
                fields: vec![field("channel", Value::text(room))],
            };
        }
        Op::Announced(activity) => {
            return Description {
                title: format!("Hear activity {}", activity.n),
                fields: vec![field("what happened", Value::text(&activity.text))],
            };
        }
        Op::Transferred { event } => {
            let ownership_contract::KeyEvent::Transferred { key } = event;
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
        Op::Discuss => {
            return Description {
                title: "Tell conversations how to ask chat about its rooms".into(),
                fields: vec![],
            };
        }
        Op::Handed { .. } => {
            return Description {
                title: "Let go of history conversations took over".into(),
                fields: vec![],
            };
        }
    };
    let mut all = channel_description_fields(channel);
    all.extend(fields);
    let shown = match op {
        Op::CreateChannel { name, .. }
        | Op::CreateChannelWithMeta { name, .. }
        | Op::CreateChannelInviting { name, .. } => format!("#{name}"),
        _ => room_title(channel),
    };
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

fn channel_description_fields(channel_id: &str) -> Vec<Field> {
    let mut fields = vec![field("channel", Value::Text(room_title(channel_id)))];
    fields.extend(dm_peers(channel_id).map(|(a, b)| {
        field(
            "between",
            Value::List(vec![Value::Account(a), Value::Account(b)]),
        )
    }));
    fields
}

fn principal_description(principal: &Principal) -> Value {
    match principal {
        Principal::Account(number) => Value::Account(*number),
        Principal::Root => Value::text("system"),
    }
}

fn named(message: &PeerMessage) -> Field {
    let named = match message {
        PeerMessage::Here(id) => format!("{id}, here"),
        PeerMessage::There(id) => format!("{id}, there"),
    };
    field("message", Value::text(named))
}

fn from_peer(write: &PeerWrite) -> (&'static str, Vec<Field>) {
    match write {
        PeerWrite::Post {
            message_id, blocks, ..
        } => (
            "Post from a linked channel",
            vec![
                field("text", Value::Text(plain_text(blocks))),
                field("message", Value::text(message_id)),
            ],
        ),
        PeerWrite::Notify {
            message_id, notice, ..
        } => (
            "Notice from a linked channel",
            vec![
                field("text", Value::Text(notice_text(notice))),
                field("message", Value::text(message_id)),
            ],
        ),
        PeerWrite::Edit {
            message, blocks, ..
        } => (
            "Edit from a linked channel",
            vec![
                named(message),
                field("text", Value::Text(plain_text(blocks))),
            ],
        ),
        PeerWrite::Delete { message } => ("Delete from a linked channel", vec![named(message)]),
        PeerWrite::React { message, emoji, on } => (
            match on {
                true => "Reaction from a linked channel",
                false => "Reaction taken back from a linked channel",
            },
            vec![named(message), field("emoji", Value::text(emoji))],
        ),
        PeerWrite::Seats { seated, risen, .. } => (
            "Seats from a linked channel",
            vec![
                field("seated", Value::count(seated.len() as u64)),
                field("risen", Value::count(risen.len() as u64)),
            ],
        ),
    }
}
