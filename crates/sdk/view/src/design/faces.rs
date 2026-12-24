//! An account's face, drawn in one place for every view: its picture, or what stands for it
//! where it has none. A person wears the pattern of their name, an agent the duck and a program
//! its letter on a square, and an agent that no longer acts wears its own faded.
use super::stirring::awake;
use super::{Face, fonts, initial, pattern, rem, space};
use crate::faces::{Known, Picture, Wearer};
use crate::prelude::*;
use crate::{Div, FontWeight, Image, Img, Rems, Stateful};
use gpui::Rgba;
use identity_contract::{Being, Standing};
use std::sync::Arc;

const DISC: f32 = 0.5;

const NOT_ACTING: f32 = 0.5;

pub const NAME_TAG_H: Rems = rem(12.);

/// `wearer`'s face at `size` (a [`Face`]: a ladder's rung, or a side alone). A picture still on
/// its way, and an account whose name or being is not read yet, leave the plain ground, so
/// nothing stands in for a face that is about to come. An account no one can say the kind of
/// wears its name's first letter in grey, which claims neither a person nor an agent.
pub fn face(wearer: Wearer, size: impl Into<Face>, theme: &Theme) -> Div {
    let size = size.into();
    let size = match (wearer.being, size.corner) {
        (Known::Is(Being::Program), None) => size.boxed(Rems(0.)),
        _ => size,
    };
    let face = match &wearer.picture {
        Picture::Drawn(picture) => {
            ground(size, theme.surface_raised).child(portrait(picture, &wearer, size, theme))
        }
        Picture::Unset => stand_in(wearer.being, &wearer.name, size, theme),
        Picture::Coming => ground(size, theme.surface_raised),
    };
    face.when(!acts(wearer.being), |face| face.opacity(NOT_ACTING))
}

pub(super) fn portrait(picture: &Arc<Image>, wearer: &Wearer, size: Face, theme: &Theme) -> Img {
    let (being, name, theme) = (wearer.being, wearer.name.clone(), *theme);
    let fallback = move || stand_in(being, &name, size, &theme).into_any_element();
    cornered(img(Arc::clone(picture)), size)
        .size_full()
        .object_fit(ObjectFit::Cover)
        .with_fallback(fallback)
}

/// The first letter of a name in grey: nobody's face, for words that name no account.
pub fn initialed(words: &str, size: impl Into<Face>, theme: &Theme) -> Div {
    lettered(words, size.into(), theme.surface_raised, theme.muted)
}

pub fn name_tag(
    id: impl Into<ElementId>,
    name: &str,
    words: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(NAME_TAG_H)
        .px(space::XS)
        .rounded_sm()
        .bg(tone(::design::ink(name)))
        .text_color(gpui::white())
        .text_size(rem(10.))
        .line_height(NAME_TAG_H)
        .font_weight(FontWeight::MEDIUM)
        .child(div().truncate().child(words.into()))
}

fn stand_in(being: Known, name: &str, size: Face, theme: &Theme) -> Div {
    if name.trim().is_empty() {
        return ground(size, theme.surface_raised);
    }
    match being {
        Known::Coming => ground(size, theme.surface_raised),
        Known::Unsaid => initialed(name, size, theme),
        Known::Is(Being::Person) => patterned(name, size),
        Known::Is(Being::Agent { .. }) => ground(size, paper()).child(awake(size)),
        Known::Is(Being::Program) => initialed(name, size, theme).font_family(fonts::FAMILY_MONO),
    }
}

fn patterned(name: &str, size: Face) -> Div {
    let corner = (size.corner).map_or(DISC, |radius| radius.0 / size.side.0);
    let drawn = pattern(name, corner);
    let [ink, pale] = [drawn.ink, drawn.ground].map(tone);
    let shapes = svg()
        .data(drawn.shapes.as_bytes())
        .size_full()
        .text_color(ink);
    ground(size, pale).child(shapes)
}

pub(super) fn paper() -> Hsla {
    tone(::design::duck::PAPER)
}

pub(super) fn acts(being: Known) -> bool {
    match being {
        Known::Is(Being::Agent { standing }) => standing == Standing::Active,
        _ => true,
    }
}

pub(super) fn wears_the_duck(wearer: &Wearer) -> bool {
    let is_an_agent = matches!(wearer.being, Known::Is(Being::Agent { .. }));
    let is_named = !wearer.name.trim().is_empty();
    is_an_agent && is_named && wearer.picture == Picture::Unset
}

fn tone([r, g, b, a]: ::design::Color) -> Hsla {
    Hsla::from(Rgba { r, g, b, a })
}

fn lettered(name: &str, size: Face, fill: Hsla, ink: Hsla) -> Div {
    ground(size, fill)
        .text_color(ink)
        .text_type(size.text)
        .when_some(size.weight, |face, weight| face.font_weight(weight))
        .child(initial(name))
}

pub(super) fn ground(size: Face, fill: Hsla) -> Div {
    cornered(div(), size)
        .size(size.side)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(fill)
}

pub(super) fn cornered<E: Styled>(element: E, size: Face) -> E {
    match size.corner {
        Some(radius) => element.rounded(radius),
        None => element.rounded_full(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::TOUCH;
    use crate::wire::{Node, SvgSource};

    const AGENT: Being = Being::Agent {
        standing: Standing::Active,
    };

    fn drawn(being: Being, name: &str, picture: Picture) -> Node {
        lowered(Wearer::new(being, name.to_owned(), picture))
    }

    fn lowered(wearer: Wearer) -> Node {
        let theme = Theme::light();
        let (node, _, _) =
            crate::testing::lower(|_: &mut Context<()>| face(wearer, TOUCH.avatar, &theme));
        node
    }

    fn drawn_as(being: Known) -> Node {
        lowered(Wearer {
            being,
            name: "ada".into(),
            picture: Picture::Unset,
        })
    }

    fn words(node: &Node) -> Vec<String> {
        let own = match node {
            Node::Text(text) => Some(text.content.clone()),
            _ => None,
        };
        own.into_iter()
            .chain(node.children().iter().flat_map(words))
            .collect()
    }

    fn pattern_of(node: &Node) -> Option<u64> {
        node.children().iter().find_map(|child| match child {
            Node::Svg {
                source: SvgSource::Data { hash, .. },
                ..
            } => Some(*hash),
            _ => None,
        })
    }

    fn photo() -> Picture {
        let bytes = vec![0x89, b'P', b'N', b'G'];
        let image = crate::Image::from_bytes(crate::ImageFormat::Png, bytes);
        Picture::Drawn(Arc::new(image))
    }

    #[test]
    fn a_person_with_no_picture_wears_the_pattern_of_their_name() {
        let ada = drawn(Being::Person, "Ada", Picture::Unset);
        let bea = drawn(Being::Person, "Bea", Picture::Unset);
        assert!(words(&ada).is_empty());
        assert!(pattern_of(&ada).is_some());
        assert_ne!(pattern_of(&ada), pattern_of(&bea));
    }

    #[test]
    fn a_program_keeps_its_letter_and_every_agent_with_no_picture_wears_one_duck() {
        let program = drawn(Being::Program, "tech", Picture::Unset);
        assert_eq!(words(&program), ["T"]);
        assert_eq!(pattern_of(&program), None);
        let ducks = ["tech", "ada"].map(|name| drawn(AGENT, name, Picture::Unset));
        assert_eq!(ducks[0], ducks[1]);
        assert!(words(&ducks[0]).is_empty());
        assert!(matches!(ducks[0].children(), [Node::Image { .. }]));
    }

    #[test]
    fn words_that_name_no_account_are_drawn_as_their_first_letter() {
        let theme = Theme::light();
        let (node, _, _) =
            crate::testing::lower(|_: &mut Context<()>| initialed("tech", TOUCH.avatar, &theme));
        assert_eq!(words(&node), ["T"]);
        assert_eq!(pattern_of(&node), None);
    }

    #[test]
    fn nothing_stands_in_while_a_face_is_on_its_way() {
        let coming = drawn(Being::Person, "Ada", Picture::Coming);
        let unnamed = drawn(Being::Person, " ", Picture::Unset);
        let not_read = drawn_as(Known::Coming);
        for node in [coming, unnamed, not_read] {
            assert!(node.children().is_empty(), "{node:?}");
        }
    }

    #[test]
    fn an_account_no_one_can_say_the_nature_of_wears_its_letter() {
        let node = drawn_as(Known::Unsaid);
        assert_eq!(words(&node), ["A"]);
        assert_eq!(pattern_of(&node), None);
    }

    #[test]
    fn an_agent_that_no_longer_acts_wears_its_own_face_faded() {
        let theme = Theme::light();
        let opacity = |standing, picture| {
            let wearer = Wearer::new(Being::Agent { standing }, "tech", picture);
            let (node, styles, _) =
                crate::testing::lower(|_: &mut Context<()>| face(wearer, TOUCH.avatar, &theme));
            styles[node.style().expect("a styled face")].opacity
        };
        assert_eq!(opacity(Standing::Active, Picture::Unset), None);
        for standing in [Standing::Suspended, Standing::Revoked] {
            assert_eq!(opacity(standing, Picture::Unset), Some(NOT_ACTING));
            assert_eq!(opacity(standing, photo()), Some(NOT_ACTING));
        }
    }

    #[test]
    fn a_picture_is_drawn_in_place_of_the_pattern() {
        let node = drawn(Being::Person, "Ada", photo());
        assert_eq!(pattern_of(&node), None);
        assert!(matches!(node.children(), [Node::Image { .. }]), "{node:?}");
    }
}
