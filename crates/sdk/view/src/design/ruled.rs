//! What stands among words as a printed page sets a figure: as wide as the words, between two rules,
//! with nothing round it. A table's columns share that width by their longest words. And the least a
//! column of any table takes, past which the table slides sideways.
use super::*;

/// The least and the most a column counts for, in letters: one of short words keeps room to be read,
/// and one of long sentences leaves some to the others.
const COUNTS: (usize, usize) = (6, 40);

/// The least a column of long words takes of its table, what stands between it and the next
/// included: some six letters of Hangul a line, in the size of its words.
const LEAST: f32 = 7.;

/// How narrow and how wide a counted letter is drawn, in the size of its words.
const LETTER: (f32, f32) = (0.5, 0.6);

/// Two rules, one over and one under what is put between them.
pub fn ruled(theme: &Theme) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .border_t_1()
        .border_b_1()
        .border_color(theme.border)
}

/// What each column takes of a table's width: as much as its longest words, a syllable of Hangul or
/// a Han character counted as two letters.
pub fn column_shares<'a, R>(rows: impl IntoIterator<Item = R>) -> Vec<f32>
where
    R: IntoIterator<Item = &'a str>,
{
    let counted = |letters: usize| letters.clamp(COUNTS.0, COUNTS.1) as f32;
    longest(rows).into_iter().map(counted).collect()
}

fn longest<'a, R>(rows: impl IntoIterator<Item = R>) -> Vec<usize>
where
    R: IntoIterator<Item = &'a str>,
{
    let mut longest: Vec<usize> = Vec::new();
    for row in rows {
        for (at, said) in row.into_iter().enumerate() {
            let letters = letters(said);
            match longest.get_mut(at) {
                Some(most) => *most = letters.max(*most),
                None => longest.push(letters),
            }
        }
    }
    longest
}

fn letters(said: &str) -> usize {
    let wide = |letter: char| matches!(letter, '\u{1100}'..='\u{115F}' | '\u{2E80}'..='\u{D7A3}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}');
    said.chars()
        .map(|letter| 1 + usize::from(wide(letter)))
        .sum()
}

pub fn at_most_wide(said: &str) -> f32 {
    LETTER.1 * letters(said) as f32
}

/// The least a table's column takes, its insets included, where nobody sized it: a table with more
/// columns than fit at this slides sideways.
pub fn least_column(words: Type) -> Rems {
    Rems(LEAST * words.size.0)
}

/// The least room left for a column's words, as long as `as_said`, with `beside` between it and the
/// next: a column of short words needs no more than they take.
fn least_words(as_said: f32, words: Type, beside: Rems) -> Rems {
    Rems(as_said.min(least_column(words).0 - beside.0))
}

/// The least a grid of `rows` is drawn at, each column as wide as its words where they fit, with
/// `insets` round them. It is never more than all the words take, so the grid leaves nothing empty.
pub fn least_table<'a, R>(rows: impl IntoIterator<Item = R>, words: Type, insets: Rems) -> Rems
where
    R: IntoIterator<Item = &'a str>,
{
    let column = |letters: usize| {
        let as_said = LETTER.0 * letters as f32 * words.size.0;
        least_words(as_said, words, insets).0 + insets.0
    };
    Rems(longest(rows).into_iter().map(column).sum())
}

/// A table that scrolls sideways where it is drawn at its least, wider than its room. Under a
/// pointer the bar stands in the gap below it, over none of its words.
pub fn scrolled_table(table: Stateful<Div>, ladder: &Ladder) -> Stateful<Div> {
    table
        .overflow_x_scroll()
        .when(!ladder.touch, |table| table.pb(space::SM).mb(-space::SM))
}

/// A table, its first row the names of its columns, each cell what is heard of it and what is drawn.
/// Its columns share its width, and where that leaves one less than its least it scrolls sideways.
pub fn shared_columns(
    id: &str,
    shares: &[f32],
    rows: Vec<Vec<(String, AnyElement)>>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let count = rows.len();
    let least = |share: f32| {
        let as_said = LETTER.1 * share * ladder.secondary.size.0;
        least_words(as_said, ladder.secondary, space::MD)
    };
    let heads: Vec<String> = (rows.first().into_iter().flatten())
        .map(|(said, _)| said.clone())
        .collect();
    let rows = rows.into_iter().enumerate().map(|(at, cells)| {
        let cells = cells
            .into_iter()
            .map(Some)
            .chain(std::iter::repeat_with(|| None));
        let cells = cells
            .zip(shares)
            .enumerate()
            .map(|(column, (cell, share))| {
                let (said, drawn) = cell.unzip();
                let head = heads.get(column).map_or("", String::as_str);
                let place = div().id(format!("{id}-{at}-{column}-cell"));
                let cell = table_cell(place, (at, column), head, &said.unwrap_or_default());
                blocks::grown(cell.children(drawn), *share).min_w(least(*share))
            });
        let row = div().flex().gap(space::MD).py(space::SM).children(cells);
        match at {
            0 => row.text_type(ladder.secondary).text_color(theme.muted),
            _ => row
                .border_t_1()
                .border_color(theme.border)
                .text_type(ladder.secondary),
        }
    });
    let gaps = space::MD.0 * shares.len().saturating_sub(1) as f32;
    let words: f32 = shares.iter().map(|share| least(*share).0).sum();
    let drawn = div()
        .flex_1()
        .min_w(Rems(words + gaps))
        .children(rows.collect::<Vec<_>>());
    table(div().id(id.to_owned()), count, shares.len())
        .flex()
        .overflow_x_scroll()
        .child(drawn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_columns_share_is_its_longest_words_and_neither_none_nor_all_of_the_width() {
        let said = [
            ["", "전", "후"],
            ["입력이 화면에 나오기까지, 보통", "25.7ms", "9.0ms"],
        ];
        assert_eq!(column_shares(said), [30., 6., 6.]);
        let long = "a sentence that would leave the other columns no room at all";
        assert_eq!(column_shares([["#", long]]), [6., 40.]);
        assert_eq!(
            column_shares([vec!["one"], vec!["one", "eleven more"]]),
            [6., 11.]
        );
    }

    #[test]
    fn a_column_takes_what_its_short_words_do_and_a_long_one_some_six_letters_a_line() {
        let words = Type {
            size: rem(10.),
            line: None,
        };
        let (beside, whole) = (rem(8.), least_column(words).0);
        let taken = |row: &[&str]| least_table([row.iter().copied()], words, beside).0;
        let is = |taken: f32, wanted: f32| (taken - wanted).abs() < 1e-4;
        let long = "One vault device is the authority on every key.";
        assert!(is(whole, rem(70.).0));
        assert!(is(taken(&["#"]), rem(5. + 8.).0));
        assert!(is(taken(&[long]), whole));
        assert!(is(taken(&["#", long, long]), rem(13. + 140.).0));
        assert!(is(taken(&[]), 0.));
    }
}
