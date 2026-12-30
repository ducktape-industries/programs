//! A frame whose motion the host would not play fails here (`view-wire`'s README): one that repeats or follows
//! a voice and would lay the pane out again, which the host rests, one that eases a length between two
//! units, which have nothing between them, so the host jumps from the first to the second, and one that
//! folds to a part of the height it folds to.

use crate::wire::{ElementIdWire, Live, Node, Pose, StyleId, Styles, TooltipResponse};
use gpui::{AbsoluteLength, DefiniteLength, Fill, Hsla, Length, Refineable as _, StyleRefinement};
use std::collections::{HashMap, HashSet};

/// Where a node stands as the host follows it from one frame to the next: its path, or its path in the
/// nearest node that holds it by a name (`Moves::name`).
type Followed = (Option<String>, Vec<ElementIdWire>);

/// The lengths each node that eases asked for, by where it stands.
pub(crate) type EasedLengths = HashMap<Followed, Lengths>;

type Lengths = [(&'static str, Option<Length>); 20];

#[derive(Default)]
struct Eased {
    lengths: EasedLengths,
    names: HashMap<String, usize>,
}

pub(crate) fn eased_lengths(root: Option<&Node>, styles: &Styles) -> EasedLengths {
    let mut eased = Eased::default();
    if let Some(root) = root {
        eased.gather(root, styles, &mut Vec::new(), None);
    }
    let Eased { mut lengths, names } = eased;
    lengths.retain(|(name, _), _| name.as_ref().is_none_or(|name| names[name] == 1));
    lengths
}

impl Eased {
    fn gather(
        &mut self,
        node: &Node,
        styles: &Styles,
        path: &mut Vec<ElementIdWire>,
        held_by: Option<(&str, usize)>,
    ) {
        let id = node.identity().cloned();
        let is_named = id.is_some();
        path.extend(id);
        let motion = (node.interactivity()).and_then(|interactivity| interactivity.motion.as_ref());
        let moves = motion.and_then(|motion| motion.moves.as_ref());
        let name = moves.and_then(|moves| moves.name.as_deref());
        let name = name.filter(|_| is_named);
        if let Some(name) = name {
            *self.names.entry(name.to_owned()).or_default() += 1;
        }
        let held_by = name.map(|name| (name, path.len())).or(held_by);
        let eases = motion.is_some_and(|motion| motion.change.is_some());
        let look = node.style().and_then(|id| styles.get(id));
        if let (true, true, Some(look)) = (is_named, eases, look) {
            self.lengths.insert((None, path.clone()), lengths(look));
            if let Some((name, holds)) = held_by {
                let by_name = (Some(name.to_owned()), path[holds..].to_vec());
                self.lengths.insert(by_name, lengths(look));
            }
        }
        for child in node.children() {
            self.gather(child, styles, path, held_by);
        }
        if is_named {
            path.pop();
        }
    }
}

pub(crate) fn assert_lengths_ease(was: &EasedLengths, now: &EasedLengths) {
    for (node, to) in now {
        let Some(from) = was.get(node) else {
            continue;
        };
        for ((name, from), (_, to)) in from.iter().zip(to) {
            let (Some(from), Some(to)) = (*from, *to) else {
                continue;
            };
            assert!(
                has_an_in_between(from, to),
                "the {name} of {node:?} eases from {from:?} to {to:?}, and nothing is between two \
                 units: the host jumps from one to the other, so tell both in one (README, \"What moves, \
                 and when it rests\")"
            );
        }
    }
}

fn lengths(look: &StyleRefinement) -> Lengths {
    let definite = |length: Option<DefiniteLength>| length.map(Length::Definite);
    [
        ("top", look.inset.top),
        ("right", look.inset.right),
        ("bottom", look.inset.bottom),
        ("left", look.inset.left),
        ("width", look.size.width),
        ("height", look.size.height),
        ("least width", look.min_size.width),
        ("least height", look.min_size.height),
        ("most width", look.max_size.width),
        ("most height", look.max_size.height),
        ("margin over", look.margin.top),
        ("margin on the right", look.margin.right),
        ("margin under", look.margin.bottom),
        ("margin on the left", look.margin.left),
        ("padding over", definite(look.padding.top)),
        ("padding on the right", definite(look.padding.right)),
        ("padding under", definite(look.padding.bottom)),
        ("padding on the left", definite(look.padding.left)),
        ("gap across", definite(look.gap.width)),
        ("gap down", definite(look.gap.height)),
    ]
}

fn has_an_in_between(from: Length, to: Length) -> bool {
    let (Length::Definite(from), Length::Definite(to)) = (from, to) else {
        return true;
    };
    match (from, to) {
        (DefiniteLength::Fraction(_), DefiniteLength::Fraction(_)) => true,
        (DefiniteLength::Absolute(from), DefiniteLength::Absolute(to)) => {
            is_nothing(from) || is_nothing(to) || in_pixels(from) == in_pixels(to)
        }
        (DefiniteLength::Absolute(_), DefiniteLength::Fraction(_))
        | (DefiniteLength::Fraction(_), DefiniteLength::Absolute(_)) => false,
    }
}

fn is_nothing(length: AbsoluteLength) -> bool {
    match length {
        AbsoluteLength::Pixels(pixels) => f32::from(pixels) == 0.,
        AbsoluteLength::Rems(rems) => rems.0 == 0.,
    }
}

fn in_pixels(length: AbsoluteLength) -> bool {
    matches!(length, AbsoluteLength::Pixels(_))
}

pub(crate) fn assert_frame_repeats_paint(
    root: Option<&Node>,
    tooltips: &[TooltipResponse],
    styles: &Styles,
) {
    let tooltips = tooltips
        .iter()
        .filter_map(|response| response.content.as_deref());
    for tree in root.into_iter().chain(tooltips) {
        assert_repeats_paint(tree, styles);
        assert_folds_whole(tree, styles);
    }
}

/// The host stands what folds (`wire::Motion::height`) in a frame as tall as itself, so a part of its
/// holder's height is a part of its own there: none as it is first drawn, and less at every draw after.
fn assert_folds_whole(tree: &Node, styles: &Styles) {
    let folds = (tree.interactivity())
        .and_then(|interactivity| interactivity.motion.as_ref())
        .is_some_and(|motion| motion.height.is_some());
    let look = tree.style().and_then(|id| styles.get(id));
    if let Some(look) = look.filter(|_| folds) {
        let is_a_part = |height: Option<Length>| match height {
            Some(Length::Definite(DefiniteLength::Fraction(part))) => part < 1.,
            _ => false,
        };
        assert!(
            !is_a_part(look.size.height) & !is_a_part(look.max_size.height),
            "\"{}\" folds to its own height and takes no part of its holder's: cap a box around it",
            tree.key().unwrap_or_default()
        );
    }
    for child in tree.children() {
        assert_folds_whole(child, styles);
    }
}

pub fn assert_repeats_paint(tree: &Node, styles: &Styles) {
    let motion = tree
        .interactivity()
        .and_then(|interactivity| interactivity.motion.as_ref());
    let key = tree.key().unwrap_or_default();
    let repeats = motion.and_then(|motion| motion.repeat.as_ref());
    if repeats.is_some_and(|repeats| repeats.light.is_some()) {
        let words = tree
            .children()
            .iter()
            .any(|child| matches!(child, Node::Text(_)));
        assert!(
            words,
            "the light of \"{key}\" has no words of its own to go over"
        );
    }
    let follows = motion.and_then(|motion| motion.follows.as_ref());
    let heard = follows.filter(|follows| follows.voice.is_some() | follows.plays.is_some());
    let poses = (repeats.map(|repeats| &repeats.pose).into_iter())
        .chain(heard.map(|follows| &follows.pose));
    for pose in poses {
        if let Err(why) = paints(tree.style(), pose, styles) {
            panic!("the host rests the repeating motion of \"{key}\": {why}");
        }
    }
    for child in tree.children() {
        assert_repeats_paint(child, styles);
    }
}

/// The answers the host played: one that joins (`Enter::joining`) plays only in what was drawn before
/// it, and one that came together with what holds it is never seen.
#[derive(Default)]
pub(crate) struct Played {
    stood: HashSet<Vec<ElementIdWire>>,
    unseen: HashSet<Vec<ElementIdWire>>,
}

impl Played {
    pub(crate) fn frame(&mut self, root: Option<&Node>, styles: &Styles) {
        let was = std::mem::take(self);
        let Some(root) = root else {
            return;
        };
        walk(root, &mut Vec::new(), &mut |node, path| {
            if node.identity().is_none() {
                return;
            }
            self.stood.insert(path.to_vec());
            if !(joins(node) & answer(node, styles).is_some()) {
                return;
            }
            let is_unseen = match was.stood.contains(path) {
                true => was.unseen.contains(path),
                false => {
                    let holder = &path[..path.len() - 1];
                    let is_held = holder.is_empty() | was.stood.contains(holder);
                    was.stood.is_empty() | !is_held
                }
            };
            if is_unseen {
                self.unseen.insert(path.to_vec());
            }
        });
    }

    pub(crate) fn answers<'a>(&self, root: &'a Node, styles: &Styles) -> Vec<(u64, &'a str)> {
        let mut answers = Vec::new();
        walk(root, &mut Vec::new(), &mut |node, path| {
            let is_unseen = node.identity().is_some() & self.unseen.contains(path);
            answers.extend(answer(node, styles).filter(|_| !is_unseen));
        });
        answers
    }
}

fn walk<'a>(
    node: &'a Node,
    path: &mut Vec<ElementIdWire>,
    visit: &mut impl FnMut(&'a Node, &[ElementIdWire]),
) {
    let id = node.identity().cloned();
    let is_named = id.is_some();
    path.extend(id);
    visit(node, path);
    for child in node.children() {
        walk(child, path, visit);
    }
    if is_named {
        path.pop();
    }
}

fn joins(node: &Node) -> bool {
    let motion = (node.interactivity()).and_then(|interactivity| interactivity.motion.as_ref());
    let enter = motion.and_then(|motion| motion.enter.as_ref());
    enter.is_some_and(|enter| enter.joining)
}

fn answer<'a>(node: &'a Node, styles: &Styles) -> Option<(u64, &'a str)> {
    let ElementIdWire::NamedInteger(_, times) = node.identity()? else {
        return None;
    };
    let status = node.interactivity()?;
    let leaves = status.motion.as_ref()?.enter.as_ref()?;
    let is_told = status.aria.live == Some(Live::Polite);
    let is_gone_at_rest = styles[node.style()?].opacity == Some(0.);
    let stands_first = leaves.timing.delay_ms > 0;
    let said = status.aria.label.as_deref()?;
    let is_answer = is_told && is_gone_at_rest && stands_first;
    is_answer.then_some((*times, said))
}

fn paints(own: Option<StyleId>, pose: &Pose, styles: &Styles) -> Result<(), &'static str> {
    let style = |id: Option<StyleId>| id.and_then(|id| styles.get(id)).cloned();
    let from = style(own).unwrap_or_default();
    let mut to = from.clone();
    to.refine(&style(pose.style).unwrap_or_default());
    if painted_as(&to, &from) != from {
        return Err("only opacity, a solid colour and a place change without a layout");
    }
    let colors = [
        (solid(&from.background), solid(&to.background)),
        (from.border_color, to.border_color),
        (from.text.color, to.text.color),
    ];
    let unset = |from: Option<Hsla>| from.is_none_or(|from| from.a == 0.);
    if from.background != to.background && solid(&to.background).is_none() {
        return Err("a background changes between solid colours");
    }
    if colors
        .into_iter()
        .any(|(from, to)| from != to && unset(from))
    {
        return Err("a colour changes from one the node itself sets, not fully transparent");
    }
    let alike = |a: Hsla, b: Hsla| (a.h, a.s, a.l) == (b.h, b.s, b.l);
    let own = colors
        .into_iter()
        .filter_map(|(from, to)| from.zip(to))
        .collect::<Vec<_>>();
    let mut changing = own.iter().filter(|(from, to)| from != to);
    if changing.any(|one| {
        own.iter()
            .any(|other| alike(one.0, other.0) && one != other)
    }) {
        return Err("two of the node's own colours start alike and end apart");
    }
    let sides = [
        (from.inset.left, to.inset.left, from.size.width),
        (from.inset.top, to.inset.top, from.size.height),
    ];
    if sides
        .into_iter()
        .any(|(from, to, side)| from != to && !of_its_own_side(from, to, side))
    {
        return Err("a place changes by a fraction, on a node whose own side is one");
    }
    Ok(())
}

fn painted_as(to: &StyleRefinement, from: &StyleRefinement) -> StyleRefinement {
    let mut to = to.clone();
    to.opacity = from.opacity;
    to.background = from.background.clone();
    to.border_color = from.border_color;
    to.text.color = from.text.color;
    to.inset.left = from.inset.left;
    to.inset.top = from.inset.top;
    to
}

fn solid(fill: &Option<Fill>) -> Option<Hsla> {
    match fill {
        Some(Fill::Color(background)) => background.as_solid(),
        None => None,
    }
}

fn of_its_own_side(from: Option<Length>, to: Option<Length>, side: Option<Length>) -> bool {
    let fraction = |length: Option<Length>| match length {
        Some(Length::Definite(DefiniteLength::Fraction(share))) => Some(share),
        _ => None,
    };
    let sided = fraction(side).is_some_and(|side| side > 0.);
    sided && fraction(from).is_some() && fraction(to).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::View;
    use crate::methods::LiveTrack;
    use crate::motion::{Follows, Motion, Pose, Repeat};
    use crate::prelude::*;
    use crate::testing::{TestAppContext, lower};
    use serde::{Deserialize, Serialize};

    fn held(build: impl FnOnce() -> AnyElement) {
        let (tree, styles, _) = lower::<(), _>(|_| build());
        assert_repeats_paint(&tree, &styles);
    }

    fn repeats(style: StyleRefinement) -> Motion {
        Motion {
            repeat: Some(Repeat {
                pose: Pose {
                    style: Some(style),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn every_repeating_motion_of_the_design_paints() {
        let theme = crate::Theme::light();
        held(|| div().motion(crate::design::pulses()).into_any_element());
        held(|| div().motion(crate::design::turns()).into_any_element());
        held(|| crate::design::spinner("turning", "Loading", &theme).into_any_element());
        held(|| crate::design::dots("dots", "Loading", &theme).into_any_element());
        held(|| crate::design::dots_toned("dots", "Loading", theme.foreground).into_any_element());
        held(|| crate::design::top_bar("bar", "Loading", &theme).into_any_element());
        held(|| {
            crate::design::gleams(
                div().id("working").child("At work"),
                theme.foreground,
                &theme,
            )
            .into_any_element()
        });
    }

    fn eased_between(from: impl Into<Length>, to: impl Into<Length>) {
        let [from, to] = [from.into(), to.into()].map(|inset| {
            let ground = move || {
                let ground = div().id("ground").absolute().inset(inset);
                ground.motion(crate::design::changes()).into_any_element()
            };
            let (tree, styles, _) = lower::<(), _>(|_| ground());
            eased_lengths(Some(&tree), &styles)
        });
        assert_lengths_ease(&from, &to);
    }

    #[test]
    fn a_length_eases_in_one_unit_and_from_nothing_in_pixels_or_rems() {
        eased_between(gpui::relative(0.13), gpui::relative(0.));
        eased_between(gpui::px(3.), gpui::px(0.));
        eased_between(gpui::rems(0.5), gpui::px(0.));
    }

    #[test]
    #[should_panic(expected = "nothing is between two units")]
    fn a_share_that_eases_to_pixels_is_refused() {
        eased_between(gpui::relative(0.13), gpui::px(0.));
    }

    #[test]
    #[should_panic(expected = "nothing is between two units")]
    fn rems_that_ease_to_pixels_are_refused() {
        eased_between(gpui::rems(0.5), gpui::px(3.));
    }

    fn carried_between(from: impl Into<Length>, to: impl Into<Length>, held: usize) {
        let [from, to] = [("row", from.into()), ("line", to.into())].map(|(place, wide)| {
            let cards = move || {
                let card = |at: usize| {
                    let motion = Motion {
                        moves: crate::design::carried("card").moves,
                        ..crate::design::changes()
                    };
                    div().id(("card", at)).w(wide).motion(motion)
                };
                let cards = (0..held).map(card);
                div().id(place).children(cards).into_any_element()
            };
            let (tree, styles, _) = lower::<(), _>(|_| cards());
            eased_lengths(Some(&tree), &styles)
        });
        assert_lengths_ease(&from, &to);
    }

    #[test]
    #[should_panic(expected = "nothing is between two units")]
    fn a_share_that_eases_to_rems_where_a_name_took_the_node_is_refused() {
        carried_between(gpui::relative(1.), gpui::rems(2.), 1);
    }

    #[test]
    fn a_name_two_nodes_carry_takes_neither_anywhere() {
        carried_between(gpui::relative(1.), gpui::rems(2.), 2);
        carried_between(gpui::rems(1.), gpui::rems(2.), 1);
    }

    #[test]
    #[should_panic(expected = "no words of its own")]
    fn a_light_with_no_words_to_go_over_is_refused() {
        let theme = crate::Theme::light();
        let inside = || div().child(div().child("At work")).id("working");
        held(|| crate::design::gleams(inside(), theme.foreground, &theme).into_any_element());
    }

    #[test]
    #[should_panic(expected = "cap a box around it")]
    fn a_fold_capped_at_a_part_of_its_holder_is_refused() {
        let (tree, styles, _) = lower::<(), _>(|_| {
            let folds = crate::design::unfolded("rows", Some("held"));
            folds.max_h(gpui::relative(0.4)).into_any_element()
        });
        assert_folds_whole(&tree, &styles);
    }

    #[test]
    #[should_panic(expected = "without a layout")]
    fn a_repeat_that_lays_out_is_refused() {
        let mut wide = StyleRefinement::default();
        wide.size.width = Some(gpui::px(9.).into());
        held(|| div().motion(repeats(wide)).into_any_element());
    }

    #[test]
    #[should_panic(expected = "without a layout")]
    fn a_pose_for_a_voice_that_lays_out_is_refused() {
        let mut wide = StyleRefinement::default();
        wide.size.width = Some(gpui::px(9.).into());
        let voiced = Motion {
            follows: Some(Follows {
                pose: Pose {
                    style: Some(wide),
                    ..Default::default()
                },
                voice: Some(LiveTrack {
                    room: "team".into(),
                    name: "mic/7".into(),
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        held(|| div().motion(voiced).into_any_element());
    }

    #[test]
    #[should_panic(expected = "the node itself sets")]
    fn a_colour_the_node_never_set_is_refused() {
        let mut faint = StyleRefinement::default();
        faint.text.color = Some(gpui::red());
        held(|| div().motion(repeats(faint)).into_any_element());
    }

    #[test]
    #[should_panic(expected = "start alike and end apart")]
    fn a_colour_two_of_the_nodes_own_share_is_refused() {
        let ground = StyleRefinement {
            background: Some(gpui::blue().into()),
            ..Default::default()
        };
        held(|| {
            div()
                .bg(gpui::red())
                .text_color(gpui::red())
                .motion(repeats(ground))
                .into_any_element()
        });
    }

    #[test]
    fn a_repeat_from_an_opacity_of_nothing_paints() {
        let whole = StyleRefinement {
            opacity: Some(1.),
            ..Default::default()
        };
        held(|| div().opacity(0.).motion(repeats(whole)).into_any_element());
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Tip;
    impl View for Tip {
        const NAME: &'static str = "Tip";
    }
    impl Render for Tip {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut wide = StyleRefinement::default();
            wide.size.width = Some(gpui::px(9.).into());
            div().child("said").motion(repeats(wide))
        }
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Tipped;
    impl View for Tipped {
        const NAME: &'static str = "Tipped";
    }
    impl Render for Tipped {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("tipped")
                .child("words")
                .tooltip(|_, cx| cx.new(|_| Tip).into())
        }
    }

    #[test]
    #[should_panic(expected = "without a layout")]
    fn a_tooltips_repeat_is_held_to_it_too() {
        let mut cx = TestAppContext::new();
        cx.open::<Tipped>();
        cx.simulate_hover("tipped", true);
    }
}
