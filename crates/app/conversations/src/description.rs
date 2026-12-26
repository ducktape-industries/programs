//! [`describe`]: an op as a person reads it, a title and its fields. The source of the
//! `ducktape.describe` module this program ships (`make wasm-programs`); the explorer shows it.
use describe::{Description, Field, Value, field};

use crate::{Address, Notices, Op, Principal, Resource, notice_text, plain_text};

fn resource_field(resource: &Resource) -> Field {
    field(
        "on",
        Value::text(format!(
            "{} {} {}",
            resource.program, resource.kind, resource.id
        )),
    )
}

fn at_fields(at: &Address) -> Vec<Field> {
    let mut fields = vec![resource_field(&at.resource)];
    if !at.anchor.is_empty() {
        let parts = at
            .anchor
            .iter()
            .map(|part| format!("{} {}", part.kind, part.id));
        fields.push(field(
            "at",
            Value::text(parts.collect::<Vec<_>>().join(" / ")),
        ));
    }
    fields
}

fn seq(seq: u64) -> Field {
    field("seq", Value::text(seq.to_string()))
}

fn principal(principal: &Principal) -> Value {
    match principal {
        Principal::Account(number) => Value::Account(*number),
        Principal::Root => Value::text("system"),
    }
}

fn notices(notices: &Option<Notices>) -> Value {
    Value::text(match notices {
        None => "default",
        Some(Notices::Mentions) => "mentions",
        Some(Notices::Off) => "off",
    })
}

fn said(title: &str, mut fields: Vec<Field>, text: String) -> Description {
    fields.push(field("text", Value::Text(text)));
    Description {
        title: title.into(),
        fields,
    }
}

pub fn describe(op: &Op) -> Description {
    let (title, fields): (&str, Vec<Field>) = match op {
        Op::Post { at, blocks, .. } => return said("Post", at_fields(at), plain_text(blocks)),
        Op::PostText { at, text, .. } => {
            return said(
                "Post",
                at_fields(at),
                plain_text(&crate::parse_message(text)),
            );
        }
        Op::Notify {
            at, notice, text, ..
        } => {
            let mut fields = at_fields(at);
            let concerns = notice
                .concerns
                .iter()
                .map(|account| Value::Account(*account));
            fields.push(field("for", Value::List(concerns.collect())));
            let body = text
                .as_deref()
                .map(|text| plain_text(&crate::parse_message(text)));
            let said_text = match body.filter(|body| !body.is_empty()) {
                Some(body) => format!("{} {body}", notice_text(notice)),
                None => notice_text(notice),
            };
            return self::said("Notice", fields, said_text);
        }
        Op::Edit {
            resource,
            seq: at,
            blocks,
            ..
        }
        | Op::EditOver {
            resource,
            seq: at,
            blocks,
            ..
        } => {
            return said(
                "Edit message",
                vec![resource_field(resource), seq(*at)],
                plain_text(blocks),
            );
        }
        Op::Delete { resource, seq: at } => {
            ("Delete message", vec![resource_field(resource), seq(*at)])
        }
        Op::Report {
            resource,
            seq: at,
            note,
        } => {
            let mut fields = vec![resource_field(resource)];
            fields.extend(at.map(seq));
            fields.extend(note.as_ref().map(|note| field("note", Value::text(note))));
            ("Report to the network's operators", fields)
        }
        Op::SettleReport { number } => (
            "Settle a report",
            vec![field("report", Value::text(number.to_string()))],
        ),
        Op::KeepDrafts { drafts } => (
            "Keep unsent words for your other devices",
            vec![field("drafts", Value::text(drafts.len().to_string()))],
        ),
        Op::React {
            resource,
            seq: at,
            emoji,
            on,
        } => (
            if *on { "React" } else { "Take back a reaction" },
            vec![
                resource_field(resource),
                seq(*at),
                field("emoji", Value::text(emoji)),
            ],
        ),
        Op::AddEmoji { name, .. } => ("Add custom emoji", vec![field("name", Value::text(name))]),
        Op::RemoveEmoji { name } => (
            "Remove custom emoji",
            vec![field("name", Value::text(name))],
        ),
        Op::Save {
            resource,
            seq: at,
            saved,
        } => (
            if *saved {
                "Save message"
            } else {
                "Unsave message"
            },
            vec![resource_field(resource), seq(*at)],
        ),
        Op::Listen {
            resource,
            listening,
        } => (
            if *listening {
                "Listen"
            } else {
                "Stop listening"
            },
            vec![resource_field(resource)],
        ),
        Op::SetNotices {
            resource,
            notices: chosen,
        } => (
            "Set notices",
            vec![resource_field(resource), field("notices", notices(chosen))],
        ),
        Op::Watch { resource, watching } => (
            if *watching { "Watch" } else { "Stop watching" },
            vec![resource_field(resource)],
        ),
        Op::ChooseForMany {
            accounts,
            resource,
            listening,
            notices: chosen,
        } => (
            "Choose what many hear",
            vec![
                resource_field(resource),
                field(
                    "accounts",
                    Value::List(
                        accounts
                            .iter()
                            .map(|account| Value::Account(*account))
                            .collect(),
                    ),
                ),
                field("listening", Value::text(listening.to_string())),
                field("notices", notices(chosen)),
            ],
        ),
        Op::Follow {
            resource,
            account,
            following,
        } => (
            if *following { "Follow" } else { "Unfollow" },
            vec![
                resource_field(resource),
                field("account", Value::Account(*account)),
            ],
        ),
        Op::Take { resource, thread } => ("Hold a place", place(resource, thread)),
        Op::Release { resource, thread } => ("Let go of a place", place(resource, thread)),
        Op::Break { resource, thread } => ("End the holds on a place", place(resource, thread)),
        Op::WatchPlaces { .. } => ("Drop a kept place watch", vec![]),
        Op::WatchPosts { .. } => ("Drop a kept post watch", vec![]),
        Op::DropWatches => ("Drop the watches kept from before", vec![]),
        Op::PublishKeyPackages { key_packages, .. } => (
            "Publish key packages",
            vec![field(
                "packages",
                Value::text(key_packages.len().to_string()),
            )],
        ),
        Op::SealGroup { resource } => ("Seal a conversation", vec![resource_field(resource)]),
        Op::RestartGroup {
            resource,
            generation,
        } => (
            "Start a sealed conversation's group again",
            vec![
                resource_field(resource),
                field("generation", Value::text(generation.to_string())),
            ],
        ),
        Op::Commit { resource, .. } => ("Commit to a sealed group", vec![resource_field(resource)]),
        Op::Enter { resource, .. } => (
            "Enter a sealed group (refused: a device reads by its account's leaf)",
            vec![resource_field(resource)],
        ),
        Op::OpenDoor { resource, .. } => (
            "Keep a sealed group's door (refused: a group keeps none)",
            vec![resource_field(resource)],
        ),
        Op::IndexSeats { limit } => (
            "Note which key each account leaf stands on",
            vec![field("limit", Value::text(limit.to_string()))],
        ),
        Op::CarryOn => ("Move conversations' older rows on by a page", Vec::new()),
        Op::IndexThreadLinks { limit } => (
            "Note the links each thread's older messages write",
            vec![field("limit", Value::text(limit.to_string()))],
        ),
        Op::SealDevices { program, .. } => (
            "Start your device group",
            vec![field("program", Value::text(program))],
        ),
        Op::CommitDevices { program, .. } => (
            "Commit to your device group",
            vec![field("program", Value::text(program))],
        ),
        Op::Archive {
            resource, epoch, ..
        }
        | Op::ArchiveAt {
            resource, epoch, ..
        }
        | Op::ArchiveThere {
            resource, epoch, ..
        } => (
            "Archive a sealed epoch",
            vec![
                resource_field(resource),
                field("epoch", Value::text(epoch.to_string())),
            ],
        ),
        Op::AccountKey { program, .. } => (
            "Set your account leaf key",
            vec![field("program", Value::text(program))],
        ),
        Op::PublishAccountKeyPackages { program, .. } => (
            "Publish your account leaf's KeyPackages",
            vec![field("program", Value::text(program))],
        ),
        Op::PostMls { at, .. } | Op::PostAccountMls { at, .. } => ("Sealed post", at_fields(at)),
        Op::Rejoin { resource } => ("Rejoin a sealed group", vec![resource_field(resource)]),
        Op::Sweep { limit } => (
            "Sweep sealed bodies",
            vec![field("limit", Value::text(limit.to_string()))],
        ),
        Op::PrepareLive { resource } => ("Open typing", vec![resource_field(resource)]),
        Op::Register { .. } => ("Make resources discussable", vec![]),
        Op::RegisterHearing { .. } => ("Say who hears its resources", vec![]),
        Op::RegisterMembers { .. } => ("Say who takes part in its resources", vec![]),
        Op::RegisterNaming { .. } => ("Say who may be named in its resources", vec![]),
        Op::RegisterWritten { .. } => ("Say which op hears the writes at its resources", vec![]),
        Op::RegisterPartLabel { .. } => ("Say what the parts of its resources are called", vec![]),
        Op::RegisterPlaceOf { .. } => ("Say where its objects are discussed", vec![]),
        Op::RegisterLinkPlace { .. } => ("Say which place its links name", vec![]),
        Op::RegisterLinking { .. } => ("Say which of its things link a message", vec![]),
        Op::Transcribed { message_id, .. } => (
            "Take in what a message's voice says",
            vec![field("message", Value::text(message_id))],
        ),
        Op::WriteDown { resource, seq } => (
            "Write down a message's voice",
            vec![
                resource_field(resource),
                field("seq", Value::text(seq.to_string())),
            ],
        ),
        Op::ShowWebPage {
            resource,
            seq,
            address,
            page,
        } => {
            let shown = page.as_ref().and_then(|page| page.read());
            let shown = shown.map(|page| field("title", Value::text(page.title)));
            let message = vec![
                resource_field(resource),
                field("seq", Value::text(seq.to_string())),
                field("address", Value::text(address)),
            ];
            let does = match page {
                Some(_) => "Show what a web page a message links says of itself",
                None => "Take a web page off a message",
            };
            (does, message.into_iter().chain(shown).collect())
        }
        Op::RegisterSealing { .. } => ("Say which resources take sealed posts alone", vec![]),
        Op::AskKeys { resource } => (
            "Ask another network for a person's invite key",
            vec![resource_field(resource)],
        ),
        Op::TakeNews { resource, .. } => (
            "Take another network's news of a sealed conversation",
            vec![resource_field(resource)],
        ),
        Op::NewsRefused { resource, .. } => (
            "Undo what another network refused of a sealed conversation",
            vec![resource_field(resource)],
        ),
        Op::AnswerAsks { program, account } => (
            "Answer an ask for an invite key",
            vec![
                field("program", Value::text(program)),
                field("account", Value::Account(*account)),
            ],
        ),
        Op::Switch { switch, on } => (
            "Turn a conversation switch",
            vec![
                field("switch", Value::text(format!("{switch:?}"))),
                field("on", Value::text(on.to_string())),
            ],
        ),
        Op::Retell { kind, id } => (
            "Retell a resource's access",
            vec![
                field("kind", Value::text(kind)),
                field("id", Value::text(id)),
            ],
        ),
        Op::Move { program, limit } => (
            "Take over a program's history",
            vec![
                field("program", Value::text(program)),
                field("limit", Value::text(limit.to_string())),
            ],
        ),
        Op::Relay {
            resource,
            author,
            write,
        } => {
            let mut fields = at_fields(&crate::Address::of(resource.clone()));
            fields.push(field("author", principal(author)));
            let (title, text) = match write {
                crate::Carried::Post { blocks, .. } => ("Relayed post", plain_text(blocks)),
                crate::Carried::Notify { notice, .. } => ("Relayed notice", notice.subject.clone()),
                crate::Carried::Edit { blocks, .. } => ("Relayed edit", plain_text(blocks)),
                crate::Carried::Delete { message_id } => ("Relayed delete", message_id.clone()),
                crate::Carried::React { emoji, .. } => ("Relayed reaction", emoji.clone()),
                crate::Carried::Sealed { message_id, .. } => {
                    ("Relayed sealed post", message_id.clone())
                }
            };
            return said(title, fields, text);
        }
        Op::Migrate { height, .. } => (
            "Migrate (refused: renames are followed as they land)",
            vec![field("height", Value::text(height.to_string()))],
        ),
        Op::RetireTurns { limit } => (
            "Retire the turn's older rows",
            vec![field("limit", Value::text(limit.to_string()))],
        ),
        Op::FillDiscussions { limit, .. } => (
            "Note discussions (refused: each is noted as it lands)",
            vec![field("limit", Value::text(limit.to_string()))],
        ),
    };
    Description {
        title: title.into(),
        fields,
    }
}

fn place(resource: &Resource, thread: &Option<u64>) -> Vec<Field> {
    let mut fields = vec![resource_field(resource)];
    if let Some(root) = thread {
        fields.push(field("thread", Value::text(root.to_string())));
    }
    fields
}
