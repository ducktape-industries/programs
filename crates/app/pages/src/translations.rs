//! A page put into other languages: whom a reader's ask goes to, the words an agent or an editor of the
//! page sends back, and which of them still stand for the page as it reads now. Each is kept beside the
//! hash of the words it was made from, so an edit of the page has nothing to mend here.
use std::collections::BTreeMap;

use ::program::within::ask_where_known;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use agents_trait::{Which, Whom};
use identity_role::AsksAccount as _;
use language::known;
use messaging_trait::{Notice, Post, Said, Status};
use personal_trait::keeping::Keeper;
use resource_trait::{Address, Resource};
use store::standings::{Stage, Standing, Tone};
use store::{PageRequest, PageRows};

use crate::markdown::write_inline;
use crate::state::{BLOCKS, KEEPERS, TRANSLATED, TRANSLATIONS, TranslatedRow, TranslationRow};
use crate::{
    BlockId, Marked, NotTaken, PageBlock, PageId, PageLanguage, PartToTranslate, Place,
    TRANSLATION, ToTranslate, Translated, TranslatedBlock, TranslatedPart, TranslatedWords,
    TranslationAsked, called, discussed, hash_shown, is_put_into_languages, notes, rules,
    taken_over, translation_named, translation_path, words_hash,
};

const BYTES_READ_AT_ONCE: usize = 12_000;
const PUT_INTO_IT: &str = "Translated";

fn written(given: &str) -> Result<String, Error> {
    known::tag(given).ok_or_else(|| {
        invalid(format!(
            "{given:?} names no language: one goes by its tag, like ja, pt-BR or zh-Hant"
        ))
    })
}

pub(crate) fn named(tail: &[String]) -> Option<(PageId, String)> {
    let (page, language) = translation_named(tail)?;
    Some((page, known::tag(language)?))
}

fn id(page: PageId, language: &str) -> String {
    format!("{page}.{language}")
}

pub(crate) fn named_by_id(id: &str) -> Option<(PageId, String)> {
    let (page, language) = id.split_once('.')?;
    Some((page.parse().ok()?, known::tag(language)?))
}

pub(crate) fn resource(page: PageId, language: &str) -> Resource {
    Resource::new(crate::PROGRAM, TRANSLATION, &id(page, language))
}

/// The blocks of a page there are to put into a language, in the order they stand, and what of them
/// was put into it.
struct Reading {
    blocks: Vec<PageBlock>,
    kept: BTreeMap<BlockId, TranslatedRow>,
}

impl Reading {
    fn of(ctx: &QueryCtx, page: PageId, language: &str) -> Result<Reading, Error> {
        Ok(Reading {
            blocks: blocks(ctx, page)?,
            kept: kept(ctx, page, language)?,
        })
    }

    fn left(&self) -> impl Iterator<Item = &PageBlock> {
        left(&self.blocks, &self.kept)
    }
}

fn left<'a>(
    blocks: &'a [PageBlock],
    kept: &'a BTreeMap<BlockId, TranslatedRow>,
) -> impl Iterator<Item = &'a PageBlock> {
    let stands = move |block: &PageBlock| {
        let row = kept.get(&block.id);
        row.is_some_and(|row| stands_for(row, block))
    };
    blocks.iter().filter(move |block| !stands(block))
}

fn stands_for(row: &TranslatedRow, block: &PageBlock) -> bool {
    row.of == words_hash(&block.text, &block.marks)
}

fn is_put(block: &PageBlock) -> bool {
    is_put_into_languages(&block.kind, &block.text, &block.marks)
}

fn blocks(ctx: &QueryCtx, page: PageId) -> Result<Vec<PageBlock>, Error> {
    let mut blocks = rules::in_order(ctx, page)?;
    blocks.retain(is_put);
    Ok(blocks)
}

fn kept(
    ctx: &QueryCtx,
    page: PageId,
    language: &str,
) -> Result<BTreeMap<BlockId, TranslatedRow>, Error> {
    let of_the_language = TRANSLATED.prefix_of(&(page, language.to_owned()));
    let rows = TRANSLATED.scan(ctx, of_the_language)?.into_iter();
    Ok(rows.map(|((_, _, block), row)| (block, row)).collect())
}

pub(crate) fn ask(ctx: &ExecCtx, page: PageId, given: &str) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let row = rules::live(ctx, page)?.ok_or_else(|| rules::no_page(page))?;
    let language = written(given)?;
    let is_everyones = KEEPERS.of(ctx, page)? == Keeper::Shared;
    if !is_everyones {
        return Err(wrong_state(format!(
            "page {page} is in a personal folder, where no agent reads it: move it out first, or put it into {language} yourself with to_translate and translate"
        )));
    }
    let agent = asks(ctx, (page, &language), by, &row.by)?;
    ctx.set_return_data(abi::encode(&agent));
    Ok(())
}

fn asks(
    ctx: &ExecCtx,
    (page, language): (PageId, &str),
    by: AccountNumber,
    maker: &AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    let stood = TRANSLATIONS.get(ctx, &(page, language.to_owned()))?;
    let reading = Reading::of(ctx, page, language)?;
    if reading.left().next().is_none() {
        if stood.as_ref().is_some_and(|stood| stood.is_under_way) {
            settle(ctx, (page, language), &reading, stood)?;
        }
        return Ok(None);
    }
    let was_known = stood.is_some();
    let stood = stood.unwrap_or_default();
    if let Some(agent) = at_work(ctx, page, language, &stood)? {
        return Ok(Some(agent));
    }
    let agent = whom(ctx, by, *maker, language)?;
    let asked = TranslationAsked {
        agent,
        by,
        time: ctx.env().time,
    };
    let row = TranslationRow {
        asked: Some(asked),
        times: stood.times + 1,
        is_under_way: true,
        whole: stood.whole,
    };
    TRANSLATIONS.put(ctx, &(page, language.to_owned()), &row);
    if was_known {
        discussed::access_changed(ctx, resource(page, language));
    }
    let given_to = Some(agent).filter(|agent| *agent != by);
    notes::tell_given(ctx, by, (TRANSLATION, id(page, language)), given_to)?;
    if given_to.is_some() {
        tell(ctx, page, language, &row, agent)?;
    }
    Ok(Some(agent))
}

fn at_work(
    ctx: &QueryCtx,
    page: PageId,
    language: &str,
    row: &TranslationRow,
) -> Result<Option<AccountNumber>, Error> {
    let asked = row.asked.as_ref().filter(|_| row.is_under_way);
    let Some((asked, link)) = asked.zip(link(ctx, page, language)) else {
        return Ok(None);
    };
    let works_there = agents_trait::Query::At {
        which: Which::Link(link),
        page: PageRequest::every(),
    };
    let said = ask_where_known::<agents_trait::Op>(ctx, &works_there)?;
    let Some(agents_trait::Reply::At(works)) = said else {
        return Ok(None);
    };
    let goes_on = works
        .items
        .iter()
        .filter_map(|work| work.read())
        .any(|work| (work.agent == asked.agent) & (work.is_at_work | work.waits_on.is_some()));
    Ok(goes_on.then_some(asked.agent))
}

fn whom(
    ctx: &QueryCtx,
    reader: AccountNumber,
    maker: AccountNumber,
    language: &str,
) -> Result<AccountNumber, Error> {
    for of in [Whom::These(vec![maker]), Whom::Anyone] {
        let askable = agents_trait::Query::Askable {
            account: reader,
            of,
            page: PageRequest::first(1),
        };
        let said = ask_where_known::<agents_trait::Op>(ctx, &askable)?;
        let Some(agents_trait::Reply::Askable(found)) = said else {
            break;
        };
        if let Some(found) = found.items.first() {
            return Ok(found.agent);
        }
    }
    Err(wrong_state(format!(
        "no agent here answers account {reader}, so nobody is there to ask: whoever may edit the page can put it into {language} with to_translate and translate"
    )))
}

fn link(ctx: &QueryCtx, page: PageId, language: &str) -> Option<String> {
    let path = translation_path(page, language);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let address = ducklink::path(&ctx.env().program, &path)?;
    let chain = crosspond_trait::this_chain(ctx)?;
    ducklink::on_chain(&chain.authority(), &address)
}

fn tell(
    ctx: &ExecCtx,
    page: PageId,
    language: &str,
    row: &TranslationRow,
    agent: AccountNumber,
) -> Result<(), Error> {
    let program = ctx.env().program.to_string();
    let group = format!("{TRANSLATION}.{}", id(page, language));
    let notice = Notice {
        kind: TRANSLATION.to_owned(),
        group: group.clone(),
        subject: called(&rules::title_of(ctx, page)?).to_owned(),
        link: link(ctx, page, language),
        status: Status::Running,
        detail: language.to_owned(),
        concerns: vec![agent],
    };
    let text = format!(
        "<@{agent}> Somebody reading page {page} wants it in {language} (a language tag) and waits for your words. Ask {program} {{\"to_translate\": {{\"page\": {page}, \"language\": \"{language}\"}}}} for what is left, then send it back with {{\"translate\": {{\"page\": {page}, \"language\": \"{language}\", \"parts\": [{{\"block\": 1, \"of\": \"<the part's of>\", \"text\": \"<its words in {language}>\"}}]}}}}, in the order given, four or five parts a call and the calls one right after another in the same reply: the reader sees each as it lands. Write as somebody at home in {language} would, keep links, <@N> and `code` as they stand, and where a part has a before, change in it what the new words change. Ask to_translate again until left is 0, and nothing has to be said here. Only if you can't do it, say here why."
    );
    let post = Post {
        at: Address::of(resource(page, language)),
        message_id: messaging_trait::message_id(&program, &format!("{group}.{}", row.times)),
        said: Said::Notice {
            notice,
            text: Some(text),
            by: None,
        },
        author: None,
    };
    messaging_trait::post(ctx, post);
    Ok(())
}

pub(crate) fn translate(
    ctx: &ExecCtx,
    page: PageId,
    given: &str,
    parts: Vec<TranslatedPart>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let row = rules::live(ctx, page)?.ok_or_else(|| rules::no_page(page))?;
    let language = written(given)?;
    let stood = TRANSLATIONS.get(ctx, &(page, language.clone()))?;
    let asked = stood.as_ref().and_then(|stood| stood.asked.as_ref());
    let is_asked = asked.is_some_and(|asked| asked.agent == by);
    if let Place::Home(owner) = &row.place {
        let may = is_asked | (*owner == by);
        if !may {
            return Err(unauthorized(format!(
                "page {page} is account {owner}'s own: that account puts it into other languages, or the agent somebody asked for it (ask_translation). {}",
                ctx.ask_account_to_sign(*owner, "this op")?
            )));
        }
    }
    let mut reading = Reading::of(ctx, page, &language)?;
    let mut not_taken = Vec::new();
    let mut has_taken = false;
    for part in parts {
        let block = part.block;
        match put(ctx, (page, &language), by, &reading.blocks, part)? {
            Ok(row) => {
                has_taken = true;
                reading.kept.insert(block, row);
            }
            Err(why) => not_taken.push(NotTaken { block, why }),
        }
    }
    let left = reading.left().count() as u64;
    let is_under_way = stood.as_ref().is_some_and(|stood| stood.is_under_way);
    match (left, has_taken | is_under_way) {
        (0, true) => settle(ctx, (page, &language), &reading, stood)?,
        (_, true) => {
            let row = stood.unwrap_or_default();
            TRANSLATIONS.put(ctx, &(page, language), &row);
        }
        (_, false) => {}
    }
    ctx.set_return_data(abi::encode(&Translated { not_taken, left }));
    Ok(())
}

fn put(
    ctx: &ExecCtx,
    (page, language): (PageId, &str),
    by: AccountNumber,
    blocks: &[PageBlock],
    part: TranslatedPart,
) -> Result<Result<TranslatedRow, String>, Error> {
    let Some(block) = blocks.iter().find(|block| block.id == part.block) else {
        return Ok(Err(format!(
            "page {page} has nothing to put into {language} at block {} now: leave it out",
            part.block
        )));
    };
    let of = words_hash(&block.text, &block.marks);
    let was_read_as_it_stands = part.of == hash_shown(&of);
    if !was_read_as_it_stands {
        return Ok(Err(
            "its words are others by now: to_translate gives them as they stand, with their own of"
                .to_owned(),
        ));
    }
    let words = match part.text {
        None => None,
        Some(text) => match read(ctx, block, &text)? {
            Ok(words) => Some(words),
            Err(why) => return Ok(Err(why)),
        },
    };
    let row = TranslatedRow { of, by, words };
    TRANSLATED.put(ctx, &(page, language.to_owned(), block.id), &row);
    Ok(Ok(row))
}

fn read(
    ctx: &ExecCtx,
    block: &PageBlock,
    said: &str,
) -> Result<Result<TranslatedWords, String>, Error> {
    if said.trim().is_empty() {
        return Ok(Err(
            "it says nothing: give its words, or null where they read the same".to_owned(),
        ));
    }
    let read_again = write_inline(&block.text, &block.marks);
    let (text, marks) = rules::read_as(ctx, &block.kind, &read_again)?;
    let stands = taken_over(&text, &marks);
    let (text, marks) = rules::read_as(ctx, &block.kind, said)?;
    let came = taken_over(&text, &marks);
    let listed = |these: Vec<&String>| {
        let these: Vec<&str> = these.into_iter().map(String::as_str).collect();
        these.join(", ")
    };
    let lost = listed(stands.difference(&came).collect());
    let added = listed(came.difference(&stands).collect());
    let why = match (lost.is_empty(), added.is_empty()) {
        (true, true) => return Ok(Ok(TranslatedWords { text, marks })),
        (false, true) => format!("it lost {lost}"),
        (true, false) => format!("it has {added}, which the page doesn't"),
        (false, false) => format!("it has {added} in place of {lost}"),
    };
    Ok(Err(format!(
        "{why}: links, mentions and code stay as they stand in the part's text"
    )))
}

fn settle(
    ctx: &ExecCtx,
    (page, language): (PageId, &str),
    reading: &Reading,
    stood: Option<TranslationRow>,
) -> Result<(), Error> {
    let was_under_way = stood.as_ref().is_some_and(|stood| stood.is_under_way);
    let is_kept = |id: &BlockId| reading.blocks.iter().any(|block| block.id == *id);
    for block in reading.kept.keys().filter(|id| !is_kept(id)) {
        TRANSLATED.remove(ctx, &(page, language.to_owned(), *block));
    }
    let row = TranslationRow {
        is_under_way: false,
        whole: Some(ctx.env().time),
        ..stood.unwrap_or_default()
    };
    TRANSLATIONS.put(ctx, &(page, language.to_owned()), &row);
    if let Some(asked) = row.asked.filter(|_| was_under_way) {
        notes::tell_given(ctx, asked.by, (TRANSLATION, id(page, language)), None)?;
        discussed::access_changed(ctx, resource(page, language));
    }
    Ok(())
}

pub(crate) fn to_translate(
    ctx: &QueryCtx,
    page: PageId,
    given: &str,
) -> Result<ToTranslate, Error> {
    let reading = Reading::of(ctx, page, &written(given)?)?;
    let mut parts = Vec::new();
    let mut bytes = 0;
    for block in reading.left() {
        let text = write_inline(&block.text, &block.marks);
        let before = reading.kept.get(&block.id).and_then(|row| {
            let words = row.words.as_ref()?;
            Some(write_inline(&words.text, &words.marks))
        });
        bytes += text.len() + before.as_ref().map_or(0, String::len);
        let is_enough = (bytes > BYTES_READ_AT_ONCE) & !parts.is_empty();
        if is_enough {
            break;
        }
        parts.push(PartToTranslate {
            block: block.id,
            kind: block.kind.clone(),
            of: hash_shown(&words_hash(&block.text, &block.marks)),
            text,
            before,
        });
    }
    Ok(ToTranslate {
        parts,
        left: reading.left().count() as u64,
    })
}

pub(crate) fn translated(
    ctx: &QueryCtx,
    page: PageId,
    given: &str,
    list: &PageRequest,
) -> Result<PageRows<TranslatedBlock>, Error> {
    let rows = TRANSLATED.range_of(ctx, &(page, written(given)?), list)?;
    let mut items = Vec::new();
    for ((_, _, id), row) in rows.items {
        let block = BLOCKS.get(ctx, &(page, id))?;
        let Some(block) = block.filter(is_put) else {
            continue;
        };
        let words = stands_for(&row, &block).then(|| words(row.words, &block));
        items.push(TranslatedBlock {
            block: id,
            by: row.by,
            of: hash_shown(&words_hash(&block.text, &block.marks)),
            words,
        });
    }
    Ok(PageRows {
        items,
        next: rows.next,
    })
}

fn words(kept: Option<TranslatedWords>, block: &PageBlock) -> TranslatedWords {
    let (text, marks): (&str, &[Marked]) = (&block.text, &block.marks);
    kept.unwrap_or_else(|| TranslatedWords {
        text: text.to_owned(),
        marks: marks.to_vec(),
    })
}

pub(crate) fn languages(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageRows<PageLanguage>, Error> {
    let blocks = blocks(ctx, page)?;
    let listed = TRANSLATIONS.range_of(ctx, &page, list)?;
    let listed = listed.try_map(|((_, language), row)| {
        let kept = kept(ctx, page, &language)?;
        Ok(PageLanguage {
            left: left(&blocks, &kept).count() as u64,
            language,
            whole: row.whole,
            asked: row.asked,
        })
    })?;
    Ok(listed.into())
}

pub(crate) fn standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let Some((page, language)) = named(path) else {
        return Ok(None);
    };
    let is_shown = crate::kept::shown(ctx, page)? && rules::live(ctx, page)?.is_some();
    if !is_shown {
        return Ok(None);
    }
    let Some(row) = TRANSLATIONS.get(ctx, &(page, language))? else {
        return Ok(None);
    };
    let asked = row.asked.map_or(0, |asked| asked.time);
    Ok(Some(match row.is_under_way {
        true => Standing {
            stage: Stage::UnderWay,
            since: asked,
        },
        false => Standing {
            stage: Stage::Over {
                word: PUT_INTO_IT.to_owned(),
                tone: Tone::Good,
            },
            since: row.whole.unwrap_or(asked),
        },
    }))
}
