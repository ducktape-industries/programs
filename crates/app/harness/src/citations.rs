//! Agent message citations are navigable chat links, validated before relaying writes.
use ::program::{Error, QueryCtx, invalid, unexpected_reply};
use chat::{Block, Mark, Query, Reply};
use store::PageRequest;

pub(crate) fn validate(ctx: &QueryCtx, payload: &[u8]) -> Result<(), Error> {
    let blocks = match abi::decode::<chat::Op>(payload) {
        Ok(chat::Op::PostMessage { blocks, .. } | chat::Op::EditMessage { blocks, .. }) => blocks,
        _ => return Ok(()),
    };
    let mut text = String::new();
    let mut linked = Vec::new();
    for block in blocks {
        let spans = match block {
            Block::Paragraph(spans) | Block::Quote(spans) => spans,
            _ => continue,
        };
        text.push('\n');
        for span in spans {
            for mark in &span.marks {
                if let Mark::Link(target) = mark {
                    linked.extend(linked_message(target));
                }
            }
            let literal = span.marks.iter().any(|mark| match mark {
                Mark::Code => true,
                Mark::Link(target) => target == &span.text && linked_message(target).is_some(),
                _ => false,
            });
            if literal {
                text.push(' ');
            } else {
                text.push_str(&span.text);
            }
        }
    }
    if let Some(reference) = unlinked(ctx, &text, &linked)? {
        return Err(invalid(format!(
            "not posted: message citation {reference:?} needs a duck:// chat link. Write duck://<network-label>-<salt>/chat/<channel-id>/<seq> or [citation](duck://<network-label>-<salt>/chat/<channel-id>/<seq>). Use the network id from your instructions and the channel id and seq already returned by chat tools; no lookup is needed to construct it. Link each citation, not an unrelated message."
        )));
    }
    Ok(())
}

fn linked_message(target: &str) -> Option<(String, u64)> {
    let link = ducklink::Link::parse(target).ok()?;
    let message = link.program == chat::PROGRAM && link.tail.len() == 2;
    if !message {
        return None;
    }
    Some((link.tail[0].clone(), link.tail[1].parse().ok()?))
}

enum Form {
    Message,
    Room { explicit: bool },
}

struct Citation {
    text: String,
    room: Option<String>,
    seq: u64,
    form: Form,
}

fn unlinked(ctx: &QueryCtx, text: &str, links: &[(String, u64)]) -> Result<Option<String>, Error> {
    let words: Vec<_> = text
        .split(|ch: char| !ch.is_alphanumeric() && !"-_:/#".contains(ch))
        .filter(|word| !word.is_empty())
        .collect();
    let mut candidates = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let lower = word.trim_end_matches(':').to_ascii_lowercase();
        let marker = matches!(lower.as_str(), "msg" | "message");
        let number = marker
            .then(|| words.get(at + 1))
            .flatten()
            .and_then(|word| word.trim_start_matches('#').parse::<u64>().ok());
        if let Some(seq) = number {
            let qualifier = at
                .checked_sub(1)
                .map(|prior| words[prior].trim_start_matches('#'));
            candidates.push(Citation {
                text: format!("{word} {seq}"),
                room: qualifier.map(str::to_owned),
                seq,
                form: Form::Message,
            });
        }
        let separated = word
            .rsplit_once([':', '/'])
            .and_then(|(channel, seq)| Some((channel, seq.parse::<u64>().ok()?)));
        if let Some((channel, seq)) = separated {
            let channel = channel.trim_start_matches('#');
            let job_room = channel
                .strip_prefix("j-")
                .is_some_and(|rest| rest.parse::<u64>().is_ok());
            let explicit = job_room || word.starts_with('#');
            candidates.push(Citation {
                text: word.to_string(),
                room: Some(channel.to_owned()),
                seq,
                form: Form::Room { explicit },
            });
            continue;
        }
        let prefix = word.trim_end_matches(|ch: char| ch.is_ascii_digit());
        let compact = prefix.len() < word.len() && prefix.chars().any(char::is_alphabetic);
        if !compact {
            continue;
        }
        if let Ok(seq) = word[prefix.len()..].parse::<u64>() {
            candidates.push(Citation {
                text: word.to_string(),
                room: Some(prefix.trim_start_matches('#').to_owned()),
                seq,
                form: Form::Room { explicit: false },
            });
        }
    }
    if candidates.is_empty() {
        return Ok(None);
    }
    let mut names = std::collections::BTreeMap::<String, Vec<String>>::new();
    let mut page = PageRequest::default();
    loop {
        let channels = match ctx.query(chat::PROGRAM, &Query::Channels { page })? {
            Reply::Channels(channels) => channels,
            other => return Err(unexpected_reply(chat::PROGRAM, "Channels", &other)),
        };
        for info in channels.items {
            names
                .entry(info.channel.name)
                .or_default()
                .push(info.channel.id);
        }
        let Some(next) = channels.next else {
            break;
        };
        page = PageRequest {
            after: Some(next),
            ..PageRequest::default()
        };
    }
    for citation in candidates {
        let channel = citation.room.as_deref();
        let known = channel.and_then(|channel| names.get(channel));
        let job_room = channel.is_some_and(|channel| {
            channel
                .strip_prefix("j-")
                .is_some_and(|number| number.parse::<u64>().is_ok())
        });
        let named = known.is_some_and(|ids| ids.len() == 1);
        let (recognized, qualified) = match citation.form {
            Form::Message => (true, job_room || named),
            Form::Room { explicit } => (explicit || named, true),
        };
        if !recognized {
            continue;
        }
        let linked = links.iter().any(|(id, seq)| {
            let same_room =
                Some(id.as_str()) == channel || known.is_some_and(|ids| ids.contains(id));
            *seq == citation.seq && (!qualified || same_room)
        });
        if !linked {
            return Ok(Some(citation.text));
        }
    }
    Ok(None)
}
