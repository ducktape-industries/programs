//! What a running program's screen says, sentence by sentence, as its code carries it (`ducktape.words`), each beside
//! the line this network has for it in one language.
use std::collections::{BTreeMap, BTreeSet};

use ::program::view::WORDS_SECTION;
use ::program::{Error, QueryCtx, not_found, unexpected_reply};
use programs_contract::Section;
use serde::Deserialize;

use crate::state::WORDINGS;
use crate::words::written_as_known;
use crate::{PageRequest, PageResponse, Sentence};

/// One line of the section: a crate the screen is drawn with, or what its manifest shows.
#[derive(Deserialize)]
struct Pack {
    of: String,
    languages: BTreeSet<String>,
    closed: BTreeSet<String>,
    sentences: BTreeMap<String, String>,
}

impl Pack {
    fn said_in(self, language: &str) -> impl Iterator<Item = (Vec<u8>, Sentence)> {
        let Pack {
            of,
            languages,
            closed,
            sentences,
        } = self;
        let brought = languages.contains(language);
        sentences.into_iter().map(move |(name, english)| {
            let sentence = Sentence {
                closed: closed.contains(&name),
                of: of.clone(),
                name,
                english,
                line: None,
                brought,
            };
            let place = format!("{}\0{}", sentence.of, sentence.name);
            (place.into_bytes(), sentence)
        })
    }
}

pub(crate) fn sentences(
    ctx: &QueryCtx,
    program: String,
    of: Option<String>,
    language: String,
    page: &PageRequest,
) -> Result<PageResponse<Sentence>, Error> {
    written_as_known(&language)?;
    let scope = PageRequest::scope_of(&(&program, &of, &language));
    let listing = page.listing(ctx, scope)?;
    let mut packs = packs(ctx, &program)?;
    if let Some(of) = of {
        let crates: Vec<String> = packs.iter().map(|pack| pack.of.clone()).collect();
        packs.retain(|pack| pack.of == of);
        if packs.is_empty() {
            return Err(not_found(format!(
                "the screen of {program} says nothing of {of:?}: ask for one of {}, or leave of out for all of them",
                crates.join(", ")
            )));
        }
    }
    let said: BTreeMap<Vec<u8>, Sentence> = packs
        .into_iter()
        .flat_map(|pack| pack.said_in(&language))
        .collect();
    listing.reply(said).try_map(|sentence| {
        let Sentence {
            of, name, english, ..
        } = sentence.clone();
        let line = WORDINGS.get(ctx, &(language.clone(), of, name, english))?;
        Ok(Sentence { line, ..sentence })
    })
}

fn packs(ctx: &QueryCtx, program: &str) -> Result<Vec<Pack>, Error> {
    let role = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs_contract::Query::CarriedBy {
        program: program.to_owned(),
        sections: vec![WORDS_SECTION.to_owned()],
    };
    let carried = match ctx.query::<_, programs_contract::Reply>(&role, &asked)? {
        programs_contract::Reply::CarriedBy(carried) => carried,
        other => return Err(unexpected_reply(&role, "CarriedBy", &other)),
    };
    let Some(sections) = carried else {
        return Err(not_found(format!(
            "no program {program} runs on this network: {role}'s Programs lists those that do, by their full names"
        )));
    };
    let words = match sections.into_iter().next() {
        Some(Section::Read(words)) => words,
        Some(Section::Unread(why)) => return Err(not_found(why)),
        Some(Section::Absent) | None => {
            return Err(not_found(format!(
                "{program} brings no screen with words of its own: name the program whose screen says them"
            )));
        }
    };
    let lines = words.split(|byte| *byte == b'\n');
    lines
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_slice(line).map_err(|why| {
                not_found(format!(
                    "what the screen of {program} says does not read: {why}"
                ))
            })
        })
        .collect()
}
