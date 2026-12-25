//! The parts a list of what agents do is drawn with, whichever view keeps the list: its sizes under a
//! finger, in a pane beside another and across a window, the head of a section, and the card that
//! holds the tool in an agent's hand.
use view::design::{Ladder, Type, Whole, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

/// What a list is drawn with, the same for every part of it.
#[derive(Clone, Copy)]
pub struct Look {
    pub sizes: Sizes,
    pub ladder: Ladder,
    pub theme: Theme,
}

const WIDE_FROM: f32 = 640.;

const AT_A_FACE: usize = 3;
const CARD_AT_A_FACE: (f64, f64) = (16., 20.);
const LINE: f64 = 1.5;
const APART: f64 = 5.;

pub fn is_wide(across: f32) -> bool {
    across >= WIDE_FROM
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub touch: bool,
    pub narrow: bool,
    pub wide: bool,
    pub side: f64,
    pub above: Rems,
    pub face: Rems,
    pub heading: Type,
    pub section: Type,
    pub title: Type,
    pub title_lines: usize,
    pub now: Type,
    pub small: Type,
    pub picked_title: Type,
    pub picked_now: Type,
    pub answer: (Rems, Rems),
    card: f64,
}

impl Sizes {
    pub fn of(ladder: &Ladder, wide: bool) -> Self {
        let window = Self {
            touch: false,
            narrow: ladder.narrow,
            wide,
            side: 20.,
            above: rem(10.),
            face: rem(32.),
            heading: Type::lined(18., 24.),
            section: Type::lined(15., 20.),
            title: Type::lined(14., 20.),
            title_lines: 3,
            now: Type::lined(12., 17.),
            small: Type::lined(12., 16.),
            picked_title: Type::lined(16., 22.),
            picked_now: Type::lined(13., 20.),
            answer: (rem(84.), rem(30.)),
            card: 24.,
        };
        match (ladder.touch, wide) {
            (true, _) => Self {
                touch: true,
                side: 16.,
                above: rem(12.),
                face: rem(36.),
                heading: Type::lined(20., 26.),
                section: Type::lined(17., 22.),
                title: Type::lined(16., 22.),
                now: Type::lined(14., 20.),
                small: Type::lined(13., 18.),
                picked_title: Type::lined(17., 24.),
                picked_now: Type::lined(15., 22.),
                answer: (rem(104.), rem(44.)),
                card: 26.,
                ..window
            },
            (false, true) => Self {
                side: 24.,
                title: Type::lined(15., 21.),
                title_lines: 2,
                now: Type::lined(13., 19.),
                ..window
            },
            (false, false) => window,
        }
    }

    pub fn card(&self) -> Whole {
        Whole {
            wide: rem(self.card),
            apart: rem(4.),
        }
    }

    pub fn cards_room(&self, across: Rems, cards: usize) -> Rems {
        let across = across.0 - rem(2. * self.side).0;
        let beside = match self.narrow {
            true => across,
            false => across - self.answer.0.0 - rem(16.).0,
        };
        let whole = self.card();
        let every = (whole.wide.0 + whole.apart.0) * cards as f32 - whole.apart.0;
        Rems(beside.min(every).max(whole.wide.0))
    }

    pub fn lines(&self, words: Div, most: usize) -> Div {
        match self.narrow {
            true => words,
            false => words.line_clamp(most),
        }
    }
}

pub fn section_head(id: &str, said: String, more: Option<String>, look: &Look) -> Stateful<Div> {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let more = more.map(|more| {
        design::one_line(div(), ladder)
            .min_w_0()
            .text_type(sizes.small)
            .text_color(theme.muted)
            .child(more)
    });
    let head = div()
        .id(format!("section-{id}"))
        .flex_none()
        .motion(design::slides())
        .mt(space::SM)
        .border_t_1()
        .border_color(theme.border)
        .px(rem(sizes.side))
        .pt(rem(16.))
        .pb(space::SM)
        .flex()
        .items_baseline()
        .gap(space::SM)
        .role(Role::Heading)
        .aria_level(2);
    design::wraps(head, ladder)
        .child(
            div()
                .when(!sizes.narrow, Styled::flex_none)
                .min_w_0()
                .text_type(sizes.section)
                .font_weight(FontWeight::SEMIBOLD)
                .child(said),
        )
        .children(more)
}

pub fn tool_card(
    icon: &str,
    (wide, tall): (f64, f64),
    glyph: Rems,
    is_first: bool,
    theme: &Theme,
) -> Div {
    let (ground, ink) = match is_first {
        true => (theme.agent, theme.background),
        false => (theme.agent_soft, theme.agent),
    };
    div()
        .flex_none()
        .w(rem(wide))
        .h(rem(tall))
        .flex()
        .items_center()
        .justify_center()
        .bg(ground)
        .child(design::icon(icon, glyph).text_color(ink))
}

pub fn at_the_face(icons: &[&str], theme: &Theme) -> Div {
    let drawn = icons.len().min(AT_A_FACE);
    let cards = icons[..drawn]
        .iter()
        .enumerate()
        .rev()
        .map(|(place, icon)| {
            let held = tool_card(icon, CARD_AT_A_FACE, rem(10.), place == 0, theme);
            div()
                .absolute()
                .right(rem(APART * place as f64 - 4. - LINE))
                .bottom(rem(-6. - LINE))
                .p(rem(LINE))
                .bg(theme.background)
                .child(held)
        });
    div().absolute().inset_0().children(cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cards_have_what_a_phone_leaves_beside_the_button_and_never_more_than_they_fill() {
        let phone = Sizes::of(&design::TOUCH, false);
        let many = phone.cards_room(rem(390.), 40);
        assert!((many.0 - rem(238.).0).abs() < 1e-4, "{many:?}");
        let two = phone.cards_room(rem(390.), 2);
        assert!((two.0 - rem(56.).0).abs() < 1e-4, "{two:?}");
    }

    #[test]
    fn the_cards_have_the_whole_width_where_the_button_goes_under_them() {
        let narrow = Ladder {
            narrow: true,
            ..design::TOUCH
        };
        let many = Sizes::of(&narrow, false).cards_room(rem(125.), 40);
        assert!((many.0 - rem(93.).0).abs() < 1e-4, "{many:?}");
    }
}
