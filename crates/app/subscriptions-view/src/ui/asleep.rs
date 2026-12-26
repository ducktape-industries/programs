//! Nobody at work: the sleeping faces of the agents who acted last as a row a hand goes over, and
//! beside it the last words of the one picked. People stay in the list under it.
use std::collections::HashMap;

use view::accounts::Principal;
use view::design::{CROSS_IN, Hand, Moved, SINK, Spread, Whole, rem, space};
use view::motion::Motion;
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use super::measures::SLEEPER;
use super::{Look, opens};
use crate::{Line, Now};

const RISES: f64 = 5.;
const RING: f64 = 5.;

impl Now {
    pub(super) fn everyone_asleep(
        &self,
        asleep: &[&Line],
        turned: &HashMap<u64, Moved<bool>>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Look {
            theme,
            ladder,
            measures,
            ..
        } = look;
        let place = self.asleep.place(asleep.iter().map(|line| line.did.who));
        let held: Vec<(u64, String)> = (asleep.iter())
            .map(|line| (line.did.who, line.did.link.clone()))
            .collect();
        let on_hand = cx.listener(move |view, hand: &Hand, _, cx| {
            view.hand_on_the_asleep(&held, *hand, cx);
        });
        let label = "Agents asleep";
        let over = &self.asleep.over;
        let whole = Whole {
            wide: rem(SLEEPER),
            apart: rem(measures.sleepers_apart),
        };
        let mut strip = design::under_hand("now-asleep", label, over, ladder, theme, on_hand)
            .spread(Spread::whole(asleep.len(), whole))
            .at(Some(place));
        for (at, line) in asleep.iter().enumerate() {
            let agent = line.did.who;
            let is_picked = at == place;
            let finished = turned.get(&agent).map(|moved| moved.times);
            let face = self.sleeper_in_a_row(agent, finished, look);
            let snores =
                (at == 0 && finished.is_none()).then(|| design::snores(0, rem(SLEEPER), theme));
            let ring = match is_picked {
                true => theme.foreground,
                false => theme.foreground.opacity(0.),
            };
            let as_the_rim_goes = finished.and_then(|_| design::fades_from(0., SINK).enter);
            let ring = div()
                .id(("picked", finished.unwrap_or(0)))
                .absolute()
                .inset(rem(-RING))
                .rounded_full()
                .border_2()
                .border_color(ring)
                .motion(Motion {
                    enter: as_the_rim_goes,
                    ..design::changes()
                });
            let rises = f64::from(design::rises(at, Some(place))) * RISES;
            let stands = div()
                .id(format!("now-asleep-{agent}-stands"))
                .resource(line.did.link.clone())
                .relative()
                .top(rem(-rises))
                .size(rem(SLEEPER))
                .opacity(if is_picked { 1. } else { 0.8 })
                .motion(design::changes())
                .child(face)
                .child(ring)
                .children(snores);
            let name = self.accounts.names().spoken(&Principal::Account(agent));
            strip = strip.place(format!("now-asleep-{agent}"), name, stands);
        }
        let strip = div()
            .flex()
            .flex_col()
            .flex_none()
            .max_w_full()
            .child(
                div()
                    .text_type(measures.title)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Everyone is asleep"),
            )
            .child(div().mt(space::XL).child(strip));
        let said = self.last_words(asleep[place], look, cx);
        let once_the_rows_made_room = design::joins(design::fades_from(0., CROSS_IN));
        let both = div()
            .id("now-everyone-asleep")
            .motion(once_the_rows_made_room)
            .flex_none()
            .px(rem(measures.side))
            .pt(rem(20. - measures.first_above))
            .pb(space::SM)
            .flex();
        match measures.is_narrow {
            true => both.flex_col().gap(space::XL).child(strip).child(said),
            false => both.gap(rem(28.)).child(strip).child(said.flex_1()),
        }
    }

    fn last_words(&self, line: &Line, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let measures = look.measures;
        let words = measures.asleep_words;
        let tall = Rems(words.line.unwrap_or(words.size).0 * measures.asleep_lines as f32);
        let was = self.last_words.row((), line.did.n, cx);
        let motion = match &was {
            Some(_) => design::arrives(),
            None => design::stands(),
        };
        let said = div()
            .id(("said", was.map_or(0, |was| was.times)))
            .motion(motion)
            .child(self.who_and_where(line, measures.name, look))
            .child(
                look.lines(div(), measures.asleep_lines)
                    .map(|said| match look.ladder.narrow {
                        true => said.min_h(tall),
                        false => said.h(tall),
                    })
                    .text_type(words)
                    .child(line.did.words.clone()),
            );
        let who = Principal::Account(line.did.who);
        let heard = super::spoken(&self.accounts.names().spoken(&who), line, cx);
        let said = div()
            .id("now-asleep-said")
            .resource(line.did.link.clone())
            .min_w_0()
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(heard)
            .aria_description(line.did.words.clone())
            .focusable()
            .on_click(opens(&line.did.link, cx))
            .child(said);
        design::pressed_row(said, &look.ladder)
    }
}
