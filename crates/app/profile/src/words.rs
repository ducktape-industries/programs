//! The network's own words for what its screens say, each line kept by the sentence and the English it
//! was put for. One owned row stands for them all: the owners group's from the first line on, so that
//! its policy in ownership says who else puts them.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Range, invalid};
use language::known;
use ownership_role::{Party, Recorded, Rule, Whose, record};
use profile_trait::{Has, Said, Screen};
use store::Kind as _;

use crate::rules::owners_of;
use crate::state::{SAY, Say, WORDED, WORDINGS};
use crate::{Numbers, PageRequest, PageResponse, Spoken, Worded, Wording};

pub(crate) fn say(ctx: &ExecCtx, language: String, lines: Vec<Wording>) -> Result<(), Error> {
    written_as_known(&language)?;
    let misfits: Vec<String> = lines.iter().filter_map(misfit).collect();
    if !misfits.is_empty() {
        return Err(invalid(misfits.join("\n")));
    }
    let mut moved = Vec::new();
    for wording in lines {
        let place = place(&language, &wording);
        let line = Some(wording.line).filter(|line| !line.is_empty());
        if WORDINGS.get(ctx, &place)? != line {
            moved.push((place, line));
        }
    }
    if moved.is_empty() {
        return Ok(());
    }
    let revision = by_whom_may(ctx)?;
    for (place, line) in &moved {
        match line {
            Some(line) => WORDINGS.put(ctx, place, line),
            None => WORDINGS.remove(ctx, place),
        }
    }
    let of: BTreeSet<String> = moved.into_iter().map(|((_, of, _, _), _)| of).collect();
    for of in of {
        let lines = WORDINGS.prefix_of(&(language.clone(), of.clone()));
        let left = WORDINGS.entries(ctx, lines.limit(1))?;
        let at = (of, language.clone());
        match left.is_empty() {
            true => WORDED.remove(ctx, &at),
            false => WORDED.put(ctx, &at, &revision),
        }
    }
    Ok(())
}

type Place = (String, String, String, String);

fn place(language: &str, wording: &Wording) -> Place {
    let Wording {
        of, name, english, ..
    } = wording.clone();
    (language.to_owned(), of, name, english)
}

pub(crate) fn written_as_known(language: &str) -> Result<(), Error> {
    match known::tag(language) {
        Some(tag) if tag == language => Ok(()),
        Some(tag) => Err(invalid(format!(
            "the language {language:?} is written {tag:?}"
        ))),
        None => Err(invalid(format!(
            "Unicode's CLDR has no language {language:?}: name one by its tag, like ja, pt-BR or zh-Hant"
        ))),
    }
}

fn misfit(wording: &Wording) -> Option<String> {
    let Wording {
        of,
        name,
        english,
        line,
    } = wording;
    let named = |why: String| Some(format!("{of}, {name}: {why}"));
    let is_named = [of, name, english].iter().all(|part| !part.is_empty());
    match is_named {
        false => named("a line names its crate, its sentence and the English it is put for".into()),
        true if line.is_empty() => None,
        true => language::fits(line, english).err().and_then(named),
    }
}

/// The revision this write is, by who may make it: the first by one of the owners, whose group has
/// the row from then on, and each later one as the row's policy says.
fn by_whom_may(ctx: &ExecCtx) -> Result<u64, Error> {
    if let Some(Say { revision }) = SAY.get(ctx)? {
        let revision = revision + 1;
        SAY.put(ctx, &Say { revision });
        return Ok(revision);
    }
    let owners = owners_of(ctx)?;
    // written with no claim, so the row is the group's by `Record` and never the one owner's who sent it
    let key = SAY.key();
    ctx.set(key.clone(), abi::encode(&Say { revision: 1 }));
    let whose = Whose::Of {
        owner: Party::Group(owners),
        kind: Some(Say::KIND.to_owned()),
        rule: Rule::OwnerOnly,
    };
    record(ctx, vec![Recorded { key, whose }])?;
    Ok(1)
}

pub(crate) fn spoken(
    ctx: &QueryCtx,
    languages: &[String],
    own: &[String],
    of: Vec<String>,
) -> Result<Spoken, Error> {
    let worded_in = match of.first() {
        Some(first) => WORDED.scan(ctx, WORDED.prefix_of(first))?,
        None => Vec::new(),
    };
    let worded_in = worded_in.iter().map(|((_, language), _)| language.as_str());
    let offered: Vec<&str> = own.iter().map(String::as_str).chain(worded_in).collect();
    let fallback = sentence::kit::Spoken::default().language();
    let language = abi::locale::pick(languages, fallback, &offered).to_owned();
    let mut worded = Vec::new();
    for of in of {
        let at = (of, language.clone());
        if let Some(revision) = WORDED.get(ctx, &at)? {
            worded.push((at.0, revision));
        }
    }
    Ok(Spoken {
        numbers: known::written(&language).map(numbers),
        language,
        worded,
    })
}

fn numbers(written: language::Written) -> Numbers {
    Numbers {
        plurals: written.plurals.to_owned(),
        between: written.between.to_owned(),
        zero: written.zero.to_string(),
        last: written.last,
        others: written.others,
        least: written.least,
    }
}

/// What the network's screens ask by the trait: the lines of each crate the asker has not as they stand. A
/// cursor goes on within the language it was given in.
pub(crate) fn said_on(
    ctx: &QueryCtx,
    screen: Screen,
    has: Option<Has>,
    page: &PageRequest,
) -> Result<Said, Error> {
    let spoken = spoken(ctx, &screen.languages, &screen.own, screen.of.clone())?;
    let scope = abi::encode(&(&screen, &has, &spoken.language));
    let had = has.filter(|has| has.language == spoken.language);
    let had = had.map(|has| has.worded).unwrap_or_default();
    let lacks = spoken.worded.iter().filter(|worded| !had.contains(worded));
    let lacks: BTreeSet<String> = lacks.map(|(of, _)| of.clone()).collect();
    let lacks = lacks.into_iter().map(|of| (of, ()));
    let lines = page.listing(ctx, scope)?.each(lacks, |of, (), page| {
        said(ctx, spoken.language.clone(), of.clone(), page)
    })?;
    Ok(Said {
        spoken,
        lines: lines.into(),
    })
}

pub(crate) fn said(
    ctx: &QueryCtx,
    language: String,
    of: String,
    page: &PageRequest,
) -> Result<PageResponse<Wording>, Error> {
    let lines = WORDINGS.range_of(ctx, &(language, of), page)?;
    Ok(lines.map(|((_, of, name, english), line)| Wording {
        of,
        name,
        english,
        line,
    }))
}

pub(crate) fn languages(
    ctx: &QueryCtx,
    of: String,
    name: String,
) -> Result<Vec<(String, Option<String>)>, Error> {
    let mut languages = Vec::new();
    let mut place = (String::new(), of, name);
    let mut left = Range::prefix(WORDINGS.prefix()).limit(1);
    while let Some(((language, ..), _)) = WORDINGS.scan(ctx, left.clone())?.pop() {
        place.0 = language;
        let lines = WORDINGS.scan(ctx, WORDINGS.prefix_of(&place))?;
        let line = lines.into_iter().next_back().map(|(_, line)| line);
        languages.push((place.0.clone(), line));
        let Some(past) = WORDINGS.prefix_of(&place.0).end else {
            break;
        };
        left.start = past;
    }
    Ok(languages)
}

pub(crate) fn worded(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Worded>, Error> {
    let worded = WORDED.range(ctx, page)?;
    Ok(worded.map(|((of, language), revision)| Worded {
        of,
        language,
        revision,
    }))
}
