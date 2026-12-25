//! An agent at work: who it is, the thing picked of those it is at, and a card for each of them that
//! holds the tool in its hand. The cards stand in a row a hand goes over, all of them in the room it
//! has, or are laid out in lines, those at one thing on the same line.
use std::collections::HashMap;

use harness_contract::ToolKind;
use view::accounts::Principal;
use view::design::{Hand, rem, space};
use view::motion::{Motion, Moves};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, relative};
use working_view::{Busy, Doing, On, Work};

use super::measures::{
    CARD_LAID, CARD_RISES, CARD_TALL, LAID_APART, UNDER_THE_CARDS, cards_and_their_words_across,
};
use super::{Came, Look, opens, rolled};
use crate::Now;

const ICON: view::Rems = rem(14.);
const AN_ICON_FITS: view::Rems = rem(16.);
const ROLLS_IN: view::Rems = rem(16.);
const TITLE_LINES: usize = 2;

fn title(work: &Work) -> String {
    match &work.on {
        Some(On::Words { words, .. }) => format!("“{words}”"),
        Some(on) => on.words().to_owned(),
        None => "Work with no name yet".to_owned(),
    }
}

fn card_name(work: &Work, doing: &Doing) -> String {
    format!("{}: {}", title(work), doing.act())
}

fn things_name(work: &Work, count: usize) -> String {
    format!("{}: {count} at once", title(work))
}

fn tool(doing: &Doing) -> &str {
    let by_kind = match (doing, doing.kind()) {
        (Doing::Thinking, _) => "brain",
        (_, Some(ToolKind::Looks)) => "search",
        (_, Some(ToolKind::Writes)) => "pencil",
        (_, Some(ToolKind::Runs | ToolKind::Other(_)) | None) => "square-terminal",
    };
    doing.icon().unwrap_or(by_kind)
}

fn along(share: f64) -> Div {
    let mut along = div().min_w_0().w(relative(share as f32));
    along.style().flex_shrink = Some((1. / share) as f32);
    along
}

fn places_of_each_thing(works: &[(&Work, Doing)]) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut line_of: HashMap<&String, usize> = HashMap::new();
    for (place, (work, _)) in works.iter().enumerate() {
        let line = work
            .link
            .as_ref()
            .and_then(|link| line_of.get(link))
            .copied();
        match line {
            Some(line) => lines[line].push(place),
            None => {
                line_of.extend(work.link.as_ref().map(|link| (link, lines.len())));
                lines.push(vec![place]);
            }
        }
    }
    lines
}

fn go_with_their_row_or_settle(name: String, settles: bool) -> Motion {
    Motion {
        moves: Some(Moves {
            timing: design::CHANGE,
            name: Some(name),
            slides: settles,
            ..Default::default()
        }),
        ..Default::default()
    }
}

struct Hands<'a> {
    agent: u64,
    works: Vec<(&'a Work, Doing)>,
    place: usize,
    is_moved: bool,
}

impl Now {
    pub(super) fn at_work_row(
        &self,
        busy: &Busy,
        came: Came,
        is_moved: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Look {
            theme, measures, ..
        } = look;
        let agent = busy.agent;
        let doing = |work: &Work| self.at_work.doing(work.conversation);
        let held = self.hands.get(&agent);
        let conversations = busy.works.iter().map(|work| work.conversation);
        let hands = Hands {
            agent,
            works: busy.works.iter().map(|work| (work, doing(work))).collect(),
            place: held.map_or(0, |held| held.place(conversations)),
            is_moved,
        };
        let is_alone = hands.works.len() == 1;
        let is_laid = !is_alone & held.is_some_and(|held| held.is_laid);
        let who = self.accounts.names().spoken(&Principal::Account(agent));
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(self.who_works(&hands, is_laid, look, cx));
        let words = match is_laid {
            true => words.child(self.laid_out(&hands, look, cx)),
            false => {
                let words = words.child(self.picked_title(&hands, look, cx));
                match (measures.is_narrow, is_alone) {
                    (true, true) => words.child(self.one_hand(&hands, look, cx).mt(space::SM)),
                    (true, false) => {
                        let cards = format!("now-cards-{agent}");
                        let motion = go_with_their_row_or_settle(cards.clone(), came.settles);
                        words.child(self.many_hands(&hands, look, cx).id(cards).motion(motion))
                    }
                    (false, true) => words.min_h(rem(measures.face)).justify_center(),
                    (false, false) => words,
                }
            }
        };
        let beside = (!is_laid & !measures.is_narrow).then(|| {
            let hands = match is_alone {
                true => self.one_hand(&hands, look, cx),
                false => self.many_hands(&hands, look, cx),
            };
            hands.flex_none().self_center().ml(space::SM)
        });
        self.row(agent, &came, look)
            .py(rem(measures.above))
            .role(Role::Group)
            .aria_label(format!("{who}, at work"))
            .text_color(theme.foreground)
            .child(self.face_at_work(agent, came.turned_before_the_reader, look))
            .child(words)
            .children(beside)
    }

    fn who_works(
        &self,
        hands: &Hands<'_>,
        is_laid: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Div {
        let Look {
            theme, measures, ..
        } = look;
        let agent = hands.agent;
        let name = self.accounts.names().member(&Principal::Account(agent));
        let name = div()
            .truncate()
            .text_type(measures.name)
            .font_weight(FontWeight::SEMIBOLD)
            .child(name);
        let small = div()
            .text_type(measures.small)
            .text_color(theme.muted)
            .min_w_0();
        let head = div()
            .h(rem(measures.head))
            .flex()
            .items_center()
            .gap(space::SM)
            .child(name);
        if let [(work, _)] = hands.works.as_slice() {
            return head.children(
                self.who_asked(work)
                    .map(|asked| small.truncate().child(asked)),
            );
        }
        let does = match is_laid {
            true => "Gather them",
            false => "Lay them out",
        };
        let count = format!("{} things at once", hands.works.len());
        let lays =
            cx.listener(move |view, _: &ClickEvent, _, cx| view.lay_out_or_gather(agent, cx));
        let count = small
            .id(format!("now-count-{agent}"))
            .flex_none()
            .flex()
            .items_center()
            .gap(space::XXS)
            .cursor_pointer()
            .role(Role::Button)
            .aria_expanded(is_laid)
            .aria_label(format!("{count}. {does}"))
            .focusable()
            .on_click(lays)
            .child(count)
            .child(design::drop_mark(is_laid, rem(12.)).text_color(theme.muted));
        head.child(count)
    }

    fn who_asked(&self, work: &Work) -> Option<String> {
        let Some(On::Words { by, room, .. }) = &work.on else {
            return None;
        };
        let by = by.map(|by| self.accounts.names().member(&Principal::Account(by)));
        match (by, room) {
            (Some(by), Some(room)) => Some(format!("{by} asked in {room}")),
            (Some(by), None) => Some(format!("{by} asked")),
            (None, Some(room)) => Some(format!("in {room}")),
            (None, None) => None,
        }
    }

    fn picked_title(
        &self,
        hands: &Hands<'_>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let agent = hands.agent;
        let measures = &look.measures;
        let is_over_the_cards = measures.is_narrow & (hands.works.len() > 1);
        let held = self.hands.get(&agent).filter(|_| is_over_the_cards);
        let keeps = held.and_then(|held| held.title_keeps());
        let lines = keeps.map_or(TITLE_LINES, |room| room.lines);
        let words = |said: String| {
            div()
                .text_type(measures.title)
                .font_weight(FontWeight::MEDIUM)
                .line_clamp(lines)
                .child(said)
        };
        let (work, _) = &hands.works[hands.place];
        let now = title(work);
        let room = match (is_over_the_cards, keeps) {
            (true, Some(room)) => vec![div().h(room.tall)],
            (true, None) => vec![words(now.clone())],
            (false, _) => (hands.works.iter())
                .map(|(work, _)| words(title(work)))
                .collect(),
        };
        let was = self.titles.row(agent, now.clone(), cx);
        let was = was.map(|moved| (words(moved.from), moved.times));
        let picked = div()
            .id(format!("now-title-{agent}"))
            .min_w_0()
            .role(Role::Group)
            .aria_label(now.clone());
        let rolled = rolled(room, was, words(now));
        let picked = match is_over_the_cards {
            true => {
                let line = measures.title.line_h();
                let stands = cx.listener(move |view, room: &Bounds<Pixels>, _, cx| {
                    let line = line.to_pixels(cx.rem_size());
                    view.title_stands(agent, room.size.height, line);
                });
                let id = format!("now-title-{agent}-room");
                let rolled = sensor(id, rolled).on_bounds(stands).w_full();
                picked.pb(rem(8. + CARD_RISES)).child(rolled)
            }
            false => picked.child(rolled),
        };
        match &work.link {
            Some(link) => {
                let picked = picked.cursor_pointer().role(Role::Button).focusable();
                design::pressed_row(picked.on_click(opens(link, cx)), &look.ladder)
            }
            None => picked,
        }
    }

    fn one_hand(&self, hands: &Hands<'_>, look: &Look, cx: &mut Context<Self>) -> Div {
        let measures = &look.measures;
        let (work, doing) = &hands.works[0];
        let card = self.card(work, doing, true, true, look, cx);
        let card = card.flex_none().w(measures.card().wide).h(rem(CARD_TALL));
        let card = match &work.link {
            Some(link) => card
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(card_name(work, doing))
                .focusable()
                .on_click(opens(link, cx)),
            None => card,
        };
        let said = self.does(hands.agent, doing, look).min_w_0();
        let hand = div()
            .flex()
            .items_center()
            .gap(rem(10.))
            .w(cards_and_their_words_across(measures.card().wide));
        match measures.is_narrow {
            true => hand.child(card).child(said),
            false => hand.justify_end().child(said).child(card),
        }
    }

    fn many_hands(&self, hands: &Hands<'_>, look: &Look, cx: &mut Context<Self>) -> Div {
        let Look {
            theme,
            ladder,
            measures,
            cards_room,
        } = look;
        let agent = hands.agent;
        let count = hands.works.len();
        let over = self.hands.get(&agent).map(|held| held.over.clone());
        let over = over.unwrap_or_default();
        let who = self.accounts.names().spoken(&Principal::Account(agent));
        let on_hand = cx.listener(move |view, hand: &Hand, _, cx| {
            view.hand_on_work(agent, *hand, cx);
        });
        let spread = over.spread(count, hands.place, measures.card(), *cards_room);
        let label = format!("What {who} is at");
        let strip = format!("now-strip-{agent}");
        let mut strip = design::under_hand(strip, label, &over, ladder, theme, on_hand)
            .spread(spread.clone())
            .at(Some(hands.place));
        for (place, (work, doing)) in hands.works.iter().enumerate() {
            let is_picked = place == hands.place;
            let rises = f64::from(design::rises(place, Some(hands.place))) * CARD_RISES;
            let card = self
                .card(
                    work,
                    doing,
                    is_picked,
                    spread.wide(place).0 >= AN_ICON_FITS.0,
                    look,
                    cx,
                )
                .relative()
                .top(rem(-rises))
                .w_full()
                .h(rem(CARD_TALL));
            let id = format!("now-hand-{}", work.conversation);
            strip = strip.place(id, card_name(work, doing), card);
        }
        let wide = cards_and_their_words_across(spread.across());
        let before_the_cards = match measures.is_narrow {
            true => rem(0.),
            false => wide - spread.across(),
        };
        let middle = before_the_cards + spread.middle(hands.place);
        let middle = f64::from(middle.0 / wide.0);
        let (work, doing) = &hands.works[hands.place];
        let eased = || design::eases(design::CHANGE);
        let said = div()
            .id(format!("now-under-{agent}"))
            .w_full()
            .h(rem(UNDER_THE_CARDS))
            .flex()
            .items_center()
            .child(along(middle).id("before").motion(eased()))
            .child(self.does(agent, doing, look).flex_none().max_w_full())
            .child(along(1. - middle).id("after").motion(eased()));
        let said = match &work.link {
            Some(link) => {
                let said = said.cursor_pointer().role(Role::Button).focusable();
                let said = said.aria_label(card_name(work, doing));
                design::pressed(said.on_click(opens(link, cx)), ladder)
            }
            None => said,
        };
        let hands = div().flex().flex_col().w(wide);
        let hands = match measures.is_narrow {
            true => hands.items_start(),
            false => hands.items_end(),
        };
        hands.child(strip).child(said)
    }

    fn laid_out(&self, hands: &Hands<'_>, look: &Look, cx: &mut Context<Self>) -> Div {
        let lines = places_of_each_thing(&hands.works);
        let lines: Vec<_> = (lines.iter().enumerate())
            .map(|(turn, places)| {
                let turn = hands.is_moved.then_some(turn);
                self.laid_line(hands, places, turn, look, cx)
            })
            .collect();
        div().flex().flex_col().mt(space::XXS).children(lines)
    }

    fn laid_line(
        &self,
        hands: &Hands<'_>,
        places: &[usize],
        turn: Option<usize>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Look {
            theme,
            ladder,
            measures,
            ..
        } = look;
        let hovered = theme.surface;
        let (work, doing) = &hands.works[places[0]];
        let cards = places.iter().map(|&place| {
            let (work, doing) = &hands.works[place];
            self.card(work, doing, place == hands.place, true, look, cx)
                .flex_none()
                .size(rem(CARD_LAID))
        });
        let mut cards: Vec<_> = cards.collect();
        let title = div()
            .min_w_0()
            .text_type(measures.laid)
            .line_clamp(2)
            .child(title(work));
        let (name, head, words) = match cards.len() {
            1 => {
                let does = small_words(doing, look).flex_none();
                let words = match measures.is_narrow {
                    true => div().flex_col().child(title).child(does),
                    false => div().items_end().gap(space::BLOCK).child(title).child(does),
                };
                let card = cards.remove(0).mt(rem(-1.));
                (card_name(work, doing), card.into_any_element(), words)
            }
            count => {
                let head = div()
                    .flex_none()
                    .size(rem(CARD_LAID))
                    .mt(rem(-1.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_type(measures.small)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.agent)
                    .child(count.to_string());
                let cards = div()
                    .mt(rem(5.))
                    .flex()
                    .flex_wrap()
                    .gap(rem(LAID_APART))
                    .children(cards);
                let words = div().flex_col().child(title).child(cards);
                (things_name(work, count), head.into_any_element(), words)
            }
        };
        let words = words
            .id("words")
            .flex_1()
            .min_w_0()
            .flex()
            .motion(design::appears_in_turn(turn, design::stands()));
        let above = match measures.is_narrow {
            true => 9.,
            false => 5.,
        };
        let line = div()
            .id(format!("now-line-{}", work.conversation))
            .flex()
            .items_start()
            .gap(space::LG)
            .mx(-space::SM)
            .px(space::SM)
            .py(rem(above))
            .hover(move |style| style.bg(hovered))
            .role(Role::Group)
            .aria_label(name)
            .child(head)
            .child(words);
        match &work.link {
            Some(link) => {
                let line = line
                    .cursor_pointer()
                    .motion(design::ripples(theme.accent, design::changes()))
                    .role(Role::Button)
                    .focusable()
                    .on_click(opens(link, cx));
                design::pressed_row(line, ladder)
            }
            None => line,
        }
    }

    fn card(
        &self,
        work: &Work,
        doing: &Doing,
        is_picked: bool,
        has_room: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &look.theme;
        let (ground, ink) = match is_picked {
            true => (theme.agent, theme.background),
            false => (theme.agent_soft, theme.agent),
        };
        let name = tool(doing).to_owned();
        let was = self.tools.row(work.conversation, name.clone(), cx);
        let held = |name: &str, id: &'static str| {
            div().id(id).child(design::icon(name, ICON).text_color(ink))
        };
        let held = match was {
            None => held(&name, "tool").into_any_element(),
            Some(was) => design::rolls(
                ("tool", was.times),
                ROLLS_IN,
                held(&was.from, "was"),
                held(&name, "now"),
            )
            .flex_none()
            .into_any_element(),
        };
        let id = format!("now-card-{}", work.conversation);
        let motion = Motion {
            moves: Some(Moves {
                timing: design::CHANGE,
                name: Some(id.clone()),
                ..Default::default()
            }),
            ..design::ripples(ink, design::changes())
        };
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .bg(ground)
            .motion(motion)
            .children(has_room.then_some(held))
    }

    fn does(&self, agent: u64, doing: &Doing, look: &Look) -> Stateful<Div> {
        small_words(doing, look).id(format!("now-doing-{agent}"))
    }
}

fn small_words(doing: &Doing, look: &Look) -> Div {
    div()
        .truncate()
        .text_type(look.measures.small)
        .font_weight(FontWeight::MEDIUM)
        .text_color(look.theme.agent)
        .child(doing.act())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_holds_the_icon_its_tool_says_or_one_for_the_kind_of_act() {
        let runs = |kind, icon: Option<&str>| Doing::Tool {
            words: String::new(),
            nth: 1,
            kind,
            icon: icon.map(str::to_owned),
        };
        assert_eq!(tool(&Doing::Thinking), "brain");
        assert_eq!(tool(&runs(Some(ToolKind::Looks), None)), "search");
        assert_eq!(tool(&runs(Some(ToolKind::Writes), None)), "pencil");
        assert_eq!(tool(&runs(None, None)), "square-terminal");
        let its_own = runs(Some(ToolKind::Looks), Some("git-branch"));
        assert_eq!(tool(&its_own), "git-branch");
    }
}
