//! An agent at work: who it is, the thing picked of those it is at, and a card for each of them that
//! holds the tool in its hand. The cards stand in a row a hand goes over, all of them in the room it
//! has, or are laid out in lines, those at one thing on the same line.
use std::collections::HashMap;

use view::accounts::Principal;
use view::design::{Hand, rem, space};
use view::motion::{Motion, Moves};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, relative};
use working_view::{AtWork, On, Work};

use super::measures::{
    CARD_LAID, CARD_RISES, CARD_TALL, LAID_APART, UNDER_THE_CARDS, cards_and_their_words_across,
};
use super::{Look, Shape, Works, opens, slim_row};
use crate::Now;
use crate::walk::row_id;

const ICON: view::Rems = rem(14.);
const AN_ICON_FITS: view::Rems = rem(16.);
const ROLLS_IN: view::Rems = rem(16.);
const PRESS: f64 = 24.;
const TITLE_LINES: usize = 2;

fn title(work: &Work) -> String {
    match &work.on {
        Some(On::Words { words, .. }) => format!("“{words}”"),
        Some(on) => on.words().to_owned(),
        None => say!(work_with_no_name_yet).to_owned(),
    }
}

fn card_name(work: &Work, tool: &Tool) -> String {
    format!("{}: {}", title(work), tool.does)
}

fn things_name(work: &Work, count: usize) -> String {
    say!(work_count_at_once, work = title(work), count)
}

fn along(share: f64) -> Div {
    let mut along = div().min_w_0().w(relative(share as f32));
    along.style().flex_shrink = Some((1. / share) as f32);
    along
}

fn places_of_each_thing(works: &[(Work, Tool)]) -> Vec<Vec<usize>> {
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

fn card_id(work: &Work) -> String {
    format!("now-card-{}", work.conversation)
}

fn by_its_name(work: &Work) -> Option<Moves> {
    Some(Moves {
        timing: design::CHANGE,
        name: Some(card_id(work)),
        ..Default::default()
    })
}

/// The tool in a hand: its icon, and what it does.
#[derive(Clone, PartialEq)]
pub(super) struct Tool {
    icon: String,
    does: String,
}

struct Hands {
    agent: u64,
    works: Vec<(Work, Tool)>,
    place: usize,
}

pub(super) fn at_hand(at_work: &AtWork, agent: u64) -> Vec<(Work, Tool)> {
    let works = at_work.of(agent).map(|busy| &busy.works);
    let works = works.into_iter().flatten().map(|work| {
        let doing = at_work.doing(work.conversation);
        let tool = Tool {
            icon: doing.drawn_as().to_owned(),
            does: doing.act(),
        };
        (work.clone(), tool)
    });
    works.collect()
}

fn slim_work(
    shown: &Works,
    works: &[(Work, Tool)],
    look: &Look,
    cx: &mut Context<Now>,
) -> Stateful<Div> {
    let agent = shown.agent;
    let theme = &look.theme;
    let who = shown.names.spoken(&Principal::Account(agent));
    let rows = works.iter().map(|(work, tool)| {
        let (words, place) = match &work.on {
            Some(On::Words { words, room, .. }) => {
                (words.clone(), room.clone().unwrap_or_default())
            }
            Some(on) => (tool.does.clone(), on.words().to_owned()),
            None => (tool.does.clone(), String::new()),
        };
        let face = design::stirring(shown.worn.clone(), now_line::FACE, theme);
        let lead = design::rimmed(
            format!("now-face-{}", work.conversation),
            face,
            now_line::FACE,
            Some(design::Rim::Runs),
            theme,
        );
        let face = div().flex_none().child(lead);
        let label = match place.is_empty() {
            true => format!("{who}: {words}"),
            false => format!("{who}: {words}, {place}"),
        };
        let line = slim_row(card_id(work), face, words, place, look).aria_label(label);
        let Some(link) = &work.link else {
            return line.role(Role::Group);
        };
        let hovered = theme.surface;
        let line = line
            .role(Role::Button)
            .focusable()
            .resource(link.clone())
            .hover(move |style| style.bg(hovered))
            .on_click(opens(link, cx));
        design::pressed_row(line, &look.ladder)
    });
    div()
        .id(row_id(agent))
        .role(Role::Group)
        .aria_label(say!(who_at_work, who))
        .flex_none()
        .flex()
        .flex_col()
        .motion(shown.came.motion())
        .children(rows)
}

impl Now {
    pub(super) fn at_work_row(
        &self,
        shown: &Works,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Look {
            theme, measures, ..
        } = look;
        let agent = shown.agent;
        let works = match &self.attention.still {
            Some(still) => still.works.get(&agent).cloned().unwrap_or_default(),
            None => self.work().tells(move |work| at_hand(work, agent)),
        };
        if shown.shape == Shape::Slim {
            return slim_work(shown, &works, look, cx);
        }
        let row = self.row(agent, &shown.came, look);
        if works.is_empty() {
            return row;
        }
        let held = self.hands.get(&agent).map(Entity::get);
        let conversations = works.iter().map(|(work, _)| work.conversation);
        let place = held.as_ref().map_or(0, |held| held.place(conversations));
        let hands = Hands {
            agent,
            works,
            place,
        };
        let is_alone = hands.works.len() == 1;
        let is_laid = !is_alone & held.is_some_and(|held| held.is_laid);
        let who = self.accounts.names().spoken(&Principal::Account(agent));
        let head = self.who_works(&hands, is_laid, look, cx);
        let gathered = (!is_laid).then(|| self.gathered(&hands, look, cx));
        let (words, cards) = gathered.unzip();
        let title = design::unfolded("title", words);
        let words = design::beside(div())
            .flex()
            .flex_col()
            .when(is_alone & !measures.is_narrow, |words| {
                words.min_h(rem(measures.face)).justify_center()
            })
            .child(head)
            .child(title);
        let cards = design::unfolded("cards", cards.flatten()).w_auto();
        let picked = div()
            .flex()
            .child(words)
            .child(cards.flex_none().self_center().mt(rem(-CARD_RISES)));
        let lines = is_laid.then(|| self.laid_out(&hands, look, cx));
        let lines = design::unfolded("lines", lines).w_auto().mx(-space::SM);
        row.py(rem(measures.above))
            .role(Role::Group)
            .aria_label(say!(who_at_work, who))
            .text_color(theme.foreground)
            .child(
                self.opens_the_agent(
                    format!("now-face-{agent}"),
                    agent,
                    self.face_at_work(shown, look),
                    look,
                    cx,
                )
                .flex_none(),
            )
            .child(design::beside(div()).child(picked).child(lines))
    }

    fn gathered(&self, hands: &Hands, look: &Look, cx: &mut Context<Self>) -> (Div, Option<Div>) {
        let title = div().id("picked").flex().flex_col().motion(design::folds());
        let title = title.child(self.picked_title(hands, look, cx));
        let cards = match hands.works.len() {
            1 => self.one_hand(hands, look, cx),
            _ => self.many_hands(hands, look, cx),
        };
        let words = div().flex().flex_col().child(title);
        match (look.measures.is_narrow, hands.works.len()) {
            (true, 1) => (words.child(cards.mt(space::SM)), None),
            (true, _) => (words.child(cards), None),
            (false, _) => (words, Some(cards.ml(space::SM).pt(rem(CARD_RISES)))),
        }
    }

    /// The face or the name of who works: a press on either opens the agent, as in a room.
    fn opens_the_agent(
        &self,
        id: String,
        agent: u64,
        part: impl IntoElement,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let part = div().id(id).child(part);
        let way = identity_role::link::account(agent);
        let way: Vec<&str> = way.iter().map(String::as_str).collect();
        let chain = self.reader.as_ref().map(|(chain, _)| chain);
        let link = chain.and_then(|chain| self.people.mint(chain, &way));
        let Some(link) = link else {
            return part;
        };
        let who = self.accounts.names().spoken(&Principal::Account(agent));
        let part = part
            .resource(link.clone())
            .role(Role::Button)
            .aria_label(say!(open_who, who))
            .focusable()
            .on_click(opens(&link, cx));
        design::pressed(part, &look.ladder)
    }

    fn who_works(&self, hands: &Hands, is_laid: bool, look: &Look, cx: &mut Context<Self>) -> Div {
        let Look {
            theme, measures, ..
        } = look;
        let agent = hands.agent;
        let name = self.accounts.names().member(&Principal::Account(agent));
        let name = design::one_line(div(), &look.ladder)
            .text_type(measures.name)
            .font_weight(FontWeight::SEMIBOLD)
            .child(name);
        let name = self
            .opens_the_agent(format!("now-name-{agent}"), agent, name, look, cx)
            .min_w_0()
            .hover(|style| style.text_decoration_1());
        let small = div()
            .text_type(measures.small)
            .text_color(theme.muted)
            .min_w_0();
        let head = div()
            .map(|head| match look.ladder.narrow {
                true => head.min_h(rem(measures.head)).flex_wrap(),
                false => head.h(rem(measures.head)),
            })
            .flex()
            .items_center()
            .gap(space::SM)
            .child(name);
        if let [(work, _)] = hands.works.as_slice() {
            return head.children(
                self.who_asked(work)
                    .map(|asked| design::one_line(small, &look.ladder).child(asked)),
            );
        }
        let does = match is_laid {
            true => say!(gather_them),
            false => say!(lay_them_out),
        };
        let count = say!(works_things_at_once, works = hands.works.len());
        let lays =
            cx.listener(move |view, _: &ClickEvent, _, cx| view.lay_out_or_gather(agent, cx));
        let count = small
            .id(format!("now-count-{agent}"))
            .flex_none()
            .min_h(rem(PRESS))
            .flex()
            .items_center()
            .gap(space::XXS)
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
            (Some(by), Some(room)) => Some(say!(by_asked_in_room, by, room)),
            (Some(by), None) => Some(say!(by_asked, by)),
            (None, Some(room)) => Some(say!(in_room, room)),
            (None, None) => None,
        }
    }

    fn picked_title(&self, hands: &Hands, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let agent = hands.agent;
        let measures = &look.measures;
        let is_over_the_cards = measures.is_narrow & (hands.works.len() > 1);
        let held = self.hands.get(&agent).filter(|_| is_over_the_cards);
        let keeps = held.and_then(|held| held.get().title_keeps());
        let words = |said: String| {
            let words = match keeps {
                Some(room) => div().line_clamp(room.lines),
                None => look.lines(div(), TITLE_LINES),
            };
            words
                .text_type(measures.title)
                .font_weight(FontWeight::MEDIUM)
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
            .pt(rem(1.))
            .mt(rem(-1.))
            .role(Role::Group)
            .aria_label(now.clone());
        let rolled = design::rolled_words(room, was, words(now));
        let picked = match is_over_the_cards {
            true => {
                let line = measures.title.line_h();
                let stands = cx.listener(move |view, room: &Bounds<Pixels>, _, cx| {
                    let line = line.to_pixels(cx.rem_size());
                    view.title_stands(agent, (room.size.height, line), cx);
                });
                let id = format!("now-title-{agent}-room");
                let rolled = sensor(id, rolled).on_bounds(stands).w_full();
                picked.pb(rem(8. + CARD_RISES)).child(rolled)
            }
            false => picked.pb(rem(1.)).mb(rem(-1.)).child(rolled),
        };
        match &work.link {
            Some(link) => {
                let hovered = look.theme.surface;
                let picked = picked
                    .mx(-space::SM)
                    .px(space::SM)
                    .hover(move |style| style.bg(hovered))
                    .resource(link.clone())
                    .role(Role::Button)
                    .focusable();
                design::pressed_row(picked.on_click(opens(link, cx)), &look.ladder)
            }
            None => picked,
        }
    }

    fn one_hand(&self, hands: &Hands, look: &Look, cx: &mut Context<Self>) -> Div {
        let measures = &look.measures;
        let (work, tool) = &hands.works[0];
        let card = self.card(&hands.works[0], true, true, by_its_name(work), look, cx);
        let card = card.w_full().h(rem(CARD_TALL));
        let card = match &work.link {
            Some(link) => card
                .role(Role::Button)
                .aria_label(card_name(work, tool))
                .focusable()
                .on_click(opens(link, cx)),
            None => card,
        };
        let card = div().flex_none().w(measures.card().wide).child(card);
        let said = self.does(hands.agent, tool, look).min_w_0();
        let hand = div()
            .flex()
            .items_center()
            .gap(rem(10.))
            .w(cards_and_their_words_across(measures.card().wide))
            .max_w_full();
        match measures.is_narrow {
            true => hand.child(card).child(said),
            false => hand.justify_end().child(said).child(card),
        }
    }

    fn many_hands(&self, hands: &Hands, look: &Look, cx: &mut Context<Self>) -> Div {
        let Look {
            theme,
            ladder,
            measures,
            cards_room,
        } = look;
        let agent = hands.agent;
        let count = hands.works.len();
        let over = self.hands.get(&agent).map(|held| held.get().over.clone());
        let over = over.unwrap_or_default();
        let who = self.accounts.names().spoken(&Principal::Account(agent));
        let on_hand = cx.listener(move |view, hand: &Hand, _, cx| {
            view.hand_on_work(agent, *hand, cx);
        });
        let spread = over.spread(count, hands.place, measures.card(), *cards_room);
        let label = say!(what_who_is_at, who);
        let strip = format!("now-strip-{agent}");
        let mut strip = design::under_hand(strip, label, &over, ladder, theme, on_hand)
            .spread(spread.clone())
            .at(Some(hands.place));
        for (place, hand) in hands.works.iter().enumerate() {
            let (work, tool) = hand;
            let is_picked = place == hands.place;
            let rises = f64::from(design::rises(place, Some(hands.place))) * CARD_RISES;
            let card = self
                .card(
                    hand,
                    is_picked,
                    spread.wide(place).0 >= AN_ICON_FITS.0,
                    by_its_name(work),
                    look,
                    cx,
                )
                .relative()
                .top(rem(-rises))
                .w_full()
                .h(rem(CARD_TALL));
            let id = format!("now-hand-{}", work.conversation);
            strip = strip.place(id, card_name(work, tool), card);
        }
        let wide = cards_and_their_words_across(spread.across());
        let before_the_cards = match measures.is_narrow {
            true => rem(0.),
            false => wide - spread.across(),
        };
        let middle = before_the_cards + spread.middle(hands.place);
        let middle = f64::from(middle.0 / wide.0);
        let (work, tool) = &hands.works[hands.place];
        let eased = || design::eases(design::CHANGE);
        let said = div()
            .id(format!("now-under-{agent}"))
            .w_full()
            .map(|said| design::tall(said, rem(UNDER_THE_CARDS), &look.ladder))
            .flex()
            .items_center()
            .child(along(middle).id("before").motion(eased()))
            .child(self.does(agent, tool, look).flex_none().max_w_full())
            .child(along(1. - middle).id("after").motion(eased()));
        let said = match &work.link {
            Some(link) => {
                let said = said.role(Role::Button).focusable();
                let said = said.aria_label(card_name(work, tool));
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

    fn laid_out(&self, hands: &Hands, look: &Look, cx: &mut Context<Self>) -> Div {
        let lines = places_of_each_thing(&hands.works);
        let lines: Vec<_> = (lines.iter())
            .map(|places| self.laid_line(hands, places, look, cx))
            .collect();
        div().flex().flex_col().pt(space::XXS).children(lines)
    }

    fn laid_line(
        &self,
        hands: &Hands,
        places: &[usize],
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
        let (work, tool) = &hands.works[places[0]];
        let cards = places.iter().map(|&place| {
            self.card(
                &hands.works[place],
                place == hands.place,
                true,
                None,
                look,
                cx,
            )
            .flex_none()
            .size(rem(CARD_LAID))
        });
        let mut cards: Vec<_> = cards.collect();
        let title = look
            .lines(div().min_w_0(), 2)
            .text_type(measures.laid)
            .child(title(work));
        let (name, head, words) = match cards.len() {
            1 => {
                let does = small_words(tool, look).flex_none();
                let words = match measures.is_narrow {
                    true => div().flex_col().child(title).child(does),
                    false => div().items_end().gap(space::BLOCK).child(title).child(does),
                };
                let card = cards.remove(0).mt(rem(-1.));
                (card_name(work, tool), card.into_any_element(), words)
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
                    .text_color(theme.highlight)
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
        let words = words.flex_1().min_w_0().flex();
        let above = match measures.is_narrow {
            true => 9.,
            false => 5.,
        };
        let line = div()
            .id(format!("now-line-{}", work.conversation))
            .when_some(work.link.clone(), |line, address| line.resource(address))
            .flex()
            .items_start()
            .gap(space::LG)
            .px(space::SM)
            .py(rem(above))
            .hover(move |style| style.bg(hovered))
            .role(Role::Group)
            .aria_label(name)
            .child(head)
            .child(words);
        match &work.link {
            Some(link) => {
                let motion = Motion {
                    moves: design::slides().moves,
                    ..design::changes()
                };
                let line = line
                    .motion(design::ripples(theme.accent, motion))
                    .role(Role::Button)
                    .focusable()
                    .on_click(opens(link, cx));
                design::pressed_row(line, ladder)
            }
            None => line.motion(design::slides()),
        }
    }

    fn card(
        &self,
        (work, tool): &(Work, Tool),
        is_picked: bool,
        has_room: bool,
        moves: Option<Moves>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = &look.theme;
        let (ground, ink) = match is_picked {
            true => (theme.highlight, theme.background),
            false => (theme.highlight_soft, theme.highlight),
        };
        let name = tool.icon.clone();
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
        let motion = Motion {
            moves,
            ..design::ripples(ink, design::changes())
        };
        div()
            .id(card_id(work))
            .when_some(work.link.clone(), |card, address| card.resource(address))
            .flex()
            .items_center()
            .justify_center()
            .bg(ground)
            .motion(motion)
            .children(has_room.then_some(held))
    }

    fn does(&self, agent: u64, tool: &Tool, look: &Look) -> Stateful<Div> {
        small_words(tool, look).id(format!("now-doing-{agent}"))
    }
}

fn small_words(tool: &Tool, look: &Look) -> Div {
    design::one_line(div(), &look.ladder)
        .text_type(look.measures.small)
        .font_weight(FontWeight::MEDIUM)
        .text_color(look.theme.highlight)
        .child(tool.does.clone())
}
