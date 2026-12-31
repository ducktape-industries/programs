//! The rows as cards in columns side by side: one for each thing they say in the column they are put
//! together by, and one for each choice of it that no row has yet, so that a card can be put there.
use std::collections::BTreeMap;
use std::ops::Range;

use tables_contract::pick::group_said;
use tables_contract::sheet::{self, Rulebook, Sheet};
use tables_contract::{Cell, Column, Every, Kind};
use view::prelude::*;

use crate::arranged::Arranged;

/// One column of a board.
pub(crate) struct Stack {
    pub(crate) is: Cell,
    pub(crate) said: String,
    /// Where its rows stand among all that are found.
    pub(crate) of: Range<usize>,
    /// What the cell of a card says that is put down here, where one can be.
    pub(crate) to: Option<String>,
    /// The card the arrows are on.
    pub(crate) lit: usize,
    pub(crate) scroll: UniformListScrollHandle,
}

/// Whether a cell can be given what a column of the board says: a month is no day to write, and a cell
/// that calculates takes nothing.
pub(crate) fn takes_cards(column: &Column, every: Option<Every>) -> bool {
    match column.kind {
        Kind::Calculates { .. } => false,
        Kind::Date { .. } => matches!(every, None | Some(Every::Day)),
        _ => true,
    }
}

fn offered(rulebook: &Rulebook, column: &Column) -> Vec<Cell> {
    if let Some(made) = column.made() {
        let offers = made.offers.iter();
        return offers
            .map(|offer| rulebook.read(column, &offer.value, None))
            .collect();
    }
    match column.kind {
        Kind::Choice => {
            let choices = column.choices.iter().filter(|choice| !choice.removed);
            choices.map(|choice| Cell::Choice(choice.choice)).collect()
        }
        Kind::YesNo => vec![Cell::Yes(true), Cell::Yes(false)],
        _ => Vec::new(),
    }
}

/// The columns of a board, each scrolled as the one was that `stood` there for the same thing.
pub(crate) fn stacks(
    rulebook: &Rulebook,
    (column, every): (&Column, Option<Every>),
    is_written: bool,
    arranged: &Arranged,
    stood: Vec<Stack>,
) -> Vec<Stack> {
    let takes = is_written & takes_cards(column, every);
    let stack = |is: Cell, of: Range<usize>| {
        let is_odd = rulebook.is_unread(column, &is);
        Stack {
            said: group_said(column, every, &is),
            to: (takes & !is_odd).then(|| sheet::text(column, &is)),
            is,
            of,
            lit: 0,
            scroll: UniformListScrollHandle::new(),
        }
    };
    let heads = arranged.heads.iter();
    let mut stacks: Vec<Stack> = heads
        .map(|head| stack(head.is.clone(), head.of.clone()))
        .collect();
    for is in offered(rulebook, column) {
        let has_rows = stacks.iter().any(|stack| stack.is == is);
        if !has_rows {
            stacks.push(stack(is, 0..0));
        }
    }
    let sheet = Sheet::of([column], 0);
    stacks.sort_by(|left, right| sheet.groups_order(column.column, &left.is, &right.is));
    let stood = stood.into_iter().map(|was| (was.said.clone(), was));
    let mut stood: BTreeMap<String, Stack> = stood.collect();
    for stack in &mut stacks {
        let was = stood.remove(&stack.said);
        if let Some(was) = was.filter(|was| was.is == stack.is) {
            stack.lit = was.lit.min(stack.of.len().saturating_sub(1));
            stack.scroll = was.scroll;
        }
    }
    stacks
}
