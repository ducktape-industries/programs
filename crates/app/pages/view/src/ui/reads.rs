//! What the page's lines are drawn from, held from one drawing to the next, and the lines that draw
//! something else than they did: each thing a line reads is compared with what it was, so a change
//! costs the lines it is on and not the page.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use calendar_trait::Days;
use pages_contract::{BlockId, TITLE};
use view::RowsMoved;
use view::accounts::Principal;
use view::design::{Ladder, Sent};
use view::faces::Faces;
use view::find::Found;
use view::renamed::Renames;
use working_view::Shown;

use crate::block::{Kind, Shape};
use crate::byline::Byline;
use crate::columns::{Sizing, Slid, Slides};
use crate::doc::{Doc, Row};
use crate::find::Place;
use crate::fresh::{Done, Edited, Said};
use crate::history::Changed;
use crate::offer::Offered;
use crate::page_lines::{Beside, Laid, Line, position};
use crate::present::Person;
use crate::slides::Placing;
use crate::store::Picture;
use crate::talk_line::TalkLine;
use crate::{Kit, Pages};

/// What stands beside the page's blocks, each at its block.
pub(super) struct Marks {
    pub(super) comments: BTreeMap<Beside, BTreeMap<BlockId, usize>>,
    pub(super) sections: BTreeMap<BlockId, BTreeSet<u64>>,
    pub(super) bylines: Rc<BTreeMap<BlockId, Byline>>,
    pub(super) working: BTreeMap<Beside, Vec<Shown>>,
    pub(super) here: BTreeMap<Beside, Vec<Person>>,
    /// The tables wider than the page, each as far as it is slid.
    pub(super) slid: BTreeMap<BlockId, Slid>,
    pub(super) still: bool,
}

impl Marks {
    pub(super) fn of(view: &Pages, working: BTreeMap<Beside, Vec<Shown>>, k: &Kit) -> Self {
        Self {
            comments: view.comments_beside(),
            sections: view.sections(),
            bylines: match k.margins_hold_faces {
                true => Rc::clone(view.open_page.bylines.told()),
                false => Rc::default(),
            },
            working,
            here: view.people_here(),
            slid: BTreeMap::new(),
            still: false,
        }
    }

    /// Those of `blocks` alone, as they stand on their way out of the page.
    pub(super) fn stilled(&self, blocks: &[BlockId]) -> Self {
        fn kept<T: Clone>(marks: &BTreeMap<u64, T>, blocks: &[BlockId]) -> BTreeMap<u64, T> {
            let mark = |id: &u64| Some((*id, marks.get(id)?.clone()));
            blocks.iter().filter_map(mark).collect()
        }
        fn beside<T: Clone>(
            marks: &BTreeMap<Beside, T>,
            blocks: &[BlockId],
        ) -> BTreeMap<Beside, T> {
            let marks = marks
                .iter()
                .filter(|((block, _), _)| blocks.contains(block));
            marks.map(|(at, mark)| (*at, mark.clone())).collect()
        }
        Self {
            comments: beside(&self.comments, blocks),
            sections: kept(&self.sections, blocks),
            bylines: Rc::new(kept(&self.bylines, blocks)),
            working: beside(&self.working, blocks),
            here: beside(&self.here, blocks),
            slid: kept(&self.slid, blocks),
            still: true,
        }
    }

    pub(super) fn at_work(&self, at: Beside) -> &[Shown] {
        self.working.get(&at).map_or(&[], Vec::as_slice)
    }

    pub(super) fn comments_on(&self, block: BlockId, at: Beside) -> usize {
        let on_the_line = self.comments.get(&at);
        let count = on_the_line.and_then(|on_the_line| on_the_line.get(&block));
        count.copied().unwrap_or_default()
    }

    /// The most comments and agents at work beside any one line of `row`, the comments of `but` aside.
    pub(super) fn most_beside_a_line_of(
        &self,
        row: BlockId,
        but: Option<BlockId>,
    ) -> (usize, usize) {
        let lines = (row, 0)..=(row, usize::MAX);
        let comments = self.comments.range(lines.clone());
        let comments = comments.flat_map(|(_, there)| there.iter());
        let comments = comments.filter(|(block, _)| Some(**block) != but);
        let comments = comments.map(|(_, count)| *count);
        let agents = self.working.range(lines);
        let agents = agents.map(|(_, there)| there.len());
        (
            comments.max().unwrap_or_default(),
            agents.max().unwrap_or_default(),
        )
    }

    fn agents_at_work(&self) -> BTreeMap<BlockId, usize> {
        let blocks = self.working.keys();
        blocks
            .map(|(block, _)| (*block, self.most_beside_a_line_of(*block, None).1))
            .collect()
    }

    fn people(&self) -> impl Iterator<Item = (Beside, u64)> + '_ {
        let bylines = self.bylines.iter().flat_map(|(block, byline)| {
            let wrote = std::iter::once(byline.author).chain(byline.changer);
            let people = wrote.chain(byline.commenters.iter().copied());
            people.map(move |by| ((*block, 0), by))
        });
        let sections = (self.sections.iter())
            .flat_map(|(block, editing)| editing.iter().map(move |by| ((*block, 0), *by)));
        let here = (self.here.iter())
            .flat_map(|(at, people)| people.iter().map(move |person| (*at, person.account)));
        let working = (self.working.iter())
            .flat_map(|(at, there)| there.iter().map(move |shown| (*at, shown.agent)));
        bylines.chain(sections).chain(here).chain(working)
    }
}

/// How every line is laid across the pane, and for whom.
#[derive(PartialEq)]
struct Look {
    wide: bool,
    ladder: Ladder,
    me: Option<u64>,
    only_shows: bool,
    chain: String,
}

/// Everything of the page that its lines are drawn from.
pub(super) struct Reads {
    reading: Rc<()>,
    look: Look,
    margins_hold_faces: bool,
    count: u64,
    laid: Rc<Laid>,
    marks: Rc<Marks>,
    faces: Faces,
    changed: Rc<Changed>,
    behind: Rc<BTreeSet<BlockId>>,
    edits: BTreeMap<BlockId, Edited>,
    said: BTreeMap<BlockId, Said>,
    done: Option<Done>,
    found: Found<Place>,
    selected: Rc<Vec<u64>>,
    led_to: Option<BlockId>,
    struck: BTreeSet<BlockId>,
    acted_on: [Option<BlockId>; 6],
    discussed: Option<BlockId>,
    caret: Option<BlockId>,
    table_in_hand: Option<(BlockId, bool)>,
    under_a_finger: Option<BlockId>,
    folding: Option<BlockId>,
    reveal: Option<(BlockId, u64)>,
    sizing: Option<Sizing>,
    embeds: BTreeMap<BlockId, bool>,
    in_place: BTreeSet<String>,
    renames: Option<Rc<Renames>>,
    files: Option<String>,
    labels: u64,
    pictures: BTreeMap<String, (bool, Option<Picture>, u64)>,
    uploads: BTreeMap<BlockId, (Option<Sent>, Option<String>)>,
    side_w: Option<f32>,
    placed: BTreeMap<Line, Placing>,
    slides_within: Option<Line>,
    offered: Option<Offered>,
    talk: Option<TalkLine>,
    days: (Option<Days>, bool),
}

impl Reads {
    pub(super) fn of(
        view: &Pages,
        doc: &Doc,
        (laid, marks): (&Rc<Laid>, &Rc<Marks>),
        k: &Kit,
    ) -> Self {
        let open = &view.open_page;
        let told = view.told(k);
        let title = doc.row(TITLE);
        let embeds = view
            .embeds
            .range((doc.page.id, 0)..=(doc.page.id, u64::MAX));
        let pictures = open.pictures.iter();
        Self {
            reading: Rc::clone(doc.reading()),
            look: Look {
                wide: view.wide,
                ladder: k.ladder,
                me: view.me,
                only_shows: view.only_shows(),
                chain: view.chain.clone(),
            },
            margins_hold_faces: k.margins_hold_faces,
            count: doc.count(),
            laid: Rc::clone(laid),
            marks: Rc::clone(marks),
            faces: view.faces().clone(),
            changed: Rc::clone(&open.history.changed),
            behind: open.language.behind().cloned().unwrap_or_default(),
            edits: told.map_or_else(BTreeMap::new, |fresh| fresh.edits.clone()),
            said: told.map_or_else(BTreeMap::new, |fresh| fresh.said.clone()),
            done: title.and_then(|title| view.done_of(title, k)),
            found: view.found(),
            selected: Rc::clone(open.selected.ids()),
            led_to: open.selected.led_to(),
            struck: open.struck.clone(),
            acted_on: [
                open.focus.row(),
                open.menu.as_ref().map(|menu| menu.row),
                open.link_under.as_ref().map(|(at, _)| at.words()),
                open.talk.open,
                open.copied,
                open.linking.as_ref().map(|linking| linking.row),
            ],
            discussed: open.talk.open,
            caret: open.focus.caret().map(|words| words.block),
            table_in_hand: view.cell_in_hand().map(|cell| {
                let table = cell.row();
                (table, doc.last_deleted_from(table))
            }),
            under_a_finger: open.in_hand.filter(|_| k.ladder.touch),
            folding: open.folding,
            reveal: open.reveal,
            sizing: open.sizing.clone(),
            embeds: embeds.map(|((_, row), open)| (*row, *open)).collect(),
            in_place: view.in_place.shown(),
            renames: view.renames.ready().cloned(),
            files: view.files.program().map(str::to_owned),
            labels: view.labels.moved(),
            pictures: pictures
                .map(|(path, picture)| {
                    let shown = (
                        picture.is_read,
                        picture.shown.clone(),
                        picture.played.turn(),
                    );
                    (path.clone(), shown)
                })
                .collect(),
            uploads: (view.uploads.of(doc.key()))
                .map(|(block, upload)| {
                    let stopped = upload.stopped().map(str::to_owned);
                    (block, (upload.went(), stopped))
                })
                .collect(),
            side_w: super::side_w(view),
            placed: open.listed.placed(),
            slides_within: open.listed.slides_within(),
            offered: view.offered(),
            talk: view.talk_line(),
            days: open.days.drawn_from(),
        }
    }

    /// The lines that draw something else than from `was`. The rows in hand, with their menus and the
    /// box of comments under them, read much that is theirs alone and are drawn every time.
    pub(super) fn moved_since(&self, was: &Reads, doc: &Doc) -> RowsMoved {
        let is_laid_across_alike =
            Rc::ptr_eq(&self.reading, &was.reading) && (self.look == was.look);
        if !is_laid_across_alike {
            return RowsMoved::All;
        }
        let mut lines = Lines {
            laid: &self.laid,
            numbers: BTreeSet::new(),
        };
        if self.count != was.count {
            lines.written(&doc.rows, was.count);
        }
        self.names_marks(was, &mut lines);
        self.names_people(was, &mut lines);
        self.names_acts(was, &mut lines);
        self.names_tables(was, &mut lines);
        self.names_pictures(was, doc, &mut lines);
        self.names_places(was, &mut lines);
        RowsMoved::Rows(lines.numbers.into_iter().collect())
    }

    fn names_marks(&self, was: &Reads, lines: &mut Lines) {
        let (marks, stood) = (&self.marks, &was.marks);
        if was.margins_hold_faces != self.margins_hold_faces {
            lines.at(marks.sections.keys().copied());
            lines.beside(marks.here.keys().copied());
            lines.whole(self.under_a_finger);
            lines.whole(marks.comments.keys().map(|(row, _)| *row));
        }
        let commented = apart(&stood.comments, &marks.comments);
        lines.whole(commented.map(|(row, _)| row));
        lines.at(apart(&stood.sections, &marks.sections));
        if !Rc::ptr_eq(&stood.bylines, &marks.bylines) {
            lines.at(apart(&stood.bylines, &marks.bylines));
        }
        lines.beside(apart(&stood.working, &marks.working));
        lines.whole(apart(&stood.agents_at_work(), &marks.agents_at_work()));
        lines.beside(apart(&stood.here, &marks.here));
        if !Rc::ptr_eq(&was.changed, &self.changed) {
            lines.at(apart(&was.changed, &self.changed));
        }
        lines.at(was.behind.symmetric_difference(&self.behind).copied());
        lines.at(apart(&was.edits, &self.edits));
        lines.at(apart(&was.said, &self.said));
        if (was.done != self.done) || (was.days != self.days) {
            lines.at([TITLE]);
        }
        let found = self.found.moved_since(&was.found);
        lines.at(found.into_iter().map(Place::words));
    }

    fn names_people(&self, was: &Reads, lines: &mut Lines) {
        if self.faces.same_as(&was.faces) {
            return;
        }
        let mut read: BTreeMap<u64, bool> = BTreeMap::new();
        let mut reads_otherwise = |by: u64| {
            *read.entry(by).or_insert_with(|| {
                let account = Principal::Account(by);
                let name = |faces: &Faces| faces.names().member(&account);
                (name(&was.faces) != name(&self.faces)) || (was.faces.of(by) != self.faces.of(by))
            })
        };
        let edits = self
            .edits
            .iter()
            .map(|(block, edited)| ((*block, 0), edited.by));
        let people = self.marks.people().chain(edits);
        lines.beside(
            people
                .filter(|(_, by)| reads_otherwise(*by))
                .map(|(at, _)| at),
        );
        lines.at(self.said.keys().copied());
        let asks_another_face = |offered: &Offered| reads_otherwise(offered.agent.agent);
        if self.offered.as_ref().is_some_and(asks_another_face) {
            lines.stand([Line::End]);
        }
        if let Some(TalkLine::Said(gist)) = &self.talk {
            let newest = gist.newest.iter().map(|newest| &newest.author);
            let mut shown = gist.writers.iter().chain(newest);
            let is_read_otherwise = shown.any(|by| by.account().is_some_and(&mut reads_otherwise));
            lines.at(is_read_otherwise.then_some(TITLE));
        }
    }

    fn names_acts(&self, was: &Reads, lines: &mut Lines) {
        lines.at((was.acted_on.into_iter()).chain(self.acted_on).flatten());
        lines.feet(was.discussed.into_iter().chain(self.discussed));
        let in_one_place = [
            (was.led_to, self.led_to),
            (was.caret, self.caret),
            (was.folding, self.folding),
        ];
        let moved = in_one_place.into_iter().filter(|(was, now)| was != now);
        lines.at(moved.flat_map(|(was, now)| was.into_iter().chain(now)));
        if was.reveal != self.reveal {
            let revealed = was.reveal.into_iter().chain(self.reveal);
            lines.at(revealed.map(|(block, _)| block));
        }
        lines.at(was.struck.symmetric_difference(&self.struck).copied());
        if was.offered != self.offered {
            lines.stand([Line::End]);
        }
        lines.at((was.talk != self.talk).then_some(TITLE));
        if was.under_a_finger != self.under_a_finger {
            lines.whole(was.under_a_finger.into_iter().chain(self.under_a_finger));
        }
        if was.selected != self.selected {
            let chosen = was.selected.iter().chain(&*self.selected);
            lines.whole(chosen.copied());
        }
    }

    fn names_tables(&self, was: &Reads, lines: &mut Lines) {
        let (stood, slid) = (&was.marks.slid, &self.marks.slid);
        lines.whole(apart(&in_every_line(stood), &in_every_line(slid)));
        lines.feet(apart(stood, slid));
        if was.table_in_hand != self.table_in_hand {
            let in_hand = was.table_in_hand.into_iter().chain(self.table_in_hand);
            lines.whole(in_hand.map(|(table, _)| table));
        }
        if was.sizing != self.sizing {
            let sized = was.sizing.iter().chain(&self.sizing);
            lines.whole(sized.map(|sizing| sizing.table));
        }
    }

    fn names_pictures(&self, was: &Reads, doc: &Doc, lines: &mut Lines) {
        lines.at(apart(&was.embeds, &self.embeds));
        lines.at(apart(&was.uploads, &self.uploads));
        let is_same_rename = match (&was.renames, &self.renames) {
            (Some(was), Some(now)) => Rc::ptr_eq(was, now),
            (was, now) => was.is_none() & now.is_none(),
        };
        let is_same_rename = is_same_rename & (was.files == self.files);
        let are_links_said_alike = is_same_rename & (was.labels == self.labels);
        let are_links_shown_alike = are_links_said_alike & (was.in_place == self.in_place);
        if was.side_w != self.side_w {
            lines.at(self.said.keys().copied());
        }
        let read: BTreeSet<String> = apart(&was.pictures, &self.pictures).collect();
        if are_links_shown_alike & read.is_empty() {
            return;
        }
        for row in doc.drawn() {
            match &row.block.kind {
                Kind::Embed { .. } if !are_links_shown_alike => lines.at([row.id]),
                Kind::Image { url } if read.contains(url) => lines.at([row.id]),
                _ => {}
            }
        }
    }

    fn names_places(&self, was: &Reads, lines: &mut Lines) {
        lines.stand(apart(&was.placed, &self.placed));
        if was.slides_within != self.slides_within {
            lines.stand(was.slides_within.into_iter().chain(self.slides_within));
        }
        if !Rc::ptr_eq(&was.laid, &self.laid) {
            lines.numbers.extend(0..self.laid.lines.len().min(FIRST));
            lines.stand(was.laid.lines.iter().take(FIRST).copied());
        }
    }
}

/// How many lines at the top of the page are drawn by their number: the first has room above it,
/// and a picture right under the title gives way to the scroll.
const FIRST: usize = 2;

/// What every line of a table wider than the page draws of how far it is slid: the bar under its last
/// line says more.
fn in_every_line(slid: &BTreeMap<BlockId, Slid>) -> BTreeMap<BlockId, (f32, Slides)> {
    let drawn = |slid: &Slid| (slid.slide.rems, slid.slide.slides());
    (slid.iter())
        .map(|(table, slid)| (*table, drawn(slid)))
        .collect()
}

/// The keys of which `was` and `now` hold something else.
fn apart<'a, K: Ord + Clone, V: PartialEq>(
    was: &'a BTreeMap<K, V>,
    now: &'a BTreeMap<K, V>,
) -> impl Iterator<Item = K> + 'a {
    let left = was.iter().filter(|(key, held)| now.get(key) != Some(held));
    let come = now.keys().filter(|key| !was.contains_key(key));
    left.map(|(key, _)| key).chain(come).cloned()
}

/// The numbers of the lines that are drawn again, found by what is on them.
struct Lines<'a> {
    laid: &'a Laid,
    numbers: BTreeSet<usize>,
}

impl Lines<'_> {
    fn at(&mut self, blocks: impl IntoIterator<Item = BlockId>) {
        self.beside(blocks.into_iter().map(|block| (block, 0)));
    }

    fn beside(&mut self, marks: impl IntoIterator<Item = Beside>) {
        let laid = self.laid;
        let lines = marks.into_iter().filter_map(|(block, line)| {
            let place = laid.place(block)?;
            let has_lines = matches!(laid.lines.get(place.line), Some(Line::Table(..)));
            Some(place.line + line * usize::from(has_lines))
        });
        self.numbers.extend(lines);
    }

    /// Every line of each block, which a table has several of.
    fn whole(&mut self, blocks: impl IntoIterator<Item = BlockId>) {
        let laid = self.laid;
        let own = blocks
            .into_iter()
            .filter_map(|block| laid.numbers_of(block));
        self.numbers.extend(own.flatten());
    }

    fn feet(&mut self, blocks: impl IntoIterator<Item = BlockId>) {
        let laid = self.laid;
        let own = blocks
            .into_iter()
            .filter_map(|block| laid.numbers_of(block));
        self.numbers.extend(own.map(|lines| lines.end - 1));
    }

    fn stand(&mut self, lines: impl IntoIterator<Item = Line>) {
        let laid = self.laid;
        let numbers = lines.into_iter().filter_map(|line| position(laid, line));
        self.numbers.extend(numbers);
    }

    /// The rows written in or placed after `count`. A table's first line names its columns, which
    /// every cell under it says.
    fn written(&mut self, rows: &[Row], count: u64) {
        for row in rows {
            if !row.block.kind.is_table() {
                self.at((row.moved > count).then_some(row.id));
                continue;
            }
            let heads = row.lines.first();
            match (row.moved > count) | heads.is_some_and(|heads| heads.moved > count) {
                true => self.whole([row.id]),
                false => {
                    let written = row.lines.iter().filter(|line| line.moved > count);
                    self.at(written.map(|line| line.id));
                }
            }
            self.written(&row.children, count);
        }
    }
}
