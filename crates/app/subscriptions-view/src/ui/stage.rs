//! An agent at work: who it is, the thing picked of those it is at, and a card for each of them that
//! holds the tool in its hand. The cards stand in a row a hand goes over, or are laid out, each at the
//! head of its own line.
use harness_contract::ToolKind;
use view::accounts::Principal;
use view::design::{Hand, rem, space};
use view::motion::{Motion, Moves};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, relative};
use working_view::{Busy, Doing, On, Work};

use super::measures::{CARD_LAID, CARD_RISES, CARD_TALL, CARDS_APART, UNDER_THE_CARDS};
use super::{Came, Look, opens, rolled};
use crate::Now;

const ICON: view::Rems = rem(14.);
const ROLLS_IN: view::Rems = rem(16.);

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
                        words.child(self.many_hands(&hands, look, cx).mt(rem(8. + CARD_RISES)))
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
        let words = |said: String| {
            div()
                .text_type(look.measures.title)
                .font_weight(FontWeight::MEDIUM)
                .line_clamp(2)
                .child(said)
        };
        let titles = hands.works.iter().map(|(work, _)| title(work));
        let room = titles.clone().map(words).collect();
        let (work, _) = &hands.works[hands.place];
        let now = title(work);
        let was = self.titles.row(agent, now.clone(), cx);
        let was = was.map(|moved| (words(moved.from), moved.times));
        let picked = div()
            .id(format!("now-title-{agent}"))
            .min_w_0()
            .role(Role::Group)
            .aria_label(now.clone())
            .child(rolled(room, was, words(now)));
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
        let card = self.card(work, doing, true, look, cx);
        let card = card.flex_none().w(rem(measures.card)).h(rem(CARD_TALL));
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
            .w(rem(measures.hands(1)));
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
        } = look;
        let agent = hands.agent;
        let count = hands.works.len();
        let over = self.hands.get(&agent).map(|held| held.over.clone());
        let over = over.unwrap_or_default();
        let who = self.accounts.names().spoken(&Principal::Account(agent));
        let on_hand = cx.listener(move |view, hand: &Hand, _, cx| {
            view.hand_on_work(agent, *hand, cx);
        });
        let label = format!("What {who} is at");
        let strip = format!("now-strip-{agent}");
        let mut strip = design::under_hand(strip, label, &over, ladder, theme, on_hand)
            .gap(rem(CARDS_APART))
            .wide(rem(measures.card))
            .at(Some(hands.place));
        for (place, (work, doing)) in hands.works.iter().enumerate() {
            let is_picked = place == hands.place;
            let rises = f64::from(design::rises(place, Some(hands.place))) * CARD_RISES;
            let card = self
                .card(work, doing, is_picked, look, cx)
                .relative()
                .top(rem(-rises))
                .w_full()
                .h(rem(CARD_TALL));
            let id = format!("now-hand-{}", work.conversation);
            strip = strip.place(id, card_name(work, doing), card);
        }
        let middle = measures.middle_of(hands.place, count);
        let (_, doing) = &hands.works[hands.place];
        let eased = || design::eases(design::CHANGE);
        let said = div()
            .w_full()
            .h(rem(UNDER_THE_CARDS))
            .flex()
            .items_center()
            .child(along(middle).id("before").motion(eased()))
            .child(self.does(agent, doing, look).flex_none().max_w_full())
            .child(along(1. - middle).id("after").motion(eased()));
        let most = match measures.is_narrow {
            true => relative(1.),
            false => relative(0.5),
        };
        let hands = div()
            .flex()
            .flex_col()
            .w(rem(measures.hands(count)))
            .max_w(most);
        let hands = match measures.is_narrow {
            true => hands.items_start(),
            false => hands.items_end(),
        };
        hands.child(strip).child(said)
    }

    fn laid_out(&self, hands: &Hands<'_>, look: &Look, cx: &mut Context<Self>) -> Div {
        let Look {
            theme,
            ladder,
            measures,
        } = look;
        let hovered = theme.surface;
        let lines = hands
            .works
            .iter()
            .enumerate()
            .map(|(place, (work, doing))| {
                let is_picked = place == hands.place;
                let card = self
                    .card(work, doing, is_picked, look, cx)
                    .flex_none()
                    .size(rem(CARD_LAID))
                    .mt(rem(-1.));
                let turn = hands.is_moved.then_some(place);
                let does = small_words(doing, look).flex_none();
                let words = div()
                    .min_w_0()
                    .text_type(measures.laid)
                    .line_clamp(2)
                    .child(title(work));
                let words = match measures.is_narrow {
                    true => div().flex_col().child(words).child(does),
                    false => div().items_end().gap(space::BLOCK).child(words).child(does),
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
                    .aria_label(card_name(work, doing))
                    .child(card)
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
            });
        let lines: Vec<_> = lines.collect();
        div().flex().flex_col().mt(space::XXS).children(lines)
    }

    fn card(
        &self,
        work: &Work,
        doing: &Doing,
        is_picked: bool,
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
            .child(held)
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
