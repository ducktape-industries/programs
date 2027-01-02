//! A block's words between the page and the host's field that shows them: what the field is asked for
//! when the words change elsewhere, what is typed before it answers, and the caret in the words' own
//! offsets. A row and a table's cell are held the same way.
use std::ops::Range;

use pages_contract::text::{self, transform};
use pages_contract::{BlockId, Splice, markdown};
use view::TextField;
use view::wire::{Edit, TakenEdit, TextChange, WidgetCommand, carry_marks, put_in};

use crate::blocks;
use crate::inline::{Inline, is_in_its_word};
use crate::sync::splice_between;

/// How the field is asked for an edit: as the writer's own, which his undo takes back, or as
/// somebody else's, which it leaves alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Replace,
    TakeIn,
}

/// An edit the words took in and the field is still to be asked for.
struct Waiting {
    splice: Splice,
    way: Way,
}

/// An edit of the field asked of the host and not yet heard back: the host's text it goes into, what
/// was typed there since, and what the words took in after it.
pub(crate) struct Asked {
    command: WidgetCommand,
    host: String,
    since: Vec<Edit>,
    rest: Vec<Waiting>,
}

impl Asked {
    fn way(&self) -> Way {
        match self.command {
            WidgetCommand::TakeIn { .. } => Way::TakeIn,
            _ => Way::Replace,
        }
    }

    pub(crate) fn is_the_writers(&self) -> bool {
        let rest = self.rest.iter().any(|waiting| waiting.way == Way::Replace);
        rest | (self.way() == Way::Replace)
    }

    fn landing(&self) -> Vec<TakenEdit> {
        self.command.comes_to(&self.host, &self.since)
    }

    fn splices(&self) -> Vec<Splice> {
        let landing = self.landing().into_iter().rev();
        landing
            .map(|edit| Splice {
                at: edit.range.start,
                delete: edit.range.end - edit.range.start,
                insert: edit.text,
            })
            .collect()
    }
}

enum Piece<'a> {
    Stood(Range<usize>),
    Put(&'a str),
}

impl Piece<'_> {
    fn len(&self) -> usize {
        match self {
            Piece::Stood(range) => range.len(),
            Piece::Put(words) => words.len(),
        }
    }

    fn split(self, at: usize) -> (Self, Self) {
        match self {
            Piece::Stood(range) => {
                let middle = range.start + at;
                (
                    Piece::Stood(range.start..middle),
                    Piece::Stood(middle..range.end),
                )
            }
            Piece::Put(words) => {
                let (first, rest) = words.split_at(at);
                (Piece::Put(first), Piece::Put(rest))
            }
        }
    }
}

fn cut(pieces: Vec<Piece>, at: usize) -> (Vec<Piece>, Vec<Piece>) {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let mut start = 0;
    for piece in pieces {
        let len = piece.len();
        let (first, rest) = piece.split(at.saturating_sub(start).min(len));
        before.extend(Some(first).filter(|piece| piece.len() > 0));
        after.extend(Some(rest).filter(|piece| piece.len() > 0));
        start += len;
    }
    (before, after)
}

fn places(len: usize, edits: &[Splice]) -> Vec<TakenEdit> {
    let pieces = (edits.iter()).fold(vec![Piece::Stood(0..len)], |pieces, edit| {
        let (mut pieces, rest) = cut(pieces, edit.at as usize);
        let (_, after) = cut(rest, edit.delete as usize);
        pieces.push(Piece::Put(&edit.insert));
        pieces.extend(after);
        pieces
    });
    let mut places = Vec::new();
    let (mut at, mut text) = (0, String::new());
    for piece in pieces.into_iter().chain([Piece::Stood(len..len)]) {
        match piece {
            Piece::Put(words) => text.push_str(words),
            Piece::Stood(range) => {
                let place = TakenEdit {
                    range: (at..range.start).into(),
                    text: std::mem::take(&mut text),
                    token: None,
                };
                places.extend(Some(place).filter(|place| !place.is_nothing()));
                at = range.end;
            }
        }
    }
    places
}

fn typed_over_waiting(typed: Vec<Splice>, waiting: Vec<Waiting>) -> (Vec<Splice>, Vec<Waiting>) {
    let mut typed = typed;
    let mut carried = Vec::new();
    for Waiting { splice, way } in waiting {
        let (over, splices) = transform(&typed, std::slice::from_ref(&splice));
        typed = over;
        carried.extend(splices.into_iter().map(|splice| Waiting { splice, way }));
    }
    (typed, carried)
}

/// The words of the block `id` and the field over them.
pub(crate) struct Hand<'a> {
    pub(crate) id: BlockId,
    pub(crate) links: bool,
    pub(crate) inline: &'a mut Inline,
    pub(crate) field: &'a mut TextField,
    pub(crate) asked: &'a mut Option<Asked>,
    pub(crate) typing: &'a mut Option<usize>,
}

pub(crate) fn field_id(block: BlockId) -> String {
    format!("pages-block-{block}")
}

pub(crate) fn seeded(inline: &Inline) -> TextField {
    let mut field = TextField::default();
    field.reset_with(
        inline.text.clone(),
        inline.tokens.clone(),
        inline.marks.clone(),
    );
    field
}

fn caret_over(at: usize, splice: &Splice) -> usize {
    let (from, to) = (splice.at as usize, (splice.at + splice.delete) as usize);
    match (at <= from, at >= to) {
        (true, _) => at,
        (false, true) => at - (to - from) + splice.insert.len(),
        (false, false) => from + splice.insert.len(),
    }
}

/// Where a caret at `at` stands once `edits` are made.
pub(crate) fn carried<'a>(at: usize, edits: impl IntoIterator<Item = &'a Splice>) -> usize {
    edits.into_iter().fold(at, caret_over)
}

/// The field's selection in the words the page holds, which may be ahead of the field.
pub(crate) fn selection(field: &TextField, asked: Option<&Asked>) -> Range<usize> {
    let held = field.selection();
    let Some(asked) = asked else { return held };
    let sent = asked.splices();
    let rest = || asked.rest.iter().map(|waiting| &waiting.splice);
    let in_the_words = |at| carried(at, sent.iter().chain(rest()));
    in_the_words(held.start)..in_the_words(held.end)
}

pub(crate) fn goes_to(field: &TextField, asked: Option<&Asked>) -> Range<usize> {
    let Some(asked) = asked else {
        return field.selection();
    };
    let WidgetCommand::Replace { cursor, .. } = &asked.command else {
        return selection(field, Some(asked));
    };
    let rest = || asked.rest.iter().map(|waiting| &waiting.splice);
    let typed =
        |at: u32| (asked.since.iter()).fold(at as usize, |at, edit| typed_over(at, Some(*edit)));
    let in_the_words = |at| carried(typed(at), rest());
    in_the_words(cursor.start)..in_the_words(cursor.end)
}

pub(crate) fn chooses(field: &TextField, block: BlockId, chosen: Range<usize>) -> WidgetCommand {
    let at = chosen.start;
    let mut asks = field.replace(field_id(block), at..at, "", None, at);
    if let WidgetCommand::Replace { cursor, .. } = &mut asks {
        *cursor = chosen.into();
    }
    asks
}

fn typed_over(at: usize, edit: Option<Edit>) -> usize {
    let Some(edit) = edit else { return at };
    let (start, end) = (edit.range.start as usize, edit.range.end as usize);
    match (at <= start, at >= end) {
        (true, _) => at,
        (false, true) => at - (end - start) + edit.len as usize,
        (false, false) => start,
    }
}

fn typed_at(inline: &Inline, edit: Option<Edit>, old: Option<usize>) -> Option<usize> {
    let typed = edit.filter(|edit| edit.len > 0);
    let new = typed.map(|edit| (edit.range.start + edit.len) as usize);
    let open = |at: &usize| inline.typing_in(*at);
    new.filter(open).or(old.filter(open))
}

impl Hand<'_> {
    /// A new field over `inline`, whatever the one before it was asked.
    pub(crate) fn reseed(&mut self, inline: Inline) {
        *self.field = seeded(&inline);
        *self.inline = inline;
        *self.asked = None;
        *self.typing = None;
    }

    /// The words are `inline` now by `edits` made for the writer elsewhere than in the field, which is
    /// asked for them, its caret put at `caret`.
    pub(crate) fn put(
        &mut self,
        inline: Inline,
        edits: Vec<Splice>,
        caret: Option<usize>,
    ) -> Option<WidgetCommand> {
        self.moved(inline, edits, Way::Replace, caret)
    }

    /// The words are `inline` now by `edits` somebody else made, which the writer's undo leaves alone
    /// where the host takes them in as theirs.
    pub(crate) fn hear(
        &mut self,
        inline: Inline,
        edits: Vec<Splice>,
        host_takes_in: bool,
    ) -> Option<WidgetCommand> {
        let way = match host_takes_in {
            true => Way::TakeIn,
            false => Way::Replace,
        };
        self.moved(inline, edits, way, None)
    }

    fn moved(
        &mut self,
        inline: Inline,
        edits: Vec<Splice>,
        way: Way,
        caret: Option<usize>,
    ) -> Option<WidgetCommand> {
        *self.inline = inline;
        let waiting = edits.into_iter().map(|splice| Waiting { splice, way });
        if let Some(asked) = self.asked {
            asked.rest.extend(waiting);
            return None;
        }
        let ask = self.ask(waiting.collect(), way, caret);
        self.draw_marks();
        ask
    }

    /// The marks stand in the words: the field draws them unless it waits for other words.
    pub(crate) fn draw_marks(&mut self) {
        if self.asked.is_none() {
            self.field.set_marks(self.inline.marks.clone());
        }
    }

    pub(crate) fn one_line(&mut self) -> Option<WidgetCommand> {
        if !self.inline.text.contains('\n') {
            return None;
        }
        let chosen = selection(self.field, self.asked.as_ref());
        self.reseed(Inline {
            text: self.inline.text.replace('\n', " "),
            ..self.inline.clone()
        });
        Some(chooses(self.field, self.id, chosen))
    }

    fn take(&mut self, edits: &[Splice]) {
        let mut words = self.inline.text.clone();
        if text::apply(&mut words, edits).is_err() {
            return;
        }
        let mut marks = blocks::marks_out(self.inline);
        text::carry_marks(&mut marks, edits);
        *self.inline = blocks::inline_in(&words, &marks);
    }

    fn unseated_mention(&self) -> Option<TakenEdit> {
        let (held, wanted) = (self.field.tokens(), &self.inline.tokens);
        let missing = wanted.iter().find(|token| !held.contains(token));
        let extra = held.iter().find(|token| !wanted.contains(token));
        let (range, token) = match (missing, extra) {
            (Some(token), _) => (token.range, Some(token.id.clone())),
            (None, Some(token)) => (token.range, None),
            (None, None) => return None,
        };
        let text = self.inline.text.get(range.range())?.to_owned();
        Some(TakenEdit { range, text, token })
    }

    fn command(&self, edits: Vec<TakenEdit>, way: Way, caret: Option<usize>) -> WidgetCommand {
        let id = field_id(self.id);
        let one = match (way, edits.as_slice()) {
            (Way::Replace, [one]) => one.clone(),
            _ => return self.field.take_in(id, edits),
        };
        let caret = caret.unwrap_or_else(|| {
            let at = one.edit().map(self.field.selection().start as u32);
            at as usize
        });
        self.field
            .replace(id, one.range.range(), one.text, one.token, caret)
    }

    fn ask(
        &mut self,
        mut waiting: Vec<Waiting>,
        way: Way,
        caret: Option<usize>,
    ) -> Option<WidgetCommand> {
        let host = self.field.text();
        let way = waiting.first().map_or(way, |first| first.way);
        let same_way = waiting.iter().take_while(|each| each.way == way).count();
        let mut rest = waiting.split_off(same_way);
        let mut splices: Vec<Splice> = waiting.into_iter().map(|each| each.splice).collect();
        let mut words = host.clone();
        let fits = text::apply(&mut words, &splices).is_ok();
        let leads_to_the_words = !rest.is_empty() | (words == self.inline.text);
        if !(fits & leads_to_the_words) {
            rest.clear();
            words.clone_from(&self.inline.text);
            splices = Vec::from_iter(splice_between(&host, &words));
        }
        if words == host {
            return match rest.is_empty() {
                true => Some(self.command(vec![self.unseated_mention()?], way, caret)),
                false => self.ask(rest, way, caret),
            };
        }
        if way == Way::Replace {
            splices = Vec::from_iter(splice_between(&host, &words));
        }
        let command = self.command(places(host.len(), &splices), way, caret);
        *self.asked = Some(Asked {
            command: command.clone(),
            host,
            since: Vec::new(),
            rest,
        });
        Some(command)
    }

    /// What the host's field tells: whether the words moved by it, and what it is asked next.
    pub(crate) fn changed(&mut self, change: &TextChange) -> (bool, Option<WidgetCommand>) {
        if self.asked.is_some() {
            return self.settle(change);
        }
        *self.typing = self.typing.map(|at| typed_over(at, change.edit));
        let marks = match &change.marks {
            Some(marks) => marks.clone(),
            None => carry_marks(&self.inline.marks, change.edit),
        };
        let mut inline = Inline {
            text: change.text.clone(),
            marks,
            tokens: change.tokens.clone(),
        };
        let inserted = change.edit.map_or(0..0, |edit| {
            let start = edit.range.start as usize;
            start..start + edit.len as usize
        });
        let settles = self.links & change.preedit.is_none();
        let caret = Some(change.cursor.start as usize);
        let linked = settles && inline.link_bare(inserted, *self.typing, caret);
        if settles {
            *self.typing = typed_at(&inline, change.edit, *self.typing);
        }
        let inline = inline.tidy();
        let moved = inline != *self.inline;
        *self.inline = inline;
        if linked {
            self.field.set_marks(self.inline.marks.clone());
        }
        (moved, None)
    }

    fn settle(&mut self, change: &TextChange) -> (bool, Option<WidgetCommand>) {
        let Some(mut asked) = self.asked.take() else {
            return (false, None);
        };
        let Some(edit) = change.edit else {
            *self.asked = Some(asked);
            return (false, None);
        };
        let landing = asked.landing();
        if put_in(&asked.host, &landing).as_ref() == Some(&change.text) {
            let over = |at, edit: &TakenEdit| typed_over(at, Some(edit.edit()));
            *self.typing = (self.typing).map(|at| landing.iter().rev().fold(at, over));
            return self.landed(asked, change);
        }
        *self.typing = self.typing.map(|at| typed_over(at, change.edit));
        let start = edit.range.start as usize;
        let typed_end = start + edit.len as usize;
        let typed = Splice {
            at: edit.range.start,
            delete: edit.range.end - edit.range.start,
            insert: (change.text.get(start..typed_end))
                .unwrap_or_default()
                .to_owned(),
        };
        let in_link = (markdown::bare_links(&change.text).iter())
            .any(|link| is_in_its_word(&change.text, link, typed_end));
        if self.links & in_link & (edit.len > 0) {
            *self.typing = Some(typed_end);
        }
        let (typed, _) = transform(&[typed], &asked.splices());
        let (typed, rest) = typed_over_waiting(typed, asked.rest);
        self.take(&typed);
        asked.rest = rest;
        asked.since.push(edit);
        asked.host.clone_from(&change.text);
        let lands = put_in(&asked.host, &asked.landing());
        let has_nothing_left = lands.is_none_or(|words| words == asked.host);
        if has_nothing_left {
            return (true, self.landed(asked, change).1);
        }
        *self.asked = Some(asked);
        (true, None)
    }

    fn landed(&mut self, asked: Asked, change: &TextChange) -> (bool, Option<WidgetCommand>) {
        let way = asked.way();
        let command = self.ask(asked.rest, way, None);
        let mut linked = false;
        if self.asked.is_none() {
            let caret = Some(change.cursor.start as usize);
            let typing = self.typing.filter(|_| self.links);
            linked = typing.is_some() && self.inline.link_bare(0..0, typing, caret);
            *self.typing = typing.filter(|at| self.inline.typing_in(*at));
            self.field.set_marks(self.inline.marks.clone());
        }
        (linked, command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block's words, the field over them and the host's own copy of the field.
    struct Shown {
        inline: Inline,
        field: TextField,
        asked: Option<Asked>,
        typing: Option<usize>,
        host: String,
        revision: u64,
        log: Vec<(u64, Edit)>,
    }

    fn splice(range: Range<usize>, insert: &str) -> Splice {
        Splice {
            at: range.start as u32,
            delete: range.len() as u32,
            insert: insert.into(),
        }
    }

    impl Shown {
        fn of(text: &str) -> Self {
            let inline = Inline::plain(text);
            Shown {
                field: seeded(&inline),
                inline,
                asked: None,
                typing: None,
                host: text.into(),
                revision: 0,
                log: Vec::new(),
            }
        }

        fn hand(&mut self) -> Hand<'_> {
            Hand {
                id: 5,
                links: true,
                inline: &mut self.inline,
                field: &mut self.field,
                asked: &mut self.asked,
                typing: &mut self.typing,
            }
        }

        fn hears(&mut self, edits: &[Splice], host_takes_in: bool) -> Option<WidgetCommand> {
            let mut words = self.inline.text.clone();
            text::apply(&mut words, edits).expect("the edits fit the words");
            let words = Inline::plain(words);
            self.hand().hear(words, edits.to_vec(), host_takes_in)
        }

        fn told(&mut self, host: String, edits: &[Edit]) -> Option<WidgetCommand> {
            self.revision += 1;
            self.host = host;
            let made = edits.iter().map(|edit| (self.revision, *edit));
            self.log.extend(made);
            let change = TextChange {
                generation: self.field.generation(),
                revision: self.revision,
                edit: edits.iter().copied().reduce(Edit::then),
                text: self.host.clone(),
                cursor: self.field.selection().into(),
                preedit: None,
                tokens: Vec::new(),
                marks: Some(Vec::new()),
                by: None,
            };
            self.field.apply(&change);
            self.hand().changed(&change).1
        }

        fn types(&mut self, range: Range<usize>, words: &str) -> Option<WidgetCommand> {
            let typed = TakenEdit {
                range: range.into(),
                text: words.into(),
                token: None,
            };
            let edit = typed.edit();
            let host = put_in(&self.host, &[typed]).expect("on the text");
            self.told(host, &[edit])
        }

        fn carries_out(&mut self, command: &WidgetCommand) -> Option<WidgetCommand> {
            let (_, read) = command.read_at().expect("an edit of the text");
            let since = self.log.iter().filter(|(at, _)| *at > read);
            let since: Vec<Edit> = since.map(|(_, edit)| *edit).collect();
            let landing = command.comes_to(&self.host, &since);
            let landed = put_in(&self.host, &landing).expect("on the text");
            if landed == self.host {
                return None;
            }
            let edits: Vec<Edit> = landing.iter().rev().map(TakenEdit::edit).collect();
            self.told(landed, &edits)
        }
    }

    fn every_edit(text: &str, words: &'static str) -> Vec<(Range<usize>, &'static str)> {
        let ends = |start| (start..=text.len()).map(move |end| start..end);
        let ranges = (0..=text.len()).flat_map(ends);
        ranges
            .flat_map(|range| [(range.clone(), ""), (range, words)])
            .filter(|(range, words)| !(range.is_empty() & words.is_empty()))
            .collect()
    }

    fn after(text: &str, edits: &[Splice]) -> String {
        let mut words = text.to_owned();
        text::apply(&mut words, edits).expect("the edits fit");
        words
    }

    fn letters(words: &str) -> Vec<char> {
        let mut letters: Vec<char> = words.chars().collect();
        letters.sort_unstable();
        letters
    }

    #[test]
    fn edits_in_turn_are_the_places_of_the_text_before_them_all() {
        let text = "abc";
        for (first, one) in every_edit(text, "12") {
            let first = splice(first, one);
            let between = after(text, std::slice::from_ref(&first));
            for (second, two) in every_edit(&between, "3") {
                let edits = [first.clone(), splice(second, two)];
                let places = places(text.len(), &edits);
                assert_eq!(
                    put_in(text, &places),
                    Some(after(text, &edits)),
                    "{edits:?}"
                );
                let apart = |pair: &[TakenEdit]| pair[0].range.end < pair[1].range.start;
                assert!(places.windows(2).all(apart), "{edits:?} {places:?}");
            }
        }
    }

    #[test]
    fn whatever_is_typed_before_anothers_words_land_the_field_ends_at_what_the_page_holds() {
        let text = "abc";
        let mut others = Vec::new();
        for (first, one) in every_edit(text, "1") {
            let first = splice(first, one);
            let between = after(text, std::slice::from_ref(&first));
            others.push(vec![first.clone()]);
            let second = every_edit(&between, "2").into_iter();
            others.extend(second.map(|(range, two)| vec![first.clone(), splice(range, two)]));
        }
        for heard in &others {
            for (range, words) in every_edit(text, "x") {
                for host_takes_in in [true, false] {
                    let mut shown = Shown::of(text);
                    let Some(ask) = shown.hears(heard, host_takes_in) else {
                        continue;
                    };
                    let case = format!("{heard:?} {range:?} {words} {host_takes_in}");
                    let mut next = shown.types(range.clone(), words);
                    let healed = shown.carries_out(&ask);
                    next = next.or(healed);
                    assert!(
                        !(host_takes_in & next.is_some()),
                        "one ask is enough: {case}"
                    );
                    while let Some(ask) = next {
                        next = shown.carries_out(&ask);
                    }
                    assert!(shown.asked.is_none(), "{case}");
                    assert_eq!(shown.host, shown.inline.text, "{case}");
                    assert_eq!(shown.host.contains('x'), words == "x", "{case}");
                    if !host_takes_in {
                        continue;
                    }
                    let (typed, _) = transform(&[splice(range.clone(), words)], heard);
                    let on_the_page = after(&after(text, heard), &typed);
                    assert_eq!(letters(&shown.host), letters(&on_the_page), "{case}");
                }
            }
        }
    }

    #[test]
    fn anothers_words_are_taken_in_and_the_writers_own_edits_replace() {
        let mut shown = Shown::of("one two");
        let edits = [splice(0..0, "1 "), splice(9..9, "!")];
        let ask = shown.hears(&edits, true).expect("the field is asked");
        let WidgetCommand::TakeIn { edits, .. } = &ask else {
            panic!("somebody else's words: {ask:?}");
        };
        let place = |at: usize, text: &str| TakenEdit {
            range: (at..at).into(),
            text: text.into(),
            token: None,
        };
        assert_eq!(edits.as_slice(), [place(0, "1 "), place(7, "!")]);
        let cut = [splice(5..10, "")];
        let kept = Inline::plain(after(&shown.inline.text, &cut));
        assert_eq!(shown.hand().put(kept, cut.to_vec(), Some(5)), None);
        assert_eq!(shown.hears(&[splice(0..1, "2")], true), None);
        let own = shown.carries_out(&ask).expect("the writer's cut goes next");
        assert!(matches!(own, WidgetCommand::Replace { .. }), "{own:?}");
        let theirs = shown
            .carries_out(&own)
            .expect("and what was heard after it");
        assert!(matches!(theirs, WidgetCommand::TakeIn { .. }), "{theirs:?}");
        assert_eq!(shown.carries_out(&theirs), None);
        assert!(shown.asked.is_none());
        assert_eq!(
            (shown.host.as_str(), shown.inline.text.as_str()),
            ("2 one", "2 one")
        );
        let older = shown.hears(&[splice(0..1, "3")], false);
        assert!(matches!(older, Some(WidgetCommand::Replace { .. })));
    }

    #[test]
    fn a_letter_both_took_out_leaves_the_field_open_to_the_next_words() {
        for host_takes_in in [true, false] {
            let mut shown = Shown::of("abc");
            let ask = shown.hears(&[splice(1..2, "")], host_takes_in);
            let ask = ask.expect("the field is asked");
            assert_eq!(shown.types(1..2, ""), None);
            assert_eq!(shown.carries_out(&ask), None, "nothing is left to take out");
            let next = shown.hears(&[splice(2..2, "!")], host_takes_in);
            let next = next.expect("the next words are asked for at once");
            assert_eq!(shown.carries_out(&next), None);
            assert_eq!(
                (shown.host.as_str(), shown.inline.text.as_str()),
                ("ac!", "ac!")
            );
        }
    }

    #[test]
    fn a_mention_somebody_wrote_leaves_the_field_open_to_the_next_words() {
        let mut shown = Shown::of("hi ");
        let mention = view::wire::TextToken {
            range: (3..7).into(),
            id: "ada".into(),
        };
        let words = Inline {
            tokens: vec![mention.clone()],
            ..Inline::plain("hi @ada")
        };
        let said = vec![splice(3..3, "@ada")];
        let ask = shown.hand().hear(words.clone(), said, true);
        let ask = ask.expect("the field is asked for the words");
        let seat = shown.carries_out(&ask).expect("and then for the mention");
        let WidgetCommand::TakeIn { edits, .. } = &seat else {
            panic!("somebody else's mention: {seat:?}");
        };
        let place = TakenEdit {
            range: mention.range,
            text: "@ada".into(),
            token: Some(mention.id),
        };
        assert_eq!(edits.as_slice(), [place]);
        assert_eq!(shown.carries_out(&seat), None, "the text is as it was");
        let more = Inline {
            text: "hi @ada!".into(),
            ..words
        };
        let next = shown.hand().hear(more, vec![splice(7..7, "!")], true);
        assert!(next.is_some(), "the next words are asked for at once");
    }
}
