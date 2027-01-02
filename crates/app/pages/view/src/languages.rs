//! The page in the language its reader picked: what pages keeps of it, who is at it, and the page drawn
//! from it beside the one that is edited (`Pages::doc`), which stays the original.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::AccountNumber;
use abi::reason::WRONG_STATE;
use agents_trait::Work;
use pages_contract::{BlockId, PageId, PageLanguage, TranslatedBlock, is_put_into_languages};
use resource_trait::Readers;
use view::design::{self, picker_search};
use view::methods::Submit;
use view::prelude::*;
use view::{Ended, TextField, UniformListScrollHandle};
use working_view::{Doing, Turns};

use crate::blocks::InHand;
use crate::doc::Doc;
use crate::sync::{Node, Says, Sync, Tree};
use crate::{Cx, Pages, language_names, words};

pub(crate) const PICKER: &str = "pages-languages";

/// What the reads of a language were begun for. Its link is known once the session names the network.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Of {
    page: PageId,
    tag: String,
    link: Option<String>,
}

/// The languages of the page shown, and all of the one it is read in.
#[derive(Default)]
pub(crate) struct Language {
    of: Option<Of>,
    kept: Reread<Vec<PageLanguage>>,
    words: Reread<Rc<Vec<TranslatedBlock>>>,
    works: Reread<Vec<Work>>,
    turns: Turns,
    paper: Option<Paper>,
    asked: Option<Asked>,
    reads: Vec<&'static str>,
    pub(crate) picking: Option<Picking>,
}

/// The page as it is drawn in the language, and the answers that it was made from.
struct Paper {
    doc: Doc,
    heard: Rc<Tree>,
    words: Rc<Vec<TranslatedBlock>>,
    left: Rc<BTreeSet<BlockId>>,
    parts: u64,
}

#[derive(Default)]
pub(crate) struct Picking {
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) search: TextField,
    pub(crate) active: usize,
    pub(crate) scroll: UniformListScrollHandle,
}

/// What was asked for from here last, until the page is whole in that language.
struct Asked {
    page: PageId,
    tag: String,
    came: Came,
    has_begun: bool,
}

/// How an ask came out.
enum Came {
    /// The op is on its way.
    Sent,
    /// The agent who was asked; none where nothing was left.
    Of(Option<AccountNumber>),
    /// Pages keeps who was asked, and says it from here on.
    IsKept,
    NobodyAnswers,
    Refused(String),
}

/// How the page stands in the language it is read in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stands {
    Unread,
    Asking,
    NobodyAnswers,
    Refused(String),
    /// It was never asked for.
    Unmade,
    NothingToTranslate,
    WasAsked {
        agent: AccountNumber,
        is_just_asked: bool,
    },
    AtWork(AccountNumber),
    /// No AI account answers the agent, until this time in ms where that is known.
    WaitsForAnAccount(AccountNumber, Option<u64>),
    Waits(AccountNumber),
    Stopped(AccountNumber),
    Whole,
    /// So many parts changed since it was whole.
    Behind(u64),
}

/// Where a language stands among those offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    Available,
    Rotten,
    Begun,
}

/// A language offered: its tag, and how the page is kept in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) tag: String,
    pub(crate) kept: Option<Kept>,
}

pub(crate) fn on_paper<'a>(original: &'a Option<Doc>, language: &'a Language) -> Option<&'a Doc> {
    let paper = language.paper.as_ref().map(|paper| &paper.doc);
    paper.or(original.as_ref())
}

pub(crate) fn named(tail: &[&str]) -> Option<(PageId, String)> {
    let tail: Vec<String> = tail.iter().map(|part| (*part).to_owned()).collect();
    let (page, tag) = pages_contract::translation_named(&tail)?;
    Some((page, language_names::written(tag).to_owned()))
}

fn is_put(says: &Says) -> bool {
    is_put_into_languages(&says.kind, &says.text, &says.marks)
}

fn put_into(heard: &Tree, words: &[TranslatedBlock]) -> Tree {
    let words = words
        .iter()
        .filter_map(|put| Some((put.block, put.words.as_ref()?)));
    let words: BTreeMap<BlockId, _> = words.collect();
    let nodes = heard.nodes().iter().map(|(id, node)| {
        let Some(words) = words.get(id) else {
            return (*id, Node::clone(node));
        };
        let says = Says {
            kind: node.kind.clone(),
            text: words.text.clone(),
            marks: words.marks.clone(),
            checked: node.checked,
        };
        let node = Node {
            says: Rc::new(says),
            ..Node::clone(node)
        };
        (*id, node)
    });
    nodes.collect()
}

fn left_of(heard: &Tree, words: &[TranslatedBlock]) -> (BTreeSet<BlockId>, u64) {
    let fresh = words.iter().filter(|put| put.words.is_some());
    let fresh: BTreeSet<BlockId> = fresh.map(|put| put.block).collect();
    let parts = heard.nodes().iter().filter(|(_, node)| is_put(&node.says));
    let parts: BTreeSet<BlockId> = parts.map(|(id, _)| *id).collect();
    (&parts - &fresh, parts.len() as u64)
}

impl Paper {
    fn laid(doc: &Doc, words: &Rc<Vec<TranslatedBlock>>) -> Self {
        let heard = Rc::clone(&doc.sync.heard);
        let sync = Sync::of(doc.page.id, doc.sync.seq, put_into(&heard, words));
        let mut drawn = Doc::of(doc.page.clone(), sync, doc.next);
        drawn.stands_unfolded(&doc.unfolded());
        let (left, parts) = left_of(&heard, words);
        Self {
            doc: drawn,
            heard,
            words: Rc::clone(words),
            left: Rc::new(left),
            parts,
        }
    }

    fn is_of(&self, doc: &Doc, words: &Rc<Vec<TranslatedBlock>>) -> bool {
        Rc::ptr_eq(&self.heard, &doc.sync.heard) & Rc::ptr_eq(&self.words, words)
    }

    fn comes_to(&mut self, doc: &Doc, words: &Rc<Vec<TranslatedBlock>>) {
        let heard = Rc::clone(&doc.sync.heard);
        let sync = Sync::of(doc.page.id, doc.sync.seq, put_into(&heard, words));
        self.doc.reread(doc.page.clone(), sync, InHand::default());
        let (left, parts) = left_of(&heard, words);
        self.left = Rc::new(left);
        self.parts = parts;
        self.heard = heard;
        self.words = Rc::clone(words);
    }
}

impl Language {
    pub(crate) fn paper(&mut self) -> Option<&mut Doc> {
        self.paper.as_mut().map(|paper| &mut paper.doc)
    }

    fn row_of(&self, tag: &str) -> Option<&PageLanguage> {
        let mut kept = self.kept.ready()?.iter();
        kept.find(|row| row.language.eq_ignore_ascii_case(tag))
    }

    fn row(&self) -> Option<&PageLanguage> {
        self.row_of(&self.of.as_ref()?.tag)
    }

    pub(crate) fn tag(&self) -> Option<&str> {
        self.of.as_ref().map(|of| of.tag.as_str())
    }

    pub(crate) fn is_read(&self) -> bool {
        self.kept.ready().is_some() | self.kept.failed().is_some()
    }

    pub(crate) fn behind(&self) -> Option<&Rc<BTreeSet<BlockId>>> {
        let was_whole = self.row().is_some_and(|row| row.whole.is_some());
        self.paper
            .as_ref()
            .filter(|_| was_whole)
            .map(|paper| &paper.left)
    }

    pub(crate) fn parts(&self) -> Option<(u64, u64)> {
        let (paper, row) = self.paper.as_ref().zip(self.row())?;
        Some((paper.parts.saturating_sub(row.left), paper.parts))
    }

    pub(crate) fn writers(&self) -> Vec<AccountNumber> {
        let mut wrote: BTreeMap<AccountNumber, usize> = BTreeMap::new();
        for put in self.paper.iter().flat_map(|paper| &*paper.words) {
            *wrote.entry(put.by).or_default() += 1;
        }
        let mut writers: Vec<AccountNumber> = wrote.keys().copied().collect();
        writers.sort_by_key(|by| std::cmp::Reverse(wrote[by]));
        writers
    }

    fn work_of(&self, agent: AccountNumber) -> Option<&Work> {
        let works = self.works.ready()?.iter();
        works.filter(|work| work.agent == agent).max_by_key(|work| {
            let waits = work.waits_on.is_some();
            (work.is_at_work, waits, work.conversation)
        })
    }

    fn stands_with(&self, agent: AccountNumber) -> Stands {
        let is_just_asked = self.asked.as_ref().is_some_and(|asked| !asked.has_begun);
        let was_asked = Stands::WasAsked {
            agent,
            is_just_asked,
        };
        let Some(work) = self.work_of(agent) else {
            return was_asked;
        };
        if let Some(why) = self.turns.unanswered(work.conversation) {
            let limit = why.standstill.limited.as_ref();
            return Stands::WaitsForAnAccount(agent, limit.and_then(|limit| limit.until));
        }
        match (work.is_at_work, work.waits_on.is_some()) {
            (true, _) => Stands::AtWork(agent),
            (false, true) => Stands::Waits(agent),
            (false, false) if is_just_asked => was_asked,
            (false, false) => Stands::Stopped(agent),
        }
    }

    pub(crate) fn stands(&self) -> Option<Stands> {
        self.of.as_ref()?;
        let mut asked_from_here = None;
        match self.asked.as_ref().map(|asked| &asked.came) {
            Some(Came::Sent) => return Some(Stands::Asking),
            Some(Came::NobodyAnswers) => return Some(Stands::NobodyAnswers),
            Some(Came::Refused(why)) => return Some(Stands::Refused(why.clone())),
            Some(Came::Of(agent)) => asked_from_here = Some(*agent),
            Some(Came::IsKept) | None => {}
        }
        if self.kept.ready().is_none() {
            return Some(Stands::Unread);
        }
        let Some(row) = self.row() else {
            return Some(match asked_from_here {
                Some(Some(agent)) => self.stands_with(agent),
                Some(None) => Stands::NothingToTranslate,
                None => Stands::Unmade,
            });
        };
        if row.left == 0 {
            return Some(Stands::Whole);
        }
        let agent = asked_for_what_is_left(row).or(asked_from_here.flatten());
        Some(match (agent, row.whole) {
            (Some(agent), _) => self.stands_with(agent),
            (None, Some(_)) => Stands::Behind(row.left),
            (None, None) => Stands::Unmade,
        })
    }

    pub(crate) fn choices(&self) -> Vec<Choice> {
        let rows = self.kept.ready().map_or(&[][..], Vec::as_slice);
        let mut kept: Vec<Choice> = rows.iter().map(Choice::of).collect();
        kept.sort_by_key(|choice| language_names::called(&choice.tag).to_lowercase());
        let own = self.reads.iter().copied();
        let mut others: Vec<&str> = language_names::offered().map(|named| named.tag).collect();
        others.sort_by_key(|tag| language_names::called(tag).to_lowercase());
        for tag in own.chain(others) {
            let is_there = |choice: &Choice| choice.tag.eq_ignore_ascii_case(tag);
            if !kept.iter().any(is_there) {
                let tag = tag.to_owned();
                kept.push(Choice { tag, kept: None });
            }
        }
        kept
    }

    fn turns_to(&mut self, of: Option<Of>) {
        let asked = self.asked.take().filter(|asked| {
            let is_of_it = |of: &Of| (of.page, &of.tag) == (asked.page, &asked.tag);
            of.as_ref().is_some_and(is_of_it)
        });
        *self = Self {
            of,
            asked,
            kept: std::mem::take(&mut self.kept),
            reads: std::mem::take(&mut self.reads),
            picking: self.picking.take(),
            ..Self::default()
        };
    }

    fn follows_what_was_asked(&mut self) {
        let row = self.row();
        let is_whole = row.is_some_and(|row| row.left == 0);
        let is_kept = row.and_then(asked_for_what_is_left).is_some();
        let mut works = self.works.ready().into_iter().flatten();
        let is_begun = works.any(|work| work.is_at_work);
        let Some(asked) = &mut self.asked else {
            return;
        };
        asked.has_begun |= is_begun;
        if matches!(asked.came, Came::Of(_)) & is_kept {
            asked.came = Came::IsKept;
        }
        if matches!(asked.came, Came::Of(_) | Came::IsKept) & is_whole {
            self.asked = None;
        }
    }
}

fn asked_for_what_is_left(row: &PageLanguage) -> Option<AccountNumber> {
    let asked = row.asked.as_ref()?;
    let is_under_way = row.whole.is_none_or(|whole| asked.time > whole);
    is_under_way.then_some(asked.agent)
}

impl Choice {
    fn of(row: &PageLanguage) -> Self {
        let kept = match (row.left, row.whole) {
            (0, _) => Kept::Available,
            (_, Some(_)) => Kept::Rotten,
            (_, None) => Kept::Begun,
        };
        Self {
            tag: row.language.clone(),
            kept: Some(kept),
        }
    }
}

impl Pages {
    pub(crate) fn on_paper(&self) -> Option<&Doc> {
        on_paper(&self.doc, &self.open_page.language)
    }

    pub(crate) fn reads_a_language(&self) -> bool {
        let page = self.shown_page();
        page.is_some_and(|page| self.languages.contains_key(&page))
    }

    pub(crate) fn only_shows(&self) -> bool {
        self.only_reads() | self.reads_a_language()
    }

    pub(crate) fn offers_languages(&self) -> bool {
        let is_somebody = self.me.is_some() & !self.only_reads();
        let access = self.open_page.access.ready().and_then(Option::as_ref);
        is_somebody & access.is_some_and(|access| access.readers == Readers::Anyone)
    }

    pub(crate) fn opens_in_the_language_of(&mut self, tail: &[&str], cx: Cx) {
        if let Some((page, tag)) = named(tail) {
            self.languages.insert(page, tag);
            cx.notify();
        }
    }

    pub(crate) fn settle_language(&mut self, window: &Window, cx: Cx) {
        let Some(page) = self.shown_page() else {
            return;
        };
        let tag = self.languages.get(&page).cloned();
        let of = tag.map(|tag| {
            let path = pages_contract::translation_path(page, &tag);
            let path: Vec<&str> = path.iter().map(String::as_str).collect();
            let link = ducklink::mint(&self.chain, pages_contract::PROGRAM, &path);
            Of { page, tag, link }
        });
        match self.open_page.language.picking.is_some() | of.is_some() {
            true => self.stand_languages(page, cx),
            false => self.open_page.language.kept = Reread::default(),
        }
        if self.open_page.language.of != of {
            self.turns_to_language(of, cx);
        }
        self.open_page.language.reads = language_names::read_by(&window.locale());
        self.open_page.language.follows_what_was_asked();
        self.lay_the_language();
    }

    fn stand_languages(&mut self, page: PageId, cx: Cx) {
        let list = pages_contract::PageRequest::every();
        cx.stand(
            self,
            |view| &mut view.open_page.language.kept,
            pages_contract::ask::Translations { page, list },
            |rows| rows.items,
            |_, _| {},
        );
    }

    fn turns_to_language(&mut self, of: Option<Of>, cx: Cx) {
        let is_read = of.is_some();
        self.open_page.language.turns_to(of);
        self.leaves_its_words();
        if let Some(doc) = &mut self.doc {
            doc.draws_other_rows();
        }
        if is_read {
            self.read_the_language(cx);
            self.read_translators(cx);
        }
        cx.notify();
    }

    fn leaves_its_words(&mut self) {
        self.open_page.focus.lets_go();
        self.open_page.selected.clear();
        self.open_page.menu = None;
        self.open_page.linking = None;
    }

    fn read_the_language(&mut self, cx: Cx) {
        cx.reread(
            self,
            |view| &mut view.open_page.language.words,
            |view, reading| words_in(reading.host(), view.open_page.language.of.clone()),
            Self::read_the_language,
        );
    }

    fn read_translators(&mut self, cx: Cx) {
        cx.reread_then(
            self,
            |view| &mut view.open_page.language.works,
            |view, reading| {
                let of = view.open_page.language.of.as_ref();
                let link = of.and_then(|of| of.link.clone());
                works_at(reading.host(), link)
            },
            Self::read_translators,
            Self::follow_translators,
        );
    }

    fn follow_translators(&mut self, cx: Cx) {
        let works = self.open_page.language.works.ready().into_iter().flatten();
        let conversations: Vec<u64> = works.map(|work| work.conversation).collect();
        working_view::follow(
            self,
            |view| &mut view.open_page.language.turns,
            Self::translators_do,
            conversations,
            cx,
        );
    }

    fn translators_do(&self) -> Vec<(Doing, Option<Stands>)> {
        let language = &self.open_page.language;
        let works = language.works.ready().into_iter().flatten();
        works
            .map(|work| (language.turns.doing(work), language.stands()))
            .collect()
    }

    fn lay_the_language(&mut self) {
        let Some(doc) = &self.doc else { return };
        let language = &mut self.open_page.language;
        let Some(words) = language.words.ready().filter(|_| language.of.is_some()) else {
            return;
        };
        match &mut language.paper {
            Some(paper) if paper.is_of(doc, words) => {}
            Some(paper) => paper.comes_to(doc, words),
            None => language.paper = Some(Paper::laid(doc, words)),
        }
    }

    pub(crate) fn turn_languages(&mut self, cx: Cx) {
        let picking = &mut self.open_page.language.picking;
        *picking = picking.is_none().then(Picking::default);
        cx.notify();
    }

    pub(crate) fn place_languages(&mut self, button: Bounds<Pixels>, window: &mut Window, cx: Cx) {
        let picking = self.open_page.language.picking.as_mut();
        let Some(open) = picking.filter(|open| open.over.is_none()) else {
            return;
        };
        open.over = Some(button);
        self.focus_off(picker_search(PICKER), window);
        cx.notify();
    }

    pub(crate) fn move_in_languages(&mut self, index: usize, cx: Cx) {
        if let Some(open) = &mut self.open_page.language.picking {
            open.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_languages(&mut self, cx: Cx) {
        self.open_page.language.picking = None;
        cx.notify();
    }

    pub(crate) fn read_as_written(&mut self, cx: Cx) {
        if let Some(page) = self.shown_page() {
            self.languages.remove(&page);
        }
        self.close_languages(cx);
    }

    pub(crate) fn read_in(&mut self, tag: String, cx: Cx) {
        let Some(page) = self.shown_page() else {
            return;
        };
        let row = self.open_page.language.row_of(&tag);
        let is_whole = row.is_some_and(|row| row.left == 0);
        self.languages.insert(page, tag.clone());
        self.close_languages(cx);
        if !is_whole {
            self.ask_to_translate(page, tag, cx);
        }
    }

    pub(crate) fn ask_for_what_is_left(&mut self, cx: Cx) {
        let of = self.open_page.language.of.clone();
        if let Some(Of { page, tag, .. }) = of {
            self.ask_to_translate(page, tag, cx);
        }
    }

    fn ask_to_translate(&mut self, page: PageId, tag: String, cx: Cx) {
        let host = cx.host();
        let op = pages_contract::Op::AskTranslation {
            page,
            language: tag.clone(),
        };
        let asked = async move {
            let answer = host.ask::<Submit<pages_contract::Contract>>(op).await;
            host.ended(pages_contract::PROGRAM, answer).await
        };
        self.open_page.language.asked = Some(Asked {
            page,
            tag: tag.clone(),
            came: Came::Sent,
            has_begun: false,
        });
        cx.see_out(asked, move |view, ended, cx| {
            let slot = &mut view.open_page.language.asked;
            let is_this = |asked: &mut Asked| (asked.page == page) & (asked.tag == tag);
            if let Some(asked) = slot.take_if(is_this) {
                *slot = Came::of(&ended).map(|came| Asked { came, ..asked });
                cx.notify();
            }
        });
        cx.notify();
    }
}

impl Came {
    fn of(ended: &Ended) -> Option<Self> {
        match ended {
            Ended::Applied(output) => {
                let agent: Result<Option<AccountNumber>, _> = abi::decode(output);
                Some(Came::Of(agent.ok()?))
            }
            Ended::Refused(why) if why.code == WRONG_STATE => Some(Came::NobodyAnswers),
            ended if ended.is_declined() => None,
            ended => words::not_done(ended).map(Came::Refused),
        }
    }
}

async fn words_in(host: Host, of: Option<Of>) -> Result<Rc<Vec<TranslatedBlock>>, Error> {
    let Some(Of { page, tag, .. }) = of else {
        return Ok(Rc::default());
    };
    let words = host.query_all(|list| pages_contract::ask::Translated {
        page,
        language: tag.clone(),
        list,
    });
    Ok(Rc::new(words.await?))
}

async fn works_at(host: Host, link: Option<String>) -> Result<Vec<Work>, Error> {
    let there = working_view::there(host, link).await?;
    Ok(there.into_values().flatten().collect())
}

pub(crate) fn time_of(until: u64, cx: &App) -> String {
    let said = cx.timed(move |now| design::moment(until, now));
    said.unwrap_or_else(|| design::clock(until))
}
