//! Three-way merge of a page's blocks: what this editor holds, the file as it was opened, and the
//! file as it is now. A run of blocks only one side changed takes that side's; a run both sides
//! changed differently is a conflict the writer settles.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    /// Our block at this index, kept as it is.
    Ours(usize),
    /// Their block at this index, taken.
    Theirs(usize),
    /// Blocks both sides changed, each its own way.
    Conflict {
        ours: Vec<usize>,
        theirs: Vec<usize>,
    },
}

pub(crate) fn merge(base: &[String], ours: &[String], theirs: &[String]) -> Vec<Piece> {
    let to_ours = matches(base, ours);
    let to_theirs = matches(base, theirs);
    let mut pieces = Vec::new();
    let (mut at_base, mut at_ours, mut at_theirs) = (0, 0, 0);
    loop {
        let anchor = (at_base..base.len()).find_map(|index| {
            let mine = to_ours[index].filter(|found| *found >= at_ours)?;
            let theirs = to_theirs[index].filter(|found| *found >= at_theirs)?;
            Some((index, mine, theirs))
        });
        let (end_base, end_ours, end_theirs) =
            anchor.unwrap_or((base.len(), ours.len(), theirs.len()));
        settle(
            &base[at_base..end_base],
            (at_ours..end_ours, ours),
            (at_theirs..end_theirs, theirs),
            &mut pieces,
        );
        let Some((_, mine, _)) = anchor else {
            break;
        };
        pieces.push(Piece::Ours(mine));
        at_base = end_base + 1;
        at_ours = end_ours + 1;
        at_theirs = end_theirs + 1;
    }
    pieces
}

type Run<'a> = (std::ops::Range<usize>, &'a [String]);

fn settle(base: &[String], (mine, ours): Run, (yours, theirs): Run, pieces: &mut Vec<Piece>) {
    let ours_run = &ours[mine.clone()];
    let theirs_run = &theirs[yours.clone()];
    let ours_unchanged = ours_run == base;
    let theirs_unchanged = theirs_run == base;
    let same_change = ours_run == theirs_run;
    let side_by_side = (ours_run.len() == base.len()) & (theirs_run.len() == base.len());
    if side_by_side & !ours_unchanged & !theirs_unchanged & !same_change & (base.len() > 1) {
        for (at, (mine, yours)) in mine.zip(yours).enumerate() {
            settle(
                &base[at..at + 1],
                (mine..mine + 1, ours),
                (yours..yours + 1, theirs),
                pieces,
            );
        }
        return;
    }
    match (ours_unchanged, theirs_unchanged | same_change) {
        (true, _) => pieces.extend(yours.map(Piece::Theirs)),
        (false, true) => pieces.extend(mine.map(Piece::Ours)),
        (false, false) => pieces.push(Piece::Conflict {
            ours: mine.collect(),
            theirs: yours.collect(),
        }),
    }
}

fn matches(base: &[String], other: &[String]) -> Vec<Option<usize>> {
    let (rows, columns) = (base.len(), other.len());
    let mut longest = vec![vec![0u32; columns + 1]; rows + 1];
    for row in (0..rows).rev() {
        for column in (0..columns).rev() {
            longest[row][column] = match base[row] == other[column] {
                true => longest[row + 1][column + 1] + 1,
                false => longest[row + 1][column].max(longest[row][column + 1]),
            };
        }
    }
    let mut found = vec![None; rows];
    let (mut row, mut column) = (0, 0);
    while (row < rows) & (column < columns) {
        if base[row] == other[column] {
            found[row] = Some(column);
            row += 1;
            column += 1;
        } else if longest[row + 1][column] >= longest[row][column + 1] {
            row += 1;
        } else {
            column += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(words: &str) -> Vec<String> {
        words
            .split(' ')
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn merged(base: &str, ours: &str, theirs: &str) -> Vec<Piece> {
        merge(&blocks(base), &blocks(ours), &blocks(theirs))
    }

    #[test]
    fn a_block_only_they_changed_takes_their_words_and_ours_stay_ours() {
        use Piece::*;
        assert_eq!(
            merged("a b c", "a B c", "a b C"),
            vec![Ours(0), Ours(1), Theirs(2)]
        );
        assert_eq!(
            merged("a b c", "a b c", "a x c d"),
            vec![Ours(0), Theirs(1), Ours(2), Theirs(3)]
        );
        assert_eq!(merged("a b c", "a c", "a b c"), vec![Ours(0), Ours(1)]);
        assert_eq!(merged("a b c", "a b c", "b c"), vec![Ours(1), Ours(2)]);
    }

    #[test]
    fn a_block_both_changed_differently_is_a_conflict_and_the_same_change_is_not() {
        use Piece::*;
        assert_eq!(
            merged("a b c", "a X c", "a Y c"),
            vec![
                Ours(0),
                Conflict {
                    ours: vec![1],
                    theirs: vec![1]
                },
                Ours(2)
            ]
        );
        assert_eq!(
            merged("a b c", "a X c", "a X c"),
            vec![Ours(0), Ours(1), Ours(2)]
        );
    }
}
