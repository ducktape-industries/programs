//! Each place tells a conversation its rules and those that hold there from elsewhere, before a
//! message and as work starts or resumes there. Only places everybody reads lend their rules.
//! The conversation remembers what it has heard from each, not what its agent made of it.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, code};
use access_role::Reader;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::{Address, Head, Resource};
use resource_trait::{Access, Readers};

use crate::state::{FRAMES, HELD, HELD_CONTINUATIONS, PLACES, RULES_TOLD};
use crate::turns::{continue_turn, goes_with_the_request};
use crate::{Body, HarnessNotice, Place, RoomRules, ThreadRow};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Told {
    Text(String),
    File { path: String, file: BlobId },
    Unread { path: String },
}

struct Rule {
    channel: String,
    now: Option<Told>,
    holds_at: Option<String>,
}

fn rules(ctx: &QueryCtx, channel: &str, thread: Option<&ThreadRow>) -> Result<Vec<Rule>, Error> {
    let here = crate::timelines::address_of(channel)?.resource;
    let here = crate::place_names::now_named(ctx, &here)?;
    let access = match thread {
        Some(thread) => crate::readers::read(ctx, thread.agent, &here.program, |ctx| {
            resource_trait::access(ctx, &here)
        }),
        None => resource_trait::access(ctx, &here),
    };
    let Ok(Some(access)) = access else {
        return Ok(Vec::new());
    };
    if thread.is_some_and(|row| !access.readers.admit(row.agent)) {
        return Ok(Vec::new());
    }
    let mut rules = Vec::new();
    if let Ok(Some(one)) = rule(ctx, thread, &here, Some(access), channel.to_owned(), None) {
        rules.push(one);
    }
    let mut seen = std::collections::BTreeSet::from([channel.to_owned()]);
    for other in resource_trait::keeps_to(ctx, &here).unwrap_or_default() {
        let Ok(in_rows) = crate::place_names::resource(ctx, other.clone()) else {
            continue;
        };
        let key = crate::timelines::of(&Address::of(in_rows));
        if !seen.insert(key.clone()) {
            continue;
        }
        let Ok(lent) = public(ctx, &other) else {
            continue;
        };
        if lent.is_none() && thread.is_some_and(|row| hears(ctx, row, &key)) {
            continue;
        }
        if let Ok(Some(one)) = rule(ctx, thread, &other, lent, key, Some(channel)) {
            rules.push(one);
        }
    }
    Ok(rules)
}

fn public(ctx: &QueryCtx, at: &Resource) -> Result<Option<Access>, Error> {
    if access_role::kept_from(ctx, Reader::Key(Vec::new()), &at.program)? {
        return Ok(None);
    }
    Ok(resource_trait::access(ctx, at)?.filter(|access| access.readers == Readers::Anyone))
}

fn hears(ctx: &QueryCtx, row: &ThreadRow, channel: &str) -> bool {
    let heard = PLACES.get(ctx, &(row.agent, channel.to_owned()));
    matches!(heard, Ok(Some(thread)) if thread == row.id)
}

fn rule(
    ctx: &QueryCtx,
    thread: Option<&ThreadRow>,
    at: &Resource,
    access: Option<Access>,
    channel: String,
    holds_at: Option<&str>,
) -> Result<Option<Rule>, Error> {
    let mut text = access
        .as_ref()
        .and_then(|access| access.rules.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if text.is_some() {
        match sealed(at, &messaging_trait::heads(ctx, vec![at.clone()])?) {
            Some(false) => {}
            Some(true) => text = None,
            None => return Ok(None),
        }
    }
    let known = || thread.is_some_and(|row| RULES_TOLD.has(ctx, &(row.id, channel.clone())));
    if text.is_none() && !known() {
        return Ok(None);
    }
    let reader = match (holds_at, thread) {
        (Some(_), _) => Some(Reader::Key(Vec::new())),
        (None, row) => row.map(|row| Reader::Account(row.agent)),
    };
    let now = text.map(|s| told(ctx, s, reader)).transpose()?;
    Ok(Some(Rule {
        channel,
        now,
        holds_at: holds_at.map(str::to_owned),
    }))
}

fn sealed(at: &Resource, heads: &[Head]) -> Option<bool> {
    match heads {
        [head] if head.at.resource == *at => head.sealed,
        _ => None,
    }
}

fn name(ctx: &QueryCtx, channel: &str) -> Result<String, Error> {
    let at = Address::of(crate::timelines::address_of(channel)?.resource);
    let label = crate::messages::described(ctx, &at)?.and_then(|described| described.label);
    Ok(label.map_or_else(|| channel.to_owned(), |label| label.title))
}

pub(crate) fn files(ctx: &QueryCtx, channel: &str) -> Result<Vec<String>, Error> {
    Ok(Bound(rules(ctx, channel, None)?).files().collect())
}

#[derive(Default)]
pub(crate) struct Bound(Vec<Rule>);

impl Bound {
    pub(crate) fn files(&self) -> impl Iterator<Item = String> {
        self.0.iter().filter_map(|rule| match rule.now.as_ref()? {
            Told::File { path, .. } => Some(path.clone()),
            Told::Text(_) | Told::Unread { .. } => None,
        })
    }

    pub(crate) fn tell(self, ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
        for one in self.0 {
            if let Some(notice) = telling(ctx, thread.id, one)? {
                goes_with_the_request(ctx, thread, Body::Harness { notice })?;
            }
        }
        Ok(())
    }
}

pub(crate) fn where_bound(ctx: &ExecCtx, thread: &ThreadRow, again: bool) -> Result<Bound, Error> {
    let first = crate::conversations::binding(ctx, thread)?;
    let mut also = crate::conversations::also(ctx, thread.id)?;
    if again {
        let through = crate::whole_turns::TOLD
            .get(ctx, &thread.id)?
            .unwrap_or(thread.seen);
        forget_through(ctx, thread.id, through)?;
        also.extend(crate::whole_turns::heard_at(ctx, thread.id)?);
    }
    let mut rooms = std::collections::BTreeSet::new();
    let mut bound = Vec::new();
    for room in first.iter().chain(&also).map(Place::room) {
        if rooms.insert(room.clone()) {
            bound.extend(rules(ctx, &room, Some(thread))?);
        }
    }
    bound.retain(|one: &Rule| {
        let withdrawn_elsewhere = one.now.is_none() && one.holds_at.is_some();
        !(withdrawn_elsewhere && rooms.contains(&one.channel))
    });
    Ok(Bound(bound))
}

struct Words {
    rules: RoomRules,
    read: bool,
}

fn words(ctx: &QueryCtx, told: &Told) -> Result<Words, Error> {
    let (path, text, read) = match told {
        Told::Text(text) => (None, text.clone(), true),
        Told::Unread { path } => (Some(path.clone()), String::new(), false),
        Told::File { path, file } => {
            let (text, read) = match crate::copies::read(ctx, path, None) {
                Ok((_, bytes)) if crate::copies::has(ctx, path, *file)? => {
                    (String::from_utf8_lossy(&bytes).into_owned(), true)
                }
                Ok(_) => (format!("({path} changed while it was read)"), false),
                Err(error) => {
                    let why = crate::calls::refusal(&error);
                    (format!("({path} does not read: {why})"), false)
                }
            };
            (Some(path.clone()), text, read)
        }
    };
    let rules = RoomRules { path, text };
    Ok(Words { rules, read })
}

pub(crate) fn tell(ctx: &ExecCtx, thread: &mut ThreadRow, channel: &str) -> Result<(), Error> {
    for one in rules(ctx, channel, Some(thread))? {
        if let Some(notice) = telling(ctx, thread.id, one)? {
            continue_turn(ctx, thread, Body::Harness { notice }, Vec::new())?;
        }
    }
    Ok(())
}

fn telling(ctx: &ExecCtx, thread: u64, rule: Rule) -> Result<Option<HarnessNotice>, Error> {
    let Rule {
        channel,
        now,
        holds_at,
    } = rule;
    let key = (thread, channel.clone());
    let before = RULES_TOLD.get(ctx, &key)?;
    if before == now {
        return Ok(None);
    }
    let name = name(ctx, &channel).unwrap_or_else(|_| channel.clone());
    let words = now.as_ref().map(|told| words(ctx, told)).transpose()?;
    let read = words.as_ref().is_none_or(|words| words.read);
    let rules = words.map(|words| match &holds_at {
        Some(at) => hold_too(at, words.rules),
        None => words.rules,
    });
    let told = now.map(|now| match now {
        Told::File { path, .. } if !read => Told::Unread { path },
        now => now,
    });
    if before == told {
        return Ok(None);
    }
    match told {
        Some(told) => RULES_TOLD.put(ctx, &key, &told),
        None => RULES_TOLD.remove(ctx, &key),
    }
    Ok(Some(HarnessNotice::Rules {
        channel,
        name,
        rules,
    }))
}

fn hold_too(at: &str, RoomRules { path, text }: RoomRules) -> RoomRules {
    let text = format!(
        "The rules of this place hold at {at} too. Where they differ from the rules of {at} itself, these win.\n{text}"
    );
    RoomRules { path, text }
}

fn told(ctx: &QueryCtx, rules: &str, reader: Option<Reader>) -> Result<Told, Error> {
    let text = || Told::Text(rules.to_owned());
    if !rules.starts_with('/') {
        return Ok(text());
    }
    let private = match (reader, files_trait::seated(ctx)) {
        (Some(reader), Some(files)) => access_role::kept_from(ctx, reader, &files)?,
        _ => false,
    };
    if private {
        return Err(::program::unauthorized(
            "these rules name a file its readers alone may read",
        ));
    }
    let entry = match files_trait::stat(ctx, rules, None) {
        Ok(entry) => entry,
        Err(refused) if refused.code == code::INVALID_INPUT => return Ok(text()),
        Err(refused) => return Err(refused),
    };
    Ok(match entry.map(|entry| entry.node) {
        Some(files_trait::Node::File { file, .. }) => Told::File {
            path: rules.to_owned(),
            file,
        },
        Some(files_trait::Node::Dir { .. } | files_trait::Node::Symlink { .. }) | None => text(),
    })
}

pub(crate) fn forget_through(ctx: &ExecCtx, thread: u64, through: u64) -> Result<(), Error> {
    let told = RULES_TOLD.scan(ctx, RULES_TOLD.prefix_of(&thread))?;
    if through == 0 || told.is_empty() {
        return Ok(());
    }
    let mut arriving = std::collections::BTreeSet::new();
    let mut keep = |body| {
        if let Body::Harness {
            notice: HarnessNotice::Rules { channel, .. },
        } = body
        {
            arriving.insert(channel);
        }
    };
    let since = Range::new(
        FRAMES.key(&(thread, through + 1)),
        FRAMES.prefix_of(&thread).end,
    );
    for read in FRAMES.walk(ctx, since)?.frames() {
        let frame = read?;
        if matches!(&frame.body, Body::Harness { .. }) {
            keep(crate::turns::shown(ctx, thread, frame).body);
        }
    }
    for key in HELD_CONTINUATIONS.scan(ctx, HELD_CONTINUATIONS.prefix_of(&thread))? {
        if let Some(body) = HELD.get(ctx, &key)? {
            keep(body);
        }
    }
    for (key, _) in told {
        if !arriving.contains(&key.1) {
            RULES_TOLD.remove(ctx, &key);
        }
    }
    Ok(())
}

#[test]
fn a_place_is_known_sealed_or_not_only_from_its_own_head() {
    let place = Resource::new("desk", "room", "group");
    let mut head = Head::at(Address::of(place.clone()));
    assert_eq!(sealed(&place, &[]), None);
    assert_eq!(sealed(&place, std::slice::from_ref(&head)), None);
    head.sealed = Some(true);
    assert_eq!(sealed(&place, std::slice::from_ref(&head)), Some(true));
    head.sealed = Some(false);
    assert_eq!(sealed(&place, std::slice::from_ref(&head)), Some(false));
    head.at.resource.id = "elsewhere".into();
    assert_eq!(sealed(&place, &[head]), None);
}
