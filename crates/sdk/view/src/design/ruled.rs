//! What stands among words as a printed page sets a figure: as wide as the words, between two rules,
//! with nothing round it. A table's columns share that width by their longest words.
use super::*;

/// The least and the most a column counts for, in letters: one of short words keeps room to be read,
/// and one of long sentences leaves some to the others.
const COUNTS: (usize, usize) = (6, 40);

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
    let counted = |letters: usize| letters.clamp(COUNTS.0, COUNTS.1) as f32;
    longest.into_iter().map(counted).collect()
}

fn letters(said: &str) -> usize {
    let wide = |letter: char| matches!(letter, '\u{1100}'..='\u{115F}' | '\u{2E80}'..='\u{D7A3}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}');
    said.chars()
        .map(|letter| 1 + usize::from(wide(letter)))
        .sum()
}

/// A table, its first row the names of its columns, each cell what is heard of it and what is drawn.
/// Its columns share its width, and past as many as fit at [`widths::NUMBER`] each it scrolls
/// sideways.
pub fn shared_columns(
    id: &str,
    shares: &[f32],
    rows: Vec<Vec<(String, AnyElement)>>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let count = rows.len();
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
                blocks::grown(cell.children(drawn), *share)
            });
        let row = div().flex().gap(space::MD).py(space::SM).children(cells);
        match at {
            0 => row.text_type(ladder.caption).text_color(theme.muted),
            _ => row
                .border_t_1()
                .border_color(theme.border)
                .text_type(ladder.secondary),
        }
    });
    let drawn = div()
        .flex_1()
        .min_w(widths::NUMBER * shares.len() as f32)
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
}
