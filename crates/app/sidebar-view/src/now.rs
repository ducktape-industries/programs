//! Now: the newest thing each of the network's other people and agents did, as the subscriptions
//! role keeps it, three lines at the top of the sidebar or, under a finger, one that unfolds to
//! them. Each is worded by the program whose thing it is, so what the reader may not read is none.
use futures::StreamExt as _;
use newest_view::{Did, Place, beat};
use subscriptions_contract::PageRequest;
use view::accounts::Principal;
use view::design::{self, Ladder};
use view::motion::{Enter, Exit, Motion, Pose, Timing};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, StyleRefinement, relative};

use crate::render::pressable;
use crate::{Reader, Sidebar};

const SHOWN: usize = 3;
const SEE_ALL: &str = "See all";
const EACH: Rems = design::rem(34.);
const FACE: design::Face = design::Face::of(20.);

const ROLLS: Timing = Timing {
    duration_ms: 360,
    ..design::CHANGE
};

#[derive(Default)]
pub(crate) struct Now {
    reader: Option<(String, Option<u64>)>,
    did: Reread<Vec<Did>>,
    came: design::Arrivals<u64>,
    newest: design::Moves<(), Did>,
    unfolded: bool,
}

impl Now {
    pub(crate) fn shows(&self) -> bool {
        self.did.ready().is_some_and(|did| !did.is_empty())
    }
}

impl Sidebar {
    pub(crate) fn follow_now(&mut self, cx: &mut Context<Self>) {
        let reader = Some((self.reader.chain.clone(), self.reader.account));
        let the_same = self.reader.chain.is_empty() | (self.now.reader == reader);
        if the_same {
            return;
        }
        self.now = Now {
            reader,
            ..Now::default()
        };
        self.read_now(cx);
    }

    fn read_now(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.now.did,
            |view, reading| {
                let Reader { chain, account, .. } = &view.reader;
                newest(reading.host(), chain.clone(), *account)
            },
            Self::read_now,
        );
    }

    pub(crate) fn happening(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let did = self.now.did.ready()?;
        let newest = did.last()?;
        let drawn = (!ladder.touch).then(|| {
            self.desk_sensor(
                "sidebar-now-drawn",
                |view, bounds| view.desk_drawn.now = bounds,
                cx,
            )
        });
        let now = div()
            .id("sidebar-now")
            .role(view::Role::Group)
            .aria_label("Now")
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .children(drawn);
        let is_one_row = ladder.touch & !self.now.unfolded;
        Some(match is_one_row {
            true => now.child(self.newest_alone(newest, ladder, theme, cx)),
            false => now.children(self.every_line(did, newest.n, ladder, theme, cx)),
        })
    }

    fn every_line(
        &self,
        did: &[Did],
        newest: u64,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let came = (self.now.came).turns(did.iter().map(|did| did.n), cx);
        let head = div()
            .child(
                design::sidebar_caption("Now", ladder, theme)
                    .font_weight(FontWeight::MEDIUM)
                    .flex_none(),
            )
            .child(beat(newest, came.contains_key(&newest), theme));
        let head = match (self.now_alone(), ladder.touch) {
            (Some(alone), true) => {
                (self.head_that_opens_and_folds(head, alone, ladder, theme, cx)).into_any_element()
            }
            (Some(alone), false) => {
                (self.see_all(head, alone, ladder, theme, cx)).into_any_element()
            }
            (None, true) => {
                let head = head.child(div().flex_1());
                (self.now_head(head, "Now", ladder, theme, cx)).into_any_element()
            }
            (None, false) => in_a_row(head)
                .h(ladder.row)
                .px(design::space::SM)
                .into_any_element(),
        };
        let rule = div()
            .p(design::space::SM)
            .child(div().border_t_1().border_color(theme.sidebar_border));
        let mut lines = vec![head];
        for did in did {
            let row = self.did_row(did, came.contains_key(&did.n), ladder, theme, cx);
            lines.push(row.into_any_element());
        }
        lines.push(rule.into_any_element());
        lines
    }

    fn now_alone(&self) -> Option<String> {
        let program = subscriptions_contract::PROGRAM;
        let has_a_screen = (self.slot.rail.rows.iter()).any(|row| row.program == program);
        let alone = self.app_link(program)?;
        has_a_screen.then_some(alone)
    }

    fn see_all(
        &self,
        head: Div,
        alone: String,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let address = alone.clone();
        let opens = cx.listener(move |view, _: &ClickEvent, _, cx| {
            view.open(Some(alone.clone()), cx);
        });
        let row = design::sidebar_row("now-all", false, ladder, theme)
            .resource(address)
            .cursor_pointer()
            .on_click(opens)
            .child(in_a_row(head).flex_1())
            .child(design::sidebar_caption(SEE_ALL, ladder, theme).flex_none());
        design::pressed(pressable(row, format!("Now: {SEE_ALL}")), ladder)
    }

    fn head_that_opens_and_folds(
        &self,
        head: Div,
        alone: String,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let folds = cx.listener(|view, _: &ClickEvent, _, cx| view.turn_now(cx));
        let opens = self.see_all(head, alone, ladder, theme, cx);
        let fold = design::sidebar_fold("now-fold", true, ladder, theme)
            .flex_none()
            .cursor_pointer()
            .aria_expanded(true)
            .on_click(folds);
        let fold = design::pressed(pressable(fold, "Fold Now"), ladder);
        (div().flex().items_center())
            .id("now-head")
            .min_h(ladder.hit)
            .child(opens.flex_1().min_w_0().min_h(ladder.hit))
            .child(fold)
    }

    fn turn_now(&mut self, cx: &mut Context<Self>) {
        self.now.unfolded = !self.now.unfolded;
        cx.notify();
    }

    fn now_head(
        &self,
        head: Div,
        said: impl Into<SharedString>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let unfolded = self.now.unfolded;
        let turns = cx.listener(|view, _: &ClickEvent, _, cx| view.turn_now(cx));
        let head = in_a_row(head)
            .id("now-head")
            .min_h(ladder.hit)
            .pl(design::space::SM)
            .cursor_pointer()
            .aria_expanded(unfolded)
            .on_click(turns)
            .child(design::sidebar_fold("now-fold", unfolded, ladder, theme));
        design::pressed_row(pressable(head, said), ladder)
    }

    fn newest_alone(
        &self,
        newest: &Did,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let who = self
            .accounts
            .names()
            .member(&Principal::Account(newest.who));
        let said = format!("Now. {who}: {}, {}", newest.words, self.place_of(newest));
        if ladder.narrow {
            let line = (div().flex().flex_1().flex_wrap().items_center())
                .id(ElementId::Name(format!("now-{}", newest.n).into()))
                .min_w_0()
                .gap_x(design::space::SM)
                .children(self.said_of(newest, ladder, theme));
            let head = div().child(beat(newest.n, false, theme)).child(line);
            return self.now_head(head, said, ladder, theme, cx);
        }
        let height = ladder.hit;
        let moved = self.now.newest.row((), newest.clone(), cx);
        let before = moved
            .map(|moved| moved.from)
            .filter(|before| before.n != newest.n);
        let came = before.is_some();
        let line = |did: &Did, id: String| {
            in_a_row(div())
                .id(ElementId::Name(id.into()))
                .w_full()
                .h(height)
                .children(self.said_of(did, ladder, theme))
        };
        let before = before.map(|before| {
            line(&before, format!("now-was-{}", before.n))
                .absolute()
                .left_0()
                .top(Rems(-height.0))
                .opacity(0.)
                .motion(design::comes_from(placed(1., height), ROLLS))
        });
        let line = line(newest, format!("now-{}", newest.n)).when(came, |line| {
            line.motion(design::comes_from(placed(0., height), ROLLS))
        });
        let rolls = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(height)
            .overflow_hidden()
            .children(before)
            .child(line);
        let head = div().child(beat(newest.n, came, theme)).child(rolls);
        self.now_head(head, said, ladder, theme, cx)
    }

    fn did_row(
        &self,
        did: &Did,
        came: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let link = did.link.clone();
        let opens = cx.listener(move |view, _: &ClickEvent, _, cx| {
            view.open(Some(link.clone()), cx);
        });
        let row = design::sidebar_row(format!("now-{}", did.n), false, ladder, theme)
            .map(|row| match ladder.narrow {
                true => row.h_auto().min_h(each(ladder)).flex_wrap(),
                false => row.h(each(ladder)),
            })
            .resource(did.link.clone())
            .cursor_pointer()
            .on_click(opens)
            .motion(rolls(came, each(ladder)))
            .children(self.said_of(did, ladder, theme));
        let who = self.accounts.names().member(&Principal::Account(did.who));
        pressable(row, format!("{who}: {}, {}", did.words, self.place_of(did)))
    }

    fn said_of(&self, did: &Did, ladder: &Ladder, theme: &Theme) -> [Div; 3] {
        let wearer = self.accounts.faces().of(did.who);
        let words = design::one_line(design::beside(div()), ladder)
            .text_type(ladder.secondary)
            .child(did.words.clone());
        let place = design::sidebar_caption(self.place_of(did), ladder, theme)
            .flex_none()
            .map(|place| match ladder.narrow {
                true => place.max_w_full(),
                false => place.truncate().max_w(relative(1. / 3.)),
            });
        [design::face(wearer, FACE, theme), words, place]
    }

    fn place_of(&self, did: &Did) -> String {
        match &did.place {
            Place::Named(name) => name.clone(),
            Place::Program(program) => self.rail_label(program),
        }
    }

    pub(crate) fn rail_label(&self, program: &str) -> String {
        let row = (self.slot.rail.rows.iter()).find(|row| row.program == program);
        let name = || program.rsplit('/').next().unwrap_or(program).to_owned();
        row.map_or_else(name, |row| row.label.clone())
    }
}

fn each(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => ladder.hit,
        false => EACH,
    }
}

fn in_a_row(line: Div) -> Div {
    line.flex().items_center().gap(design::space::SM)
}

fn placed(opacity: f32, below: Rems) -> Pose {
    Pose {
        style: Some(StyleRefinement::default().opacity(opacity)),
        translate: Some([0., below.0 * design::ROOT as f32]),
        ..Default::default()
    }
}

fn rolls(came: bool, each: Rems) -> Motion {
    Motion {
        enter: came.then(|| Enter {
            pose: placed(0., each),
            timing: ROLLS,
            ..Default::default()
        }),
        exit: Some(Exit {
            pose: placed(0., Rems(-each.0)),
            timing: ROLLS,
            ..Default::default()
        }),
        ..design::slides_in(ROLLS)
    }
}

async fn newest(host: Host, chain: String, reader: Option<u64>) -> Result<Vec<Did>, Error> {
    let the_lines_and_the_reader = SHOWN as u64 + 1;
    let first = PageRequest {
        after: None,
        limit: None,
    };
    let (mut shown, mut after, mut left) = (Vec::new(), None, first.limit());
    loop {
        let limit = match &after {
            None => left.min(the_lines_and_the_reader),
            Some(_) => left,
        };
        let (kept, next) = newest_view::page(&host, after, Some(limit)).await?;
        left -= limit;
        let others = (kept.into_iter()).filter(|newest| Some(newest.by) != reader);
        let lines = newest_view::worded(&host, &chain, others, SHOWN, 1);
        let lines: Vec<Did> = lines.take(SHOWN - shown.len()).collect().await;
        shown.extend(lines);
        let is_over = (shown.len() == SHOWN) | next.is_none() | (left == 0);
        if is_over {
            break;
        }
        after = next;
    }
    shown.reverse();
    Ok(shown)
}

#[cfg(test)]
mod tests;
