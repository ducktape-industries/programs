//! The rows as cards in columns side by side, of which those in sight are drawn. A press opens a card, and
//! carried to another column it says what that one does.
use std::ops::Range;

use tables_contract::Cell;
use tables_contract::sheet::Sheet;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::told::told;
use super::{Look, carried, fresh, grid, here};
use crate::Tables;
use crate::board::Stack;
use crate::fresh::Lit;

/// A column and what is between it and the next.
const STACK_W: f64 = 260.;
/// How many columns are drawn before it is heard how many there is room for.
const FIRST: usize = 8;
const CARD_H: Rems = design::rem(60.);
/// A card and what is between it and the next.
const EACH_H: Rems = design::rem(68.);

impl Tables {
    /// Draws the columns of a board that are in sight, and one more on each side of them.
    pub(super) fn sees_stacks(&mut self, cx: &mut Context<Self>) {
        let (count, carry) = (self.open.stacks.len(), &self.open.carry);
        let (Some(seen), Some(field), true) = (carry.seen, carry.field, count > 0) else {
            return;
        };
        let each = field.size.width / count as f32;
        let before = |x: Pixels| ((x - field.origin.x) / each).max(0.) as usize;
        let last = before(seen.origin.x + seen.size.width) + 2;
        let first = before(seen.origin.x).saturating_sub(1);
        let in_sight = first.min(count)..last.min(count);
        if in_sight != self.open.in_sight {
            self.open.in_sight = in_sight;
            cx.notify();
        }
    }
}

pub(super) fn board(view: &Tables, look: Look, cx: &Context<Tables>) -> AnyElement {
    if let Some(refused) = grid::refused(view, look, cx) {
        return refused;
    }
    let (over, count) = (view.lands_at(), view.open.stacks.len());
    let drawn = match &view.open.in_sight {
        heard if heard.is_empty() => 0..FIRST,
        heard => heard.clone(),
    };
    let stacks = view.open.stacks.iter().enumerate();
    let stacks = stacks.take(drawn.end).skip(drawn.start);
    let stacks = stacks.map(|(at, one)| stack(view, at, one, over == Some(at), look, cx));
    let stacks: Vec<AnyElement> = stacks.collect();
    let wide = |stacks: usize| design::rem(STACK_W * stacks as f64);
    let left_out = div().flex_none().w(wide(drawn.start.min(count)));
    let all = div().flex().h_full().w(wide(count));
    let all = carried::places(all, cx).child(left_out).children(stacks);
    let across = div()
        .id("table-board")
        .flex_1()
        .min_h_0()
        .py(space::SM)
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .child(all);
    let lifted = |row| {
        let sheet = sheet(view);
        let (card, _) = card(
            view,
            row,
            "table-card-carried".to_owned(),
            &sheet,
            None,
            look,
        );
        card.border_color(look.theme.border_strong)
            .into_any_element()
    };
    carried::over(view, across, lifted, cx)
}

fn sheet(view: &Tables) -> Sheet<'_> {
    Sheet::of(view.open.columns.iter().chain(&view.open.gone), view.today)
}

fn stack(
    view: &Tables,
    at: usize,
    stack: &Stack,
    is_over: bool,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let (ladder, theme) = (*look.ladder, *look.theme);
    let count = stack.of.len();
    let name = grid::head_aloud(view, &stack.is, &stack.said);
    let walked = design::composite(
        SharedString::from(format!("table-stack-{at}")),
        Role::ListBox,
        name.clone(),
    )
    .active(stack.lit, count)
    .track_scroll(&stack.scroll)
    .on_move(cx.processor(move |view: &mut Tables, to: usize, _, cx| {
        if let Some(stack) = view.open.stacks.get_mut(at) {
            stack.lit = to;
        }
        cx.notify();
    }))
    .on_press(
        cx.listener(move |view: &mut Tables, press: &design::Press, _, cx| {
            if let Some(row) = view.open.card(at, press.index) {
                view.opens_row(row, cx);
            }
        }),
    );
    let items = walked.items();
    let cards = cx.processor(move |view: &mut Tables, range: Range<usize>, _, cx| {
        let look = Look {
            ladder: &ladder,
            theme: &theme,
            alone: false,
        };
        let sheet = sheet(view);
        let drawn = range.map(|place| {
            let Some(row) = view.open.card(at, place) else {
                return div().h(EACH_H).into_any_element();
            };
            let id = format!("table-card-{}", view.open.named_by(row));
            let lit = view.open.fresh.row(row, cx);
            let (card, aloud) = card(view, row, id, &sheet, lit, look);
            let card = card
                .aria_label(aloud)
                .aria_selected(view.open.is_beside(row));
            let card = carried::card(view, row, at, card, cx);
            let card = items.item(place, card, Role::ListBoxOption);
            div().w_full().h(EACH_H).child(card).into_any_element()
        });
        drawn.collect::<Vec<AnyElement>>()
    });
    let cards = uniform_list(
        SharedString::from(format!("table-cards-{at}")),
        count,
        cards,
    )
    .track_scroll(&stack.scroll)
    .flex_1()
    .min_h_0();
    let list = design::focus_shown(walked.build(), &theme, |style| style)
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(cards);
    let adds = stack.to.clone().filter(|_| view.may_write()).map(|to| {
        let adds = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            let by = view.open.asks.now.grouped_by();
            let with = by.map(|(column, _)| (column, to.clone()));
            view.adds_a_row(with, cx);
        });
        let plus = design::icon("plus", ladder.icon);
        let id = SharedString::from(format!("table-stack-add-{at}"));
        design::icon_button(id, plus, say!(new_row_in, name), &ladder, &theme, adds)
            .busy(view.sends.is_out())
    });
    let head = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XS)
        .h(ladder.header)
        .px(space::XS)
        .child(grid::head_words(view, &stack.is, &stack.said, look))
        .child(
            div()
                .flex_1()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(design::grouped(count as u64)),
        )
        .children(adds);
    let column = div()
        .size_full()
        .flex()
        .flex_col()
        .px(space::XS)
        .rounded(design::rem(8.))
        .when(is_over, |column| column.bg(theme.accent_soft))
        .child(head)
        .child(list);
    div()
        .flex_none()
        .w(design::rem(STACK_W))
        .h_full()
        .px(space::XS)
        .child(column)
        .into_any_element()
}

/// A card, and what it says as it is read out.
fn card(
    view: &Tables,
    row: u64,
    id: String,
    sheet: &Sheet,
    lit: Option<Lit>,
    look: Look,
) -> (Stateful<Div>, String) {
    let Look { ladder, theme, .. } = look;
    let writer = fresh::writer(view, lit, look);
    let writer = writer.map(|name| name.top(space::XS).right(space::XS));
    let cells = view.open.cells(row);
    let told = told(view, row, &sheet.line(&cells));
    let writing = view.open.writing_in_row(row);
    let aloud = here::aloud(view, &writing, told.aloud());
    let here = here::name(view, &writing, &id).map(|name| name.right_0());
    let by = view.open.asks.now.grouped_by().map(|(column, _)| column);
    let others = view.open.shown().into_iter();
    let others = others.filter(|column| Some(column.column) != by);
    let whose = others.filter_map(|column| match view.open.cell(row, column.column) {
        Cell::Person(account) => Some(account),
        _ => None,
    });
    let whose = whose.into_iter().next();
    let foot = div().flex().items_center().gap(space::SM).w_full();
    let foot = match whose {
        Some(account) => foot
            .child(grid::face(view, account, look))
            .child(div().flex_1()),
        None => foot.child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(told.rest.first().cloned().unwrap_or_default()),
        ),
    };
    let is_open = view.open.is_beside(row);
    let hover = theme.border_strong;
    let card = div()
        .id(SharedString::from(id))
        .w_full()
        .h(CARD_H)
        .flex()
        .flex_col()
        .justify_between()
        .px(space::SM)
        .py(space::SM)
        .rounded(design::rem(6.))
        .border_1()
        .border_color(if is_open { theme.accent } else { theme.border })
        .bg(theme.background)
        .hover(move |style| style.border_color(hover))
        .relative()
        .children(fresh::light(lit, theme))
        .children(here::edge(view, &writing).map(|edge| edge.rounded(design::rem(5.))))
        .child(
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .text_type(ladder.body)
                .child(told.name),
        )
        .child(
            foot.text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(div().flex_none().child(told.amount)),
        )
        .children(writer)
        .children(here);
    (card, aloud)
}
