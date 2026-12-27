//! What waits on the reader, at the head of a list: a hand of cards with one told whole over it, or a
//! line each. The view that keeps the list says what each asks, does what is pressed and draws under
//! the one told what else it has of it.
use std::cell::Cell;

use view::design::{Hand, HandOver, Kind, Moves, Type, rem, space};
use view::prelude::*;
use view::{Bounds, Div, FontWeight, Pixels, Rems, Stateful, sensor};

use crate::lists::{Look, Sizes};

const CARD_RISES: f64 = 6.;
const AN_ICON_FITS: Rems = rem(16.);
const APART: Rems = rem(14.);

pub const TOLD: &str = "asks-told";

pub fn line_id(ask: &str) -> String {
    format!("asks-{ask}")
}

/// One thing that waits on the reader: what it is, what stands about it, and where the answer goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub id: String,
    pub title: String,
    pub said: String,
    pub icon: &'static str,
    pub place: String,
    /// What waits, by its address.
    pub opens: Option<String>,
    /// Where the answer goes, by its address.
    pub answers: Option<String>,
}

pub fn icon_of(program: &str) -> &'static str {
    match program.rsplit('/').next() {
        Some("chat" | "conversations") => "message-square",
        Some("pages") => "file-text",
        Some("forge") => "git-pull-request",
        Some("task") => "list-checks",
        _ => "link",
    }
}

/// What a press on them asks of the view, by the place in the list it gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pressed {
    /// Lay them all out, or gather them again.
    Lay,
    /// Open the one told, in a window of its own where the second is held.
    Open(usize, bool),
    /// Go where its answer is given.
    Answer(usize),
    /// Another is told, or the one told takes its own room again as the hand goes.
    Told,
}

/// The words of the one told: what it is, and what stands about it.
#[derive(Clone, Copy)]
enum Words {
    Title,
    Said,
}

impl Words {
    fn id(self) -> &'static str {
        match self {
            Words::Title => "asks-title",
            Words::Said => "asks-said",
        }
    }

    fn most_lines(self) -> usize {
        match self {
            Words::Title => 3,
            Words::Said => 5,
        }
    }

    fn typed(self, sizes: &Sizes) -> Type {
        match self {
            Words::Title => sizes.picked_title,
            Words::Said => sizes.picked_now,
        }
    }

    fn of(self, ask: &Ask, lines: Option<usize>, look: &Look) -> Div {
        let words = match self {
            Words::Title => div()
                .font_weight(FontWeight::MEDIUM)
                .child(ask.title.clone()),
            Words::Said => div().text_color(look.theme.muted).child(ask.said.clone()),
        };
        words
            .text_type(self.typed(&look.sizes))
            .when_some(lines, Styled::line_clamp)
    }
}

/// How tall words were laid, and the lines of theirs it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Room {
    tall: Pixels,
    lines: usize,
}

type Rooms = [Option<Room>; 2];

/// Which of them is told whole, the hand over their cards, and the room its words keep under one.
#[derive(Default)]
pub struct AskedHand {
    picked: Option<String>,
    over: HandOver,
    turns: Moves<(), String>,
    stands: Rooms,
    keeps: Cell<Option<Rooms>>,
}

impl AskedHand {
    pub fn place(&self, ids: impl IntoIterator<Item = impl AsRef<str>>) -> usize {
        let mut ids = ids.into_iter();
        let picked = ids.position(|id| Some(id.as_ref()) == self.picked.as_deref());
        picked.unwrap_or_default()
    }

    fn let_go(&self) {
        self.over.let_go();
        self.keeps.set(None);
    }

    fn stands(&mut self, words: Words, tall: Pixels, line: Pixels) {
        let lines = ((tall / line).round() as usize).max(1);
        self.stands[words as usize] = Some(Room { tall, lines });
    }

    fn keeps(&self, words: Words) -> Option<Room> {
        self.keeps.get()?[words as usize]
    }

    fn heard(&mut self, hand: Hand, ids: &[String]) -> Option<Pressed> {
        let stood = self.place(ids);
        let (at, is_pressed) = match hand {
            Hand::Over(None) => return self.keeps.take().map(|_| Pressed::Told),
            Hand::Over(Some(at)) => {
                let keeps = self.keeps.get().unwrap_or(self.stands);
                self.keeps.set(Some(keeps));
                (at, false)
            }
            Hand::Settled(at) => (at, false),
            Hand::Pressed(at) => (at, true),
        };
        let answers = is_pressed && at == stood;
        if answers {
            self.keeps.set(None);
            return Some(Pressed::Answer(at));
        }
        self.picked = Some(ids.get(at)?.clone());
        Some(Pressed::Told)
    }
}

/// How the view that draws them hears of them: where it holds the hand, and what it does on a press.
pub struct Asked<V> {
    pub hand: fn(&mut V) -> &mut AskedHand,
    pub pressed: fn(&mut V, Pressed, &mut Context<V>),
}

impl<V> Clone for Asked<V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V> Copy for Asked<V> {}

/// What the view that keeps the list draws under the one told, where nothing over the hand moves as it
/// comes, and whether it is answered there: `Answer` steps back then, so one button leads.
#[derive(Default)]
pub struct Under {
    pub drawn: Vec<AnyElement>,
    pub leads: bool,
}

/// What stands at the head: the asks and how old each is, the hand over them, whether they are laid
/// out, the room their cards have, and what stands under the one told.
pub struct Asks<'a> {
    pub asks: &'a [Ask],
    pub ages: Vec<AnyElement>,
    pub hand: &'a AskedHand,
    pub laid: bool,
    pub room: Rems,
    pub under: Under,
}

pub fn asks<V: 'static>(
    shown: Asks<'_>,
    hears: Asked<V>,
    look: &Look,
    cx: &mut Context<V>,
) -> Option<Stateful<Div>> {
    let has_cards = !shown.asks.is_empty() && !shown.laid;
    if !has_cards {
        shown.hand.let_go();
    }
    if shown.asks.is_empty() {
        return None;
    }
    let head = head(&shown, hears, look, cx);
    let body = match shown.laid {
        true => laid(shown, hears, look, cx),
        false => hand(shown, hears, look, cx),
    };
    Some(
        div()
            .id("asks")
            .flex_none()
            .flex()
            .flex_col()
            .pt(rem(14.))
            .child(head)
            .child(body),
    )
}

fn head<V: 'static>(
    shown: &Asks<'_>,
    hears: Asked<V>,
    look: &Look,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let Look {
        sizes,
        ladder,
        theme: _,
    } = look;
    let said = match shown.asks.len() {
        1 => says!("1 thing waits on you", "내 답을 기다리는 일 1개").to_owned(),
        many => says!(
            format!("{many} things wait on you"),
            format!("내 답을 기다리는 일 {many}개")
        ),
    };
    let does = match shown.laid {
        true => says!("Show them one at a time", "하나씩 보기"),
        false => says!("Show them all", "모두 보기"),
    };
    let pressed = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
        (hears.pressed)(view, Pressed::Lay, cx);
    });
    let head = div()
        .id("asks-lay")
        .motion(design::slides())
        .flex()
        .items_center()
        .gap(space::SM)
        .min_h(ladder.hit)
        .px(rem(sizes.side))
        .child(
            div()
                .text_type(sizes.heading)
                .font_weight(FontWeight::SEMIBOLD)
                .child(said.clone()),
        )
        .child(design::fold_mark(shown.laid, ladder.icon_row));
    design::pressed_row(head, ladder)
        .role(Role::Button)
        .aria_label(said)
        .aria_description(does)
        .focusable()
        .on_click(pressed)
}

fn rolled<V: 'static>(
    words: Words,
    (ask, was): (&Ask, Option<(&Ask, u64)>),
    hand: &AskedHand,
    hears: Asked<V>,
    look: &Look,
    cx: &mut Context<V>,
) -> AnyElement {
    let keeps = hand.keeps(words);
    let most = (!look.sizes.narrow).then_some(words.most_lines());
    let lines = keeps.map(|room| room.lines).or(most);
    let drawn = |ask: &Ask| words.of(ask, lines, look);
    let room = match keeps {
        Some(room) => div().h(room.tall),
        None => drawn(ask),
    };
    let was = was.map(|(was, times)| (drawn(was), times));
    let line = words.typed(&look.sizes).line_h();
    let stands = cx.listener(move |view: &mut V, room: &Bounds<Pixels>, _, cx| {
        let line = line.to_pixels(cx.rem_size());
        (hears.hand)(view).stands(words, room.size.height, line);
    });
    let rolled = design::rolled_words(vec![room], was, drawn(ask));
    sensor(words.id(), rolled)
        .on_bounds(stands)
        .w_full()
        .into_any_element()
}

fn words<V: 'static>(
    shown: &Asks<'_>,
    at: usize,
    hears: Asked<V>,
    look: &Look,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let ask = &shown.asks[at];
    let turned = shown.hand.turns.row((), ask.id.clone(), cx);
    let was = turned.and_then(|moved| {
        let was = shown.asks.iter().find(|ask| ask.id == moved.from)?;
        Some((was, moved.times))
    });
    let words = [Words::Title, Words::Said];
    let words = words.map(|words| rolled(words, (ask, was), shown.hand, hears, look, cx));
    let open = cx.listener(move |view: &mut V, click: &ClickEvent, window, cx| {
        let in_a_new_window = window.secondary_held(click.modifiers());
        (hears.pressed)(view, Pressed::Open(at, in_a_new_window), cx);
    });
    let told = div()
        .id(TOLD)
        .motion(design::slides())
        .flex()
        .flex_col()
        .gap(space::XS)
        .pb(look.sizes.under_asked);
    design::pressed_row(told, &look.ladder)
        .when_some(ask.opens.clone(), |told, address| told.resource(address))
        .role(Role::Button)
        .aria_label(crate::aloud(&ask.title))
        .aria_description(ask.said.clone())
        .focusable()
        .on_click(open)
        .children(words)
}

fn hand<V: 'static>(shown: Asks<'_>, hears: Asked<V>, look: &Look, cx: &mut Context<V>) -> Div {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let at = shown.hand.place(shown.asks.iter().map(|ask| &ask.id));
    let place = design::capital(&shown.asks[at].place);
    let words = words(&shown, at, hears, look, cx);
    let cards = cards(&shown, at, hears, look, cx);
    let answers = says!(
        format!("Answer {}", shown.asks[at].place),
        format!("{}에 답하기", shown.asks[at].place)
    );
    let age = shown.ages.into_iter().nth(at);
    let answer = || {
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
            (hears.pressed)(view, Pressed::Answer(at), cx);
        })
    };
    let goes = answer();
    let leads = shown.asks[at].answers.clone();
    let kind = match shown.under.leads {
        true => Kind::Outline,
        false => Kind::Primary,
    };
    let answer = design::button(
        "asks-answer",
        says!("Answer", "답하기"),
        ladder,
        theme,
        answer(),
    )
    .kind(kind)
    .leads_to(leads.clone());
    let answer = div()
        .flex_none()
        .w(sizes.answer)
        .flex()
        .flex_col()
        .child(answer);
    let waits = design::wraps(div(), ladder)
        .id("asks-place")
        .flex()
        .self_start()
        .max_w_full()
        .min_w_0()
        .gap(space::XS)
        .text_type(sizes.small)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.warning)
        .when_some(leads, |waits, address| waits.resource(address))
        .role(Role::Button)
        .aria_label(answers)
        .focusable()
        .on_click(goes)
        .child(
            design::one_line(div(), ladder)
                .min_w_0()
                .child(format!("{place},")),
        )
        .children(age);
    let cards = design::wraps(div(), ladder)
        .flex()
        .items_end()
        .justify_between()
        .gap(space::SM)
        .pb(space::SM)
        .child(cards)
        .child(answer);
    let under_the_words = div()
        .id("asks-under")
        .motion(design::slides())
        .flex()
        .flex_col()
        .child(cards)
        .child(design::pressed(waits, ladder));
    let under = shown.under.drawn;
    let under =
        (!under.is_empty()).then(|| div().flex().flex_col().gap(APART).pt(APART).children(under));
    div()
        .flex()
        .flex_col()
        .px(rem(sizes.side))
        .pb(sizes.under_asked)
        .child(words)
        .child(under_the_words)
        .child(design::unfolded("asks-under-one", under))
}

fn cards<V: 'static>(
    shown: &Asks<'_>,
    at: usize,
    hears: Asked<V>,
    look: &Look,
    cx: &mut Context<V>,
) -> Div {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let hand = &shown.hand.over;
    let spread = hand.spread(shown.asks.len(), at, sizes.card(), shown.room);
    let ids: Vec<String> = shown.asks.iter().map(|ask| ask.id.clone()).collect();
    let on_hand = cx.listener(move |view: &mut V, hand: &Hand, _, cx| {
        if let Some(pressed) = (hears.hand)(view).heard(*hand, &ids) {
            (hears.pressed)(view, pressed, cx);
            cx.notify();
        }
    });
    let mut strip = design::under_hand(
        "asks-cards",
        says!("What waits on you", "내 답을 기다리는 일"),
        hand,
        ladder,
        theme,
        on_hand,
    )
    .spread(spread.clone())
    .at(Some(at));
    for (place, ask) in shown.asks.iter().enumerate() {
        let is_told = place == at;
        let (ground, ink) = match is_told {
            true => (theme.warning, theme.background),
            false => (theme.warning_soft, theme.warning),
        };
        let has_room = spread.wide(place).0 >= AN_ICON_FITS.0;
        let icon = has_room.then(|| design::icon(ask.icon, rem(14.)).text_color(ink));
        let rises = f64::from(design::rises(place, Some(at))) * CARD_RISES;
        let card = div()
            .id("card")
            .when_some(ask.answers.clone(), |card, address| card.resource(address))
            .relative()
            .top(rem(-rises))
            .w_full()
            .h(sizes.card_tall)
            .flex()
            .items_center()
            .justify_center()
            .bg(ground)
            .motion(design::ripples(ink, design::changes()))
            .children(icon);
        strip = strip.place(
            format!("asks-card-{}", ask.id),
            crate::aloud(&ask.title),
            card,
        );
    }
    div().flex_none().w(spread.across()).child(strip)
}

fn laid<V: 'static>(shown: Asks<'_>, hears: Asked<V>, look: &Look, cx: &mut Context<V>) -> Div {
    let mut ages = shown.ages.into_iter();
    let lines: Vec<_> = (shown.asks.iter().enumerate())
        .map(|(at, ask)| line((at, ask, ages.next()), hears, look, cx))
        .collect();
    div().flex().flex_col().pb(space::SM).children(lines)
}

fn line<V: 'static>(
    (at, ask, age): (usize, &Ask, Option<AnyElement>),
    hears: Asked<V>,
    look: &Look,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let place = design::capital(&ask.place);
    let open = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
        (hears.pressed)(view, Pressed::Answer(at), cx);
    });
    let card = div()
        .flex_none()
        .w(sizes.card().wide)
        .h(sizes.card_tall)
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.warning_soft)
        .child(design::icon(ask.icon, rem(14.)).text_color(theme.warning));
    let title = div()
        .text_type(sizes.title)
        .font_weight(sizes.title_weight)
        .child(ask.title.clone());
    let title = sizes.lines(title, sizes.title_lines);
    let waits = design::wraps(div(), ladder)
        .flex()
        .min_w_0()
        .gap(space::XS)
        .text_type(sizes.small)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.warning)
        .child(
            design::one_line(div(), ladder)
                .min_w_0()
                .child(format!("{place},")),
        )
        .children(age);
    let words = design::beside(div())
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(title)
        .child(waits);
    let raised = theme.surface;
    let line = design::wraps(div(), ladder)
        .id(line_id(&ask.id))
        .motion(design::slides())
        .flex()
        .items_center()
        .gap(rem(12.))
        .px(rem(sizes.side))
        .py(sizes.above)
        .hover(move |style| style.bg(raised))
        .child(card)
        .child(words)
        .child(design::chevron(ladder, theme));
    design::pressed_row(line, ladder)
        .when_some(ask.answers.clone(), |line, address| line.resource(address))
        .role(Role::Button)
        .aria_label(says!(
            format!("Answer {}", crate::aloud(&ask.title)),
            format!("{}에 답하기", crate::aloud(&ask.title))
        ))
        .aria_description(place)
        .focusable()
        .on_click(open)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> Vec<String> {
        ["a", "b", "c"].map(str::to_owned).to_vec()
    }

    #[test]
    fn a_hand_tells_the_card_under_it_and_a_press_on_the_one_told_answers_it() {
        let mut hand = AskedHand::default();
        assert_eq!(hand.place(ids()), 0);
        assert_eq!(hand.heard(Hand::Over(Some(2)), &ids()), Some(Pressed::Told));
        assert_eq!(hand.place(ids()), 2);
        assert_eq!(hand.heard(Hand::Over(None), &ids()), Some(Pressed::Told));
        assert_eq!(hand.place(ids()), 2);
        assert_eq!(hand.heard(Hand::Over(None), &ids()), None);
        assert_eq!(hand.heard(Hand::Pressed(1), &ids()), Some(Pressed::Told));
        assert_eq!(
            hand.heard(Hand::Pressed(1), &ids()),
            Some(Pressed::Answer(1))
        );
    }

    #[test]
    fn the_words_keep_the_room_they_had_from_when_a_hand_comes_until_it_goes() {
        let mut hand = AskedHand::default();
        let lines = |hand: &AskedHand| {
            let rooms = [Words::Title, Words::Said].map(|words| hand.keeps(words));
            rooms.map(|room| room.map(|room| room.lines))
        };
        hand.stands(Words::Title, px(48.), px(24.));
        hand.stands(Words::Said, px(0.), px(22.));
        assert_eq!(lines(&hand), [None, None], "no hand is on the cards");
        hand.heard(Hand::Over(Some(1)), &ids());
        hand.stands(Words::Said, px(66.), px(22.));
        hand.heard(Hand::Over(Some(2)), &ids());
        assert_eq!(lines(&hand), [Some(2), Some(1)]);
        hand.heard(Hand::Over(None), &ids());
        assert_eq!(lines(&hand), [None, None]);
        hand.heard(Hand::Over(Some(0)), &ids());
        assert_eq!(lines(&hand), [Some(2), Some(3)]);
        hand.let_go();
        assert_eq!(lines(&hand), [None, None]);
    }

    #[test]
    fn once_the_one_told_is_answered_the_first_is_told() {
        let mut hand = AskedHand::default();
        hand.heard(Hand::Settled(1), &ids());
        assert_eq!(hand.place(["a", "c"]), 0);
        assert_eq!(hand.heard(Hand::Over(Some(7)), &ids()), None);
    }
}
