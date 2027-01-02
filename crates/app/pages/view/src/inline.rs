//! A block's words in the editor: the text its field shows, the marks drawn over it and the
//! mentions held whole, with the edits typing and the mark buttons make to them.
use view::prelude::*;
use view::wire::{Mark, TextMark, TextRange, TextToken};
use view::{FontStyle, FontWeight, HighlightStyle, StrikethroughStyle, UnderlineStyle};

pub(crate) use pages_contract::markdown::Names;
use pages_contract::markdown::address;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Inline {
    pub(crate) text: String,
    pub(crate) marks: Vec<TextMark>,
    pub(crate) tokens: Vec<TextToken>,
}

/// Whether whoever stands at `at` is still in the word `link` opens. Its end alone doesn't say that a
/// link is written out: `hong@mail.co` goes on to `hong@mail.co.kr` over a dot that is none of it yet.
pub(crate) fn is_in_its_word(text: &str, link: &std::ops::Range<usize>, at: usize) -> bool {
    let since = text.get(link.end..at).unwrap_or_default();
    (link.start < at) & !since.contains(char::is_whitespace)
}

impl Inline {
    pub(crate) fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub(crate) fn is_markdown(mark: &Mark) -> bool {
        !matches!(
            mark,
            Mark::Comment { .. } | Mark::Found { .. } | Mark::CodeBlock { .. }
        )
    }

    pub(crate) fn typing_in(&self, at: usize) -> bool {
        (pages_contract::markdown::bare_links(&self.text).into_iter()).any(|link| {
            let linked = (self.marks.iter()).any(|mark| {
                matches!(mark.mark, Mark::Link(_))
                    & ((mark.range.start as usize) < link.end)
                    & (link.start < (mark.range.end as usize))
            });
            is_in_its_word(&self.text, &link, at) & !linked
        })
    }

    pub(crate) fn link_bare(
        &mut self,
        inserted: std::ops::Range<usize>,
        typing: Option<usize>,
        caret: Option<usize>,
    ) -> bool {
        let marked = |link: &std::ops::Range<usize>| {
            (self.marks.iter()).any(|mark| {
                let is_link = matches!(mark.mark, Mark::Link(_));
                let meets = ((mark.range.start as usize) < link.end)
                    & (link.start < (mark.range.end as usize));
                is_link & meets
            })
        };
        let settled = |link: &std::ops::Range<usize>| {
            let is_in = |at| is_in_its_word(&self.text, link, at);
            let was_in = typing.is_some_and(is_in);
            let caret_away = caret.is_none_or(|caret| (caret != link.start) & !is_in(caret));
            let came_whole = (inserted.start <= link.start) & (link.end <= inserted.end);
            (was_in & caret_away) | came_whole
        };
        let linked: Vec<TextMark> = pages_contract::markdown::bare_links(&self.text)
            .into_iter()
            .filter(|link| !marked(link) & settled(link))
            .map(|link| TextMark {
                mark: Mark::Link(address(&self.text[link.clone()])),
                range: TextRange::from(link),
            })
            .collect();
        let any = !linked.is_empty();
        self.marks.extend(linked);
        any
    }

    pub(crate) fn tidy(mut self) -> Self {
        self.marks.retain(|mark| Self::is_markdown(&mark.mark));
        self.marks.retain(|mark| mark.range.start < mark.range.end);
        self.marks
            .sort_by_key(|mark| (mark.range.start, mark.range.end, rank(&mark.mark)));
        self.marks.dedup();
        self
    }

    pub(crate) fn slice(&self, range: std::ops::Range<usize>) -> Inline {
        let (from, to) = (range.start as u32, range.end as u32);
        let inside = |start: u32, end: u32| {
            let start = start.max(from);
            let end = end.min(to);
            (start < end).then(|| TextRange {
                start: start - from,
                end: end - from,
            })
        };
        Inline {
            text: self.text[range].to_owned(),
            marks: self
                .marks
                .iter()
                .filter_map(|mark| {
                    inside(mark.range.start, mark.range.end).map(|range| TextMark {
                        range,
                        mark: mark.mark.clone(),
                    })
                })
                .collect(),
            tokens: self
                .tokens
                .iter()
                .filter(|token| (token.range.start >= from) & (token.range.end <= to))
                .map(|token| TextToken {
                    range: TextRange {
                        start: token.range.start - from,
                        end: token.range.end - from,
                    },
                    id: token.id.clone(),
                })
                .collect(),
        }
    }

    pub(crate) fn append(&mut self, other: &Inline) {
        let shift = self.text.len() as u32;
        let moved = |range: TextRange| TextRange {
            start: range.start + shift,
            end: range.end + shift,
        };
        self.text.push_str(&other.text);
        self.marks.extend(other.marks.iter().map(|mark| TextMark {
            range: moved(mark.range),
            mark: mark.mark.clone(),
        }));
        self.tokens
            .extend(other.tokens.iter().map(|token| TextToken {
                range: moved(token.range),
                id: token.id.clone(),
            }));
        let joined = std::mem::take(self).tidy();
        *self = joined;
        self.join_touching();
    }

    fn join_touching(&mut self) {
        let mut joined: Vec<TextMark> = Vec::new();
        for mark in std::mem::take(&mut self.marks) {
            let touching = joined
                .iter_mut()
                .find(|kept| (kept.mark == mark.mark) & (kept.range.end >= mark.range.start));
            match touching {
                Some(kept) => kept.range.end = kept.range.end.max(mark.range.end),
                None => joined.push(mark),
            }
        }
        self.marks = joined;
    }

    pub(crate) fn has(&self, mark: &Mark, range: std::ops::Range<usize>) -> bool {
        let marked = || (self.marks.iter()).filter(|kept| same_kind(&kept.mark, mark));
        let end_of_the_one_over = |at: usize| {
            let mut ranges = marked().map(|kept| kept.range.range());
            ranges.find(|over| over.contains(&at)).map(|over| over.end)
        };
        let mut at = range.start;
        while at < range.end {
            match end_of_the_one_over(at) {
                Some(end) => at = end,
                None => return false,
            }
        }
        !range.is_empty()
    }

    pub(crate) fn toggle(&mut self, mark: Mark, range: std::ops::Range<usize>) {
        if range.is_empty() {
            return;
        }
        let on = !self.has(&mark, range.clone());
        let cut = TextRange::from(range.clone());
        let mut kept = Vec::new();
        for each in std::mem::take(&mut self.marks) {
            if !same_kind(&each.mark, &mark) {
                kept.push(each);
                continue;
            }
            if each.range.start < cut.start {
                kept.push(TextMark {
                    range: TextRange {
                        start: each.range.start,
                        end: each.range.end.min(cut.start),
                    },
                    mark: each.mark.clone(),
                });
            }
            if each.range.end > cut.end {
                kept.push(TextMark {
                    range: TextRange {
                        start: each.range.start.max(cut.end),
                        end: each.range.end,
                    },
                    mark: each.mark.clone(),
                });
            }
        }
        if on {
            kept.push(TextMark { range: cut, mark });
        }
        self.marks = kept;
        let tidied = std::mem::take(self).tidy();
        *self = tidied;
        self.join_touching();
    }

    pub(crate) fn link_over(
        &self,
        range: &std::ops::Range<usize>,
    ) -> Option<(std::ops::Range<usize>, String)> {
        let holds = |link: &std::ops::Range<usize>| match range.is_empty() {
            true => (link.start < range.start) & (range.start < link.end),
            false => (link.start <= range.start) & (range.end <= link.end),
        };
        self.links().into_iter().find(|(link, _)| holds(link))
    }

    /// Each link in the words and where it leads, in their order: a marked one, or one that only
    /// stands written.
    pub(crate) fn links(&self) -> Vec<(std::ops::Range<usize>, String)> {
        let marked = self.marks.iter().filter_map(|kept| match &kept.mark {
            Mark::Link(leads) => Some((kept.range.range(), leads.clone())),
            _ => None,
        });
        let mut links: Vec<_> = marked.collect();
        let written = (pages_contract::markdown::bare_links(&self.text).into_iter())
            .filter(|bare| {
                (links.iter()).all(|(link, _)| (link.end <= bare.start) | (bare.end <= link.start))
            })
            .map(|bare| (bare.clone(), address(&self.text[bare])));
        let written: Vec<_> = written.collect();
        links.extend(written);
        links.sort_by_key(|(link, _)| link.start);
        links
    }

    /// The words with what a find matched in them, where no field draws that over them.
    pub(crate) fn with_found(&self, found: Vec<(TextRange, bool)>) -> Inline {
        let found = found.into_iter().map(|(range, current)| TextMark {
            range,
            mark: Mark::Found { current },
        });
        let mut with = self.clone();
        with.marks.extend(found);
        with
    }

    pub(crate) fn is_marked_to(&self, leads: &str) -> bool {
        (self.marks.iter()).any(|kept| matches!(&kept.mark, Mark::Link(to) if to == leads))
    }

    pub(crate) fn link(&mut self, range: std::ops::Range<usize>, leads: Option<String>) {
        let any = Mark::Link(String::new());
        if self.has(&any, range.clone()) {
            self.toggle(any, range.clone());
        }
        if let Some(leads) = leads {
            self.toggle(Mark::Link(leads), range);
        }
    }

    pub(crate) fn looks(&self, theme: &Theme) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
        let ends = (self.marks.iter()).flat_map(|mark| [mark.range.start, mark.range.end]);
        let mut cuts: Vec<usize> = ends.map(|at| at as usize).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let between = cuts.windows(2).map(|pair| pair[0]..pair[1]);
        let looked = between.map(|part| {
            let over = self.marks.iter().filter(|mark| {
                (mark.range.start as usize) <= part.start && part.end <= mark.range.end as usize
            });
            let look = over.fold(HighlightStyle::default(), |look, mark| {
                look.highlight(look_of(&mark.mark, theme))
            });
            (part, look)
        });
        looked
            .filter(|(_, look)| *look != HighlightStyle::default())
            .collect()
    }

    pub(crate) fn code(&self) -> impl Iterator<Item = TextMark> {
        let code = self.marks.iter().filter(|mark| mark.mark == Mark::Code);
        code.cloned()
    }
}

fn look_of(mark: &Mark, theme: &Theme) -> HighlightStyle {
    let line = px(1.);
    match mark {
        Mark::Strong => HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        },
        Mark::Emphasis => HighlightStyle {
            font_style: Some(FontStyle::Italic),
            ..Default::default()
        },
        Mark::Strikethrough => HighlightStyle {
            strikethrough: Some(StrikethroughStyle {
                thickness: line,
                color: None,
            }),
            ..Default::default()
        },
        Mark::Link(_) => HighlightStyle {
            color: Some(theme.link),
            underline: Some(UnderlineStyle {
                thickness: line,
                color: Some(theme.link.opacity(0.5)),
                wavy: false,
            }),
            ..Default::default()
        },
        Mark::Found { current } => HighlightStyle {
            background_color: Some(theme.warning.opacity(if *current { 0.4 } else { 0.18 })),
            ..Default::default()
        },
        Mark::Code | Mark::CodeBlock { .. } | Mark::Comment { .. } => HighlightStyle::default(),
    }
}

fn same_kind(a: &Mark, b: &Mark) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

fn rank(mark: &Mark) -> u8 {
    match mark {
        Mark::Link(_) => 0,
        Mark::Strong => 1,
        Mark::Emphasis => 2,
        Mark::Strikethrough => 3,
        Mark::Code => 4,
        Mark::Comment { .. } => 5,
        Mark::Found { .. } => 6,
        Mark::CodeBlock { .. } => 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_link_is_marked_once_it_came_whole_or_the_caret_left_it() {
        let mut typing = Inline::plain("see https://x.y/a");
        assert!(!typing.link_bare(16..17, Some(16), Some(17)));
        assert!(typing.marks.is_empty());
        let mut pasted = Inline::plain("see https://x.y/a");
        assert!(pasted.link_bare(4..17, Some(4), Some(17)));
        let link = Mark::Link("https://x.y/a".into());
        assert_eq!(
            pasted.marks,
            [TextMark {
                range: (4..17).into(),
                mark: link.clone()
            }]
        );
        let mut passed = Inline::plain("see https://x.y/a ");
        assert!(passed.link_bare(17..18, Some(17), Some(18)));
        assert!(!passed.link_bare(17..18, Some(17), Some(18)));
        assert_eq!(passed.marks.len(), 1);
        let mut left = Inline::plain("see https://x.y/a");
        assert!(left.link_bare(0..0, Some(17), None));
        let mut elsewhere = Inline::plain("see https://exa and more");
        assert!(!elsewhere.link_bare(0..0, Some(23), Some(0)));
        assert!(!elsewhere.link_bare(0..0, None, None));
    }

    #[test]
    fn a_link_is_still_typed_until_its_word_ends() {
        for typed in ["mina@mail.co", "mina@mail.co.", "mina@mail.co로"] {
            let mut typing = Inline::plain(typed);
            assert!(typing.typing_in(typed.len()), "{typed}");
            assert!(
                !typing.link_bare(0..0, Some(12), Some(typed.len())),
                "{typed}"
            );
            let mut ended = Inline::plain(format!("{typed} "));
            let past = Some(typed.len() + 1);
            assert!(ended.link_bare(0..0, Some(typed.len()), past), "{typed}");
        }
    }

    fn marked(text: &str, marks: &[(usize, usize, Mark)]) -> Inline {
        Inline {
            text: text.into(),
            marks: marks
                .iter()
                .map(|(start, end, mark)| TextMark {
                    range: TextRange::from(*start..*end),
                    mark: mark.clone(),
                })
                .collect(),
            tokens: Vec::new(),
        }
        .tidy()
    }

    #[test]
    fn toggling_a_mark_adds_it_or_cuts_it_out_where_it_was() {
        let mut words = Inline::plain("one two three");
        words.toggle(Mark::Strong, 4..7);
        assert_eq!(words, marked("one two three", &[(4, 7, Mark::Strong)]));
        words.toggle(Mark::Strong, 0..13);
        assert_eq!(words, marked("one two three", &[(0, 13, Mark::Strong)]));
        words.toggle(Mark::Strong, 4..7);
        assert_eq!(
            words,
            marked(
                "one two three",
                &[(0, 4, Mark::Strong), (7, 13, Mark::Strong)]
            )
        );
    }

    #[test]
    fn a_link_is_changed_whole_and_taken_off_whole() {
        let link = |leads: &str| Mark::Link(leads.to_owned());
        let mut inline = marked("see the plan now", &[(4, 12, link("https://a"))]);
        let caret = |at: usize| at..at;
        assert_eq!(inline.link_over(&caret(4)), None);
        assert_eq!(inline.link_over(&(2..12)), None);
        let (whole, leads) = inline.link_over(&caret(6)).expect("the caret is in it");
        assert_eq!((whole.clone(), leads.as_str()), (4..12, "https://a"));
        assert_eq!(inline.link_over(&(8..12)), Some((whole.clone(), leads)));
        let written = Inline::plain("see https://x.y/a, then");
        let bare = Some((4..17, "https://x.y/a".to_owned()));
        assert_eq!(written.link_over(&caret(9)), bare);
        assert_eq!(written.link_over(&caret(20)), None);
        assert!(!written.is_marked_to("https://x.y/a"));
        inline.link(whole.clone(), Some("https://b".to_owned()));
        assert_eq!(
            inline.marks,
            marked("see the plan now", &[(4, 12, link("https://b"))]).marks
        );
        inline.link(2..12, Some("https://c".to_owned()));
        assert_eq!(
            inline.marks,
            marked("see the plan now", &[(2, 12, link("https://c"))]).marks
        );
        inline.link(2..12, None);
        assert!(inline.marks.is_empty());
    }

    #[test]
    fn a_slice_and_an_append_keep_the_marks_on_their_words() {
        let words = marked("one two", &[(2, 5, Mark::Strong)]);
        let (head, tail) = (words.slice(0..4), words.slice(4..7));
        assert_eq!(head, marked("one ", &[(2, 4, Mark::Strong)]));
        assert_eq!(tail, marked("two", &[(0, 1, Mark::Strong)]));
        let mut joined = head;
        joined.append(&tail);
        assert_eq!(joined, words);
    }

    #[test]
    fn a_link_marked_and_one_only_written_are_each_told_once_in_their_order() {
        let text = "at https://b.c or here or https://x.y/a";
        let here = text.find("here").expect("the words hold it");
        let last = text.rfind("https").expect("the words hold it");
        let marks = [
            (here, here + 4, Mark::Link("https://z.z".into())),
            (last, text.len(), Mark::Link("https://x.y/a".into())),
        ];
        let links = marked(text, &marks).links();
        let told: Vec<_> = links
            .iter()
            .map(|(range, leads)| (range.start, leads.as_str()))
            .collect();
        let each = [
            (3, "https://b.c"),
            (here, "https://z.z"),
            (last, "https://x.y/a"),
        ];
        assert_eq!(told, each);
        assert!(Inline::plain("no link").links().is_empty());
    }

    #[test]
    fn what_a_find_matched_is_washed_where_no_field_draws_it_and_the_current_one_more() {
        let theme = Theme::light();
        let words = Inline::plain("one two one");
        let found = vec![
            (TextRange::from(0..3), true),
            (TextRange::from(8..11), false),
        ];
        let washed = words.with_found(found).looks(&theme);
        let washed: Vec<_> = washed
            .into_iter()
            .map(|(range, look)| (range, look.background_color))
            .collect();
        let wash = |deep| Some(theme.warning.opacity(deep));
        assert_eq!(washed, [(0..3, wash(0.4)), (8..11, wash(0.18))]);
    }

    #[test]
    fn words_under_two_marks_take_the_look_of_both_and_code_is_told_apart_from_looks() {
        let theme = Theme::light();
        let words = marked(
            "one two three four",
            &[
                (0, 7, Mark::Strong),
                (4, 13, Mark::Emphasis),
                (14, 18, Mark::Code),
            ],
        );
        let looks = words.looks(&theme).into_iter();
        let looks: Vec<_> = looks
            .map(|(range, look)| (range, look.font_weight, look.font_style))
            .collect();
        let (bold, italic) = (Some(FontWeight::BOLD), Some(FontStyle::Italic));
        assert_eq!(
            looks,
            [
                (0..4, bold, None),
                (4..7, bold, italic),
                (7..13, None, italic)
            ]
        );
        let code = words.code().map(|mark| (mark.range.start, mark.range.end));
        assert_eq!(code.collect::<Vec<_>>(), [(14, 18)]);
        assert!(Inline::plain("one two").looks(&theme).is_empty());
    }
}
