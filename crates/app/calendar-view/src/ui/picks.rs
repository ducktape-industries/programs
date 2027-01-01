//! A day to choose: on a page of its month, or on a phone in the week around it.
use view::design::{self, space};
use view::prelude::*;

use super::Look;
use crate::days::{Day, WEEK, date, monday, month_grid};
use crate::{Calendar, words};

/// What a press on a day does, and what a turn to other days does.
pub(super) type Takes = fn(&mut Calendar, Day, &mut Context<Calendar>);

pub(super) struct Days<'a> {
    pub(super) id: &'static str,
    pub(super) label: &'a str,
    /// A day among those that are shown.
    pub(super) shown: Day,
    pub(super) picked: Option<Day>,
    /// What comes before it can't be chosen.
    pub(super) least: Option<Day>,
    /// The week around it alone.
    pub(super) by_week: bool,
    pub(super) takes: Takes,
    pub(super) turns: Takes,
}

impl Days<'_> {
    pub(super) fn drawn(self, view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
        let Look { ladder, theme, .. } = look;
        let (first, weeks) = match self.by_week {
            true => (monday(self.shown), 1),
            false => (month_grid(self.shown), 6),
        };
        let turn = |id: &str, icon: &str, words: &'static str, ahead: i32| {
            let (shown, by_week, turns) = (self.shown, self.by_week, self.turns);
            let turns = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
                let to = match by_week {
                    true => shown + ahead * WEEK,
                    false => date(shown).months_later(ahead).number(),
                };
                turns(view, to, cx);
            });
            let id = SharedString::from(format!("{}-{id}", self.id));
            design::icon_button(
                id,
                design::icon(icon, ladder.icon),
                words,
                ladder,
                theme,
                turns,
            )
        };
        let month = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(theme.strong)
            .child(words::month_and_year(self.shown));
        let head = div()
            .flex()
            .items_center()
            .child(month)
            .child(turn("earlier", "chevron-left", say!(earlier), -1))
            .child(turn("later", "chevron-right", say!(later), 1));
        let weekdays = (first..first + WEEK).map(|day| {
            div()
                .flex_1()
                .flex()
                .justify_center()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(words::weekday_letter(day))
        });
        let weeks = (0..weeks).map(|week| {
            let days = first + week * WEEK..first + (week + 1) * WEEK;
            div()
                .flex()
                .children(days.map(|day| self.day(view, day, look, cx)))
        });
        div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label.to_owned())
            .flex_none()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(head)
            .child(div().flex().children(weekdays))
            .children(weeks)
            .into_any_element()
    }

    fn day(&self, view: &Calendar, day: Day, look: Look, cx: &Context<Calendar>) -> AnyElement {
        let Look { ladder, theme, .. } = look;
        let is_picked = self.picked == Some(day);
        let is_elsewhere = !self.by_week & (date(day).month != date(self.shown).month);
        let is_shut = self.least.is_some_and(|least| day < least);
        let side = if look.alone { 40. } else { 28. };
        let hover = theme.hover;
        let number = div()
            .size(design::rem(side))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(is_elsewhere | is_shut, |number| {
                number.text_color(theme.muted)
            })
            .when(day == view.today, |number| number.font_weight(theme.strong))
            .map(|number| match is_picked {
                true => number
                    .bg(theme.primary)
                    .text_color(theme.primary_foreground),
                false => number.hover(move |style| style.bg(hover)),
            })
            .child(date(day).day.to_string());
        let cell = div()
            .id(SharedString::from(format!("{}-{day}", self.id)))
            .flex_1()
            .flex()
            .justify_center();
        if is_shut {
            return cell.child(number).into_any_element();
        }
        let takes = self.takes;
        let takes = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            takes(view, day, cx);
        });
        let cell = cell
            .role(Role::Button)
            .aria_label(words::long_day(day, view.today))
            .aria_toggled(is_picked.into())
            .focusable()
            .on_click(takes)
            .child(number);
        let cell = design::focus_shown(cell, theme, |style| style);
        design::pressed(cell, ladder).into_any_element()
    }
}
