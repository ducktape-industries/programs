//! A text as it is drawn where it takes the place of another: what goes and what comes, word by word. A word
//! that stands once in each text is held to be the same one, and between two of those the same is asked again,
//! so what both have in common stays as it is and no word is held against every other.
use std::collections::HashMap;
use std::ops::Range;

use confirming_trait::Run;
use view::design::{Inked, Inking};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Word<'a> {
    text: &'a str,
    is_example: bool,
}

impl Word<'_> {
    fn plain(&self) -> Inking {
        match self.is_example {
            true => Inking::Example,
            false => Inking::Said,
        }
    }

    fn is_space(&self) -> bool {
        self.text.trim().is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Letter {
    OfAWord,
    Space,
    Alone,
}

fn letter(letter: char) -> Letter {
    match letter {
        '\n' => Letter::Alone,
        letter if letter.is_alphanumeric() => Letter::OfAWord,
        letter if letter.is_whitespace() => Letter::Space,
        _ => Letter::Alone,
    }
}

/// Letters and digits in a row are a word, and so are spaces; any other sign is one by itself.
fn split(text: &str) -> Vec<&str> {
    let (mut words, mut from, mut before) = (Vec::new(), 0, Letter::Alone);
    for (at, sign) in text.char_indices() {
        let now = letter(sign);
        let goes_on = (now == before) & (now != Letter::Alone);
        if !goes_on & (at > from) {
            words.push(&text[from..at]);
            from = at;
        }
        before = now;
    }
    words.push(&text[from..]);
    words.retain(|word| !word.is_empty());
    words
}

/// The words of a text. An example is one word whatever it holds.
fn words(runs: &[Run]) -> Vec<Word<'_>> {
    let each = runs.iter().flat_map(|run| {
        let texts = match run.is_example {
            true => vec![run.text.as_str()],
            false => split(&run.text),
        };
        texts.into_iter().map(|text| Word {
            text,
            is_example: run.is_example,
        })
    });
    each.collect()
}

/// Of places in the first text, in the order of the second, the longest row that is in order in both.
fn in_order(places: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ends: Vec<usize> = Vec::new();
    let mut follows: Vec<Option<usize>> = Vec::with_capacity(places.len());
    for (at, (place, _)) in places.iter().enumerate() {
        let row = ends.partition_point(|end| places[*end].0 < *place);
        follows.push(row.checked_sub(1).map(|before| ends[before]));
        match ends.get_mut(row) {
            Some(end) => *end = at,
            None => ends.push(at),
        }
    }
    let mut row: Vec<_> = std::iter::successors(ends.last().copied(), |at| follows[*at])
        .map(|at| places[at])
        .collect();
    row.reverse();
    row
}

/// The words that stand once in each stretch, by their places.
fn once_in_each(
    before: &[Word<'_>],
    was: &Range<usize>,
    after: &[Word<'_>],
    is: &Range<usize>,
) -> Vec<(usize, usize)> {
    let mut found: HashMap<Word<'_>, (Vec<usize>, usize)> = HashMap::new();
    for at in was.clone() {
        found.entry(before[at]).or_default().0.push(at);
    }
    for at in is.clone() {
        if let Some((_, times)) = found.get_mut(&after[at]) {
            *times += 1;
        }
    }
    let once = is.clone().filter_map(|at| {
        let word = after[at];
        let (places, times) = found.get(&word)?;
        let is_one = !word.is_space() & (places.len() == 1) & (*times == 1);
        is_one.then(|| (places[0], at))
    });
    in_order(&once.collect::<Vec<_>>())
}

fn alike<'a>(
    one: impl Iterator<Item = &'a Word<'a>>,
    other: impl Iterator<Item = &'a Word<'a>>,
) -> usize {
    one.zip(other)
        .take_while(|(one, other)| one == other)
        .count()
}

/// The words both texts have, by their places, in order.
fn in_both(before: &[Word<'_>], after: &[Word<'_>]) -> Vec<(usize, usize)> {
    let mut both = Vec::new();
    let mut between = vec![(0..before.len(), 0..after.len())];
    while let Some((mut was, mut is)) = between.pop() {
        let begins = alike(before[was.clone()].iter(), after[is.clone()].iter());
        both.extend((0..begins).map(|at| (was.start + at, is.start + at)));
        was.start += begins;
        is.start += begins;
        let once = once_in_each(before, &was, after, &is);
        if once.is_empty() {
            let ends = alike(
                before[was.clone()].iter().rev(),
                after[is.clone()].iter().rev(),
            );
            both.extend((1..=ends).map(|at| (was.end - at, is.end - at)));
            continue;
        }
        for (one, other) in once {
            both.push((one, other));
            between.push((was.start..one, is.start..other));
            was.start = one + 1;
            is.start = other + 1;
        }
        between.push((was, is));
    }
    both.sort_unstable();
    both
}

fn joined<'a>(each: impl IntoIterator<Item = (&'a str, Inking)>) -> Vec<Inked> {
    let mut joined: Vec<Inked> = Vec::new();
    for (text, inking) in each {
        match joined.last_mut().filter(|last| last.inking == inking) {
            Some(last) => last.text.push_str(text),
            None => joined.push(Inked {
                text: text.to_owned(),
                inking,
            }),
        }
    }
    joined
}

/// `after` as it reads, and where it takes the place of `before` with what goes just ahead of what comes.
pub(crate) fn inked(before: Option<&[Run]>, after: &[Run]) -> Vec<Inked> {
    let after = words(after);
    let Some(before) = before else {
        return joined(after.iter().map(|word| (word.text, word.plain())));
    };
    let before = words(before);
    let (mut each, mut was, mut is) = (Vec::new(), 0, 0);
    let ends = (before.len(), after.len());
    for (one, other) in in_both(&before, &after).into_iter().chain([ends]) {
        let (gone, new) = (&before[was..one], &after[is..other]);
        each.extend(gone.iter().map(|word| (word.text, Inking::Gone)));
        let run_together = match (gone.last(), new.first()) {
            (Some(last), Some(first)) => !last.is_space() & !first.is_space(),
            _ => false,
        };
        each.extend(run_together.then_some((" ", Inking::Gone)));
        each.extend(new.iter().map(|word| (word.text, Inking::New)));
        each.extend(after.get(other).map(|word| (word.text, word.plain())));
        (was, is) = (one + 1, other + 1);
    }
    joined(each)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Vec<Run> {
        vec![Run::said(text)]
    }

    /// What goes stands in [-..-], what comes in [+..+] and an example in [..].
    fn drawn(before: &[Run], after: &[Run]) -> String {
        let each = inked(Some(before), after);
        let each = each.iter().map(|part| match part.inking {
            Inking::Said => part.text.clone(),
            Inking::Example => format!("[{}]", part.text),
            Inking::Gone => format!("[-{}-]", part.text),
            Inking::New => format!("[+{}+]", part.text),
        });
        each.collect()
    }

    #[test]
    fn one_word_changed_leaves_the_rest_as_it_was() {
        let before = said("We keep it for 15 minutes.\n\nMaru Kitchen");
        let after =
            said("We keep it for 10 minutes. We write again the day before.\n\nMaru Kitchen");
        assert_eq!(
            drawn(&before, &after),
            "We keep it for [-15 -][+10+] minutes.[+ We write again the day before.+]\n\nMaru Kitchen"
        );
        assert_eq!(
            drawn(&before, &before),
            "We keep it for 15 minutes.\n\nMaru Kitchen"
        );
    }

    #[test]
    fn words_that_change_together_are_drawn_together() {
        assert_eq!(
            drawn(
                &said("To cancel, answer this email."),
                &said("To cancel, write to us.")
            ),
            "To cancel, [-answer this email -][+write to us+]."
        );
    }

    #[test]
    fn an_example_is_one_word_and_no_word_of_the_text() {
        let before = [
            Run::said("Hello "),
            Run::example("Mina Park"),
            Run::said(","),
        ];
        let after = [
            Run::said("Dear "),
            Run::example("Mina Park"),
            Run::said(","),
        ];
        assert_eq!(drawn(&before, &after), "[-Hello -][+Dear+] [Mina Park],");
        let written_out = said("Hello Mina Park,");
        assert_eq!(
            drawn(&before, &written_out),
            "Hello [-Mina Park -][+Mina Park+],"
        );
    }

    #[test]
    fn what_moved_goes_in_one_place_and_comes_in_the_other() {
        let drawn = drawn(&said("one two three four"), &said("three four one two"));
        let kept = drawn.replace("[-", "").replace("[+", "");
        assert!(kept.contains("three four"), "{drawn}");
        assert!(drawn.contains("[-") & drawn.contains("[+"), "{drawn}");
    }

    #[test]
    fn two_long_texts_with_nothing_alike_are_told_apart_at_once() {
        let (a, b) = ("a ".repeat(40_000), "b ".repeat(40_000));
        let drawn = inked(Some(&said(&a)), &said(&b));
        let of = |inking: Inking| drawn.iter().filter(|part| part.inking == inking).count();
        assert_eq!((of(Inking::Gone), of(Inking::New)), (1, 1));
    }
}
