//! A typed `@name` as a message is posted or edited: `@channel`, `@all`, `@here` and `@agents`
//! become room mentions, a name one account holds or `@network/name` (`@name@network`, `@18@network`)
//! its mention, and only where the place's program lets that account be named; else it stays text.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, QueryCtx};
use unicode_normalization::UnicodeNormalization;

use crate::origin::roster;
use crate::{AccountNumber, Block, Mark, Principal, Profile, RoomMention, Span};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Typed {
    Local(String),
    Foreign { name: String, network: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Mention {
    mark: Mark,
    text: String,
}

impl Mention {
    fn account(number: AccountNumber) -> Mention {
        Mention {
            mark: Mark::Mention(Principal::Account(number)),
            text: format!("<@{number}>"),
        }
    }

    fn room(mention: RoomMention) -> Mention {
        Mention {
            mark: Mark::RoomMention(mention),
            text: format!("@{}", mention.word()),
        }
    }

    fn account_number(&self) -> Option<AccountNumber> {
        match &self.mark {
            Mark::Mention(Principal::Account(number)) => Some(*number),
            _ => None,
        }
    }
}

pub(crate) fn resolve_typed(
    ctx: &QueryCtx,
    root_key: &str,
    blocks: Vec<Block>,
) -> Result<Vec<Block>, Error> {
    let wanted = typed_names(&blocks);
    let marked = marked_accounts(&blocks);
    let nothing_names_anyone = wanted.is_empty() && marked.is_empty();
    if nothing_names_anyone {
        return Ok(blocks);
    }
    let here = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    let mut resolved = resolved_here(ctx, &wanted, &here)?;
    let mut elsewhere: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for typed in &wanted {
        if let Typed::Foreign { name, network } = typed {
            let linked_elsewhere = *network != here;
            if linked_elsewhere {
                elsewhere
                    .entry(network.clone())
                    .or_default()
                    .push(name.clone());
            }
        }
    }
    for (network, names) in elsewhere {
        let Some(link) = crate::foreign::link_named(ctx, &network)? else {
            continue;
        };
        for name in names {
            let account = match name.parse::<AccountNumber>() {
                Ok(number) => crate::foreign::issued(ctx, link, number)?,
                Err(_) => crate::foreign::account_named(ctx, link, &name)?,
            };
            let Some(account) = account else {
                continue;
            };
            let typed = Typed::Foreign {
                name,
                network: network.clone(),
            };
            resolved.insert(typed, Mention::account(account));
        }
    }
    let mut named = marked.clone();
    named.extend(resolved.values().filter_map(Mention::account_number));
    let nameable: BTreeSet<AccountNumber> =
        crate::naming::of(ctx, root_key, named.into_iter().collect())?
            .into_iter()
            .collect();
    resolved.retain(|_, mention| {
        (mention.account_number()).is_none_or(|number| nameable.contains(&number))
    });
    let mut unnamed = BTreeMap::new();
    for number in marked.difference(&nameable) {
        let text = match crate::foreign::foreign_handle(ctx, *number)? {
            Some(handle) => format!("@{handle}"),
            None => format!("<@{number}>"),
        };
        unnamed.insert(*number, text);
    }
    let blocks = unmarked(blocks, &unnamed);
    Ok(resolve(blocks, &resolved))
}

pub(crate) fn marked_accounts(blocks: &[Block]) -> BTreeSet<AccountNumber> {
    crate::every_block(blocks)
        .flat_map(|block| block.spans())
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::Mention(Principal::Account(number)) => Some(*number),
            _ => None,
        })
        .collect()
}

fn unmarked(blocks: Vec<Block>, unnamed: &BTreeMap<AccountNumber, String>) -> Vec<Block> {
    if unnamed.is_empty() {
        return blocks;
    }
    let unmark = |span: Span| -> Span {
        let said = span.marks.iter().find_map(|mark| match mark {
            Mark::Mention(Principal::Account(number)) => unnamed.get(number),
            _ => None,
        });
        let Some(said) = said else {
            return span;
        };
        let marks = (span.marks.iter())
            .filter(|mark| !matches!(mark, Mark::Mention(_)))
            .cloned()
            .collect();
        Span {
            text: said.clone(),
            marks,
        }
    };
    let mut respan = |spans: Vec<Span>| -> Vec<Span> { spans.into_iter().map(&unmark).collect() };
    blocks
        .into_iter()
        .map(|block| block.respanned(&mut respan))
        .collect()
}

fn resolved_here(
    ctx: &QueryCtx,
    wanted: &BTreeSet<Typed>,
    here: &str,
) -> Result<BTreeMap<Typed, Mention>, Error> {
    let mut locals = BTreeSet::new();
    for typed in wanted {
        match typed {
            Typed::Local(name) => {
                let names_an_account = RoomMention::named(name).is_none();
                if names_an_account {
                    locals.insert(name.clone());
                }
            }
            Typed::Foreign { name, network } if *network == here => {
                let numbered = name.parse::<AccountNumber>().is_ok();
                if !numbered {
                    locals.insert(name_key(name));
                }
            }
            Typed::Foreign { .. } => {}
        }
    }
    let holding = match locals.is_empty() {
        true => BTreeMap::new(),
        false => holders(roster(ctx)?, &locals),
    };
    let mut resolved = BTreeMap::new();
    for typed in wanted {
        let mention = match typed {
            Typed::Local(name) => RoomMention::named(name)
                .map(Mention::room)
                .or_else(|| holding.get(name).copied().map(Mention::account)),
            Typed::Foreign { name, network } if *network == here => {
                let number = name.parse::<AccountNumber>().ok();
                let held = holding.get(&name_key(name)).copied();
                number.or(held).map(Mention::account)
            }
            Typed::Foreign { .. } => None,
        };
        if let Some(mention) = mention {
            resolved.insert(typed.clone(), mention);
        }
    }
    Ok(resolved)
}

pub fn names_an_account(ctx: &QueryCtx, blocks: &[Block]) -> Result<bool, Error> {
    let mentions_an_account = |mark: &Mark| matches!(mark, Mark::Mention(_));
    let marked = crate::every_block(blocks)
        .flat_map(|block| block.spans())
        .any(|span| span.marks.iter().any(mentions_an_account));
    if marked {
        return Ok(true);
    }
    let here = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    let resolved = resolved_here(ctx, &typed_names(blocks), &here)?;
    Ok(resolved
        .values()
        .any(|mention| mentions_an_account(&mention.mark)))
}

pub(crate) fn typed_names(blocks: &[Block]) -> BTreeSet<Typed> {
    let mut wanted = BTreeSet::new();
    for block in crate::every_block(blocks) {
        typed_spans(block.spans(), |typed| {
            wanted.insert(typed.clone());
            None
        });
    }
    wanted
}

pub(crate) fn holders(
    profiles: Vec<Profile>,
    wanted: &BTreeSet<String>,
) -> BTreeMap<String, AccountNumber> {
    let mut holding: BTreeMap<String, Vec<AccountNumber>> = BTreeMap::new();
    for profile in profiles {
        let name = name_key(&profile.name);
        if wanted.contains(&name) && !crate::is_foreign(profile.number) {
            holding.entry(name).or_default().push(profile.number);
        }
    }
    holding
        .into_iter()
        .filter_map(|(name, numbers)| match numbers.as_slice() {
            [number] => Some((name, *number)),
            _ => None,
        })
        .collect()
}

fn resolve(blocks: Vec<Block>, resolved: &BTreeMap<Typed, Mention>) -> Vec<Block> {
    let holder = |typed: &Typed| resolved.get(typed).cloned();
    blocks
        .into_iter()
        .map(|block| block.respanned(&mut |spans| typed_spans(&spans, holder)))
        .collect()
}

pub(crate) fn name_key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.')
}

fn carries_typed_names(mark: &Mark) -> bool {
    match mark {
        Mark::Bold | Mark::Italic => true,
        Mark::Link(_)
        | Mark::Mention(_)
        | Mark::Code
        | Mark::Citation(_)
        | Mark::RoomMention(_) => false,
    }
}

fn typed_spans(spans: &[Span], mut holder: impl FnMut(&Typed) -> Option<Mention>) -> Vec<Span> {
    let mut out = Vec::new();
    let mut before = None;
    for span in spans {
        let typed = span.marks.iter().all(carries_typed_names);
        if typed {
            out.extend(split(span, before, &mut holder));
        } else {
            out.push(span.clone());
        }
        before = span.text.chars().next_back().or(before);
    }
    out
}

fn run_len(run: &[char]) -> usize {
    let run = &run[..run.iter().take_while(|c| name_char(**c)).count()];
    let dots = run.iter().rev().take_while(|c| **c == '.').count();
    run.len() - dots
}

fn typed_at(chars: &[char], at: usize, before: Option<char>) -> Option<(Typed, usize)> {
    let opens = chars[at] == '@' && before.is_none_or(|c| !name_char(c) && c != '@');
    if !opens {
        return None;
    }
    let run = &chars[at + 1..];
    let len = run_len(run);
    if len == 0 {
        return None;
    }
    let name: String = run[..len].iter().collect();
    let names_a_path = run.get(len) == Some(&'/');
    let path_len = match names_a_path {
        true => run_len(&run[len + 1..]),
        false => 0,
    };
    if path_len > 0 {
        let typed = Typed::Foreign {
            name: run[len + 1..len + 1 + path_len].iter().collect(),
            network: name,
        };
        return Some((typed, len + 1 + path_len));
    }
    let names_a_network = run.get(len) == Some(&'@');
    let network_len = match names_a_network {
        true => run_len(&run[len + 1..]),
        false => 0,
    };
    if network_len == 0 {
        return Some((Typed::Local(name_key(&name)), len));
    }
    let network: String = run[len + 1..len + 1 + network_len].iter().collect();
    let typed = Typed::Foreign { name, network };
    Some((typed, len + 1 + network_len))
}

fn split(
    span: &Span,
    before: Option<char>,
    holder: &mut impl FnMut(&Typed) -> Option<Mention>,
) -> Vec<Span> {
    let chars: Vec<char> = span.text.chars().collect();
    let mut out = Vec::new();
    let mut text = String::new();
    let mut at = 0;
    while at < chars.len() {
        let before = at.checked_sub(1).map(|prev| chars[prev]).or(before);
        let held = typed_at(&chars, at, before)
            .and_then(|(typed, len)| holder(&typed).map(|mention| (mention, len)));
        let Some((mention, len)) = held else {
            text.push(chars[at]);
            at += 1;
            continue;
        };
        if !text.is_empty() {
            out.push(Span {
                text: std::mem::take(&mut text),
                marks: span.marks.clone(),
            });
        }
        let mut marks = vec![mention.mark];
        marks.extend(span.marks.iter().cloned());
        out.push(Span {
            text: mention.text,
            marks,
        });
        at += 1 + len;
    }
    let untouched = out.is_empty();
    if untouched {
        return vec![span.clone()];
    }
    if !text.is_empty() {
        out.push(Span {
            text,
            marks: span.marks.clone(),
        });
    }
    out
}
