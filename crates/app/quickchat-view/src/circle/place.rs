//! Where the circle stands and where what belongs to it goes round it, in design pixels. It keeps its
//! distance from the two edges nearest it, and what it opens goes towards the middle of the screen from
//! the corner the agent's picture stands in, so the picture never moves as anything opens: it stands in
//! the row at the foot of that, or, where that hangs down from it, in the row at its head.
//!
//! A person makes what is open larger or smaller by the edges away from the picture, which stands still
//! there too.
//!
//! What stands on a whole pixel is whole here: the app draws a box from one pixel to another, and a line
//! round a face where it falls, so a half would leave more room on one side of the face than on the other.
use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::frame::{Ground, pressed_up_to};
use view::design::Ladder;
use view::motion::{Pose, Timing};
use view::prelude::*;
use view::{Anchor, CursorStyle, Div, Rems, Stateful, StyleRefinement, relative};

pub(crate) const FACE: f32 = 42.;
/// The square the picture stands in the middle of, with the line of the ground round it.
pub(crate) const ZONE: f32 = 56.;
pub(crate) const SMALL_FACE: f32 = 28.;
pub(crate) const SMALL_ZONE: f32 = 40.;
pub(crate) const LINE: f32 = 1.;
/// What a row beside the picture leaves clear for it, from the line of the ground on.
pub(crate) const PICTURES_SIDE: f32 = 60.;
/// How tall the row the picture stands in is within the ground's line, and with the line that parts it
/// from what is over or under it.
pub(crate) const ROW: f32 = ZONE - 2. * LINE;
pub(crate) const FIELD: f32 = ROW + LINE;
pub(crate) const DROP: f32 = 56.;
pub(crate) const DROP_FOOT: f32 = 56.;

const HALF: f32 = ZONE / 2.;
const SMALL_HALF: f32 = SMALL_ZONE / 2.;
const REACH: f32 = 32.;
const CLEAR: f32 = 16.;
const WIDE: f32 = 400.;
const LINE_AT_MOST: f32 = 380.;
const TALLEST: f32 = 520.;
/// The least a hand makes of what is open: a field beside the picture, and some words over it.
const LEAST_WIDE: f32 = 280.;
const LEAST_TALL: f32 = 200.;
const NARROW: f32 = 600.;
const DOCKS: f32 = CLEAR + HALF;
const OFF_WHAT_IS_PRESSED: f32 = 6.;
/// How tall the row is that the name stands in the middle of where the picture stands at the foot.
const HEAD: f32 = 44.;
const FIRST_BESIDE: f32 = 54.;
const NEXT_BESIDE: f32 = 46.;

/// How far the circle's centre is from the two edges it was left nearest.
#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub(crate) at_left: bool,
    pub(crate) at_top: bool,
    pub(crate) across: f32,
    pub(crate) down: f32,
}

/// How large a person made what is open. Each way they never set, it is as wide as reads well and as tall
/// as what it holds.
#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extent {
    pub(crate) wide: Option<f32>,
    pub(crate) tall: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) touch: bool,
    a_few_words_wide: bool,
    /// How tall what is pressed there is.
    control: f32,
}

impl Screen {
    pub(crate) fn of(size: Size<Pixels>, rem: Pixels, ladder: &Ladder) -> Self {
        Screen {
            width: in_design(size.width, rem),
            height: in_design(size.height, rem),
            touch: ladder.touch,
            a_few_words_wide: ladder.narrow,
            control: ladder.control.0 * design::ROOT as f32,
        }
    }

    fn is_narrow(&self) -> bool {
        self.touch | (self.width < NARROW)
    }

    fn holds(&self, at: (f32, f32)) -> (f32, f32) {
        let held = |at: f32, side: f32| at.max(REACH).min((side - REACH).max(REACH));
        (held(at.0, self.width), held(at.1, self.height))
    }

    fn drop_target(&self) -> (f32, f32) {
        (self.width / 2., self.height - DROP_FOOT - DROP / 2.)
    }
}

pub(crate) fn in_design(length: Pixels, rem: Pixels) -> f32 {
    length / rem * design::ROOT as f32
}

impl Place {
    /// Where a person `left` it, else where it rests.
    pub(crate) fn of(left: Option<Place>, screen: &Screen) -> Self {
        left.unwrap_or_else(|| Place::at_rest(screen))
    }

    /// As if it were dropped there, so on a low screen, where that is in the upper half, what it opens
    /// hangs down from it.
    fn at_rest(screen: &Screen) -> Self {
        let pressed = pressed_up_to(screen.a_few_words_wide);
        let (across, over_the_foot) = match screen.touch {
            true => (DOCKS, pressed + OFF_WHAT_IS_PRESSED + HALF),
            false => (52., 108.),
        };
        let at = (screen.width - across, screen.height - over_the_foot);
        Place::dropped(at, screen)
    }

    pub(crate) fn dropped(at: (f32, f32), screen: &Screen) -> Self {
        let (x, y) = screen.holds(at);
        let (x, y) = (x.round(), y.round());
        let at_left = x < screen.width / 2.;
        let at_top = y < screen.height / 2.;
        Place {
            at_left,
            at_top,
            across: match at_left {
                true => x,
                false => screen.width - x,
            },
            down: match at_top {
                true => y,
                false => screen.height - y,
            },
        }
    }

    pub(crate) fn stands_in(self, extent: Extent, screen: &Screen) -> Stands {
        match screen.is_narrow() {
            true => self.stands_at((DOCKS, DOCKS), extent, screen),
            false => self.in_a_hand(extent, screen),
        }
    }

    /// As it stands dropped here, but that a hand holds it off the side it would dock at.
    fn in_a_hand(self, extent: Extent, screen: &Screen) -> Stands {
        let across = within(self.across, screen.width);
        let opens_from = match screen.is_narrow() {
            true => DOCKS,
            false => across,
        };
        self.stands_at((across, opens_from), extent, screen)
    }

    fn stands_at(
        self,
        (across, opens_from): (f32, f32),
        extent: Extent,
        screen: &Screen,
    ) -> Stands {
        let down = within(self.down, screen.height);
        let room = |side: f32, from: f32| (side - from + HALF - CLEAR).max(0.);
        let room = (room(screen.width, opens_from), room(screen.height, down));
        Stands {
            at_left: self.at_left,
            at_top: self.at_top,
            across,
            down,
            wide: extent.wide.unwrap_or(WIDE).min(room.0),
            tall: extent.tall.unwrap_or(TALLEST).min(room.1),
            is_as_tall: extent.tall.is_some(),
            control: screen.control,
            room,
        }
    }
}

fn within(from: f32, side: f32) -> f32 {
    from.max(REACH).min((side - REACH).max(REACH)).round()
}

/// The circle as it stands on a screen of some size, and how large what it opens is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stands {
    pub(crate) at_left: bool,
    /// What it opens hangs down from it.
    pub(crate) at_top: bool,
    across: f32,
    down: f32,
    pub(crate) wide: f32,
    /// The most that what is open is tall, or just how tall where a person made it so.
    tall: f32,
    pub(crate) is_as_tall: bool,
    /// How tall the name and the marks beside it are.
    control: f32,
    /// The most a hand makes of it here, across and down.
    room: (f32, f32),
}

impl Stands {
    pub(crate) fn centre(&self, screen: &Screen) -> (f32, f32) {
        let from = |near: bool, inset: f32, side: f32| match near {
            true => inset,
            false => side - inset,
        };
        let across = from(self.at_left, self.across, screen.width);
        (across, from(self.at_top, self.down, screen.height))
    }

    /// `element` this far from the two edges the circle is nearest.
    fn pins<E: Styled>(&self, element: E, across: f32, down: f32) -> E {
        let (across, down) = (px_of(across), px_of(down));
        let element = element.absolute();
        let element = match self.at_left {
            true => element.left(across),
            false => element.right(across),
        };
        match self.at_top {
            true => element.top(down),
            false => element.bottom(down),
        }
    }

    /// The one row of `shape` with its two corners at the circle's side as round as this.
    fn rounds<E: Styled>(&self, shape: E, radius: f32) -> E {
        let radius = px_of(radius);
        match self.at_left {
            true => shape.rounded_l(radius),
            false => shape.rounded_r(radius),
        }
    }

    pub(crate) fn picture<E: Styled>(&self, picture: E) -> E {
        self.pins(picture, self.across - HALF, self.down - HALF)
    }

    /// Where what is open stands, with the picture in its corner.
    pub(crate) fn opened<E: Styled>(&self, shape: E) -> E {
        let shape = self.picture(shape).w(px_of(self.wide));
        match self.is_as_tall {
            true => shape.h(px_of(self.tall)),
            false => shape.max_h(px_of(self.tall)),
        }
    }

    /// How tall what is open is drawn with what stands under its head this tall.
    fn drawn_tall(&self, holds: f32) -> f32 {
        match self.is_as_tall {
            true => self.tall,
            false => self.tall.min(2. * LINE + self.head() + holds),
        }
    }

    /// The ground under all that is open, whose outline goes round the picture and is square at every
    /// other corner. It comes as the closed circle and grows out of it. What stands under the head
    /// `holds` this much room as it comes, by which the circle begins as tall as it was.
    pub(crate) fn grown(&self, ground: Stateful<Div>, holds: f32, grows: Timing) -> Stateful<Div> {
        let [round, square] = [HALF, 0.].map(px_of);
        let at_the_picture =
            |at_top, at_left| match (self.at_top, self.at_left) == (at_top, at_left) {
                true => round,
                false => square,
            };
        let whole = relative(0.);
        let tall = self.drawn_tall(holds);
        let closed = |side: f32| relative(1. - ZONE / side.max(ZONE));
        let (across, down) = (closed(self.wide), closed(tall));
        let circle = StyleRefinement::default().rounded(round);
        let circle = match self.at_left {
            true => circle.right(across),
            false => circle.left(across),
        };
        let circle = match self.at_top {
            true => circle.bottom(down),
            false => circle.top(down),
        };
        let circle = Pose {
            style: Some(circle),
            ..Pose::default()
        };
        ground
            .absolute()
            .top(whole)
            .right(whole)
            .bottom(whole)
            .left(whole)
            .rounded_tl(at_the_picture(true, true))
            .rounded_tr(at_the_picture(true, false))
            .rounded_bl(at_the_picture(false, true))
            .rounded_br(at_the_picture(false, false))
            .motion(design::comes_from(circle, grows))
    }

    /// The closed circle with one line beside it.
    pub(crate) fn line<E: Styled>(&self, shape: E) -> E {
        let shape = self.rounds(self.picture(shape), HALF);
        shape.h(px_of(ZONE)).max_w(px_of(self.line_at_most()))
    }

    /// The `nth` other talk, over the circle or, where that is in the upper half, under it.
    pub(crate) fn other<E: Styled>(&self, shape: E, nth: usize) -> E {
        let away = FIRST_BESIDE + NEXT_BESIDE * nth as f32;
        let shape = self.pins(shape, self.across - HALF, self.down + away - SMALL_HALF);
        let shape = self.rounds(shape, SMALL_HALF);
        shape.h(px_of(SMALL_ZONE)).max_w(px_of(self.line_at_most()))
    }

    /// The corner of the name that the list of agents goes out from, along it from its left end.
    pub(crate) fn list_corner(&self) -> Anchor {
        match self.at_top {
            true => Anchor::BottomLeft,
            false => Anchor::TopLeft,
        }
    }

    fn line_at_most(&self) -> f32 {
        LINE_AT_MOST.min(self.wide)
    }

    /// `row` clear by this much at its two ends, but of the picture at the end where that stands in it.
    fn clear<E: Styled>(&self, row: E, has_the_picture: bool, (left, right): (Rems, Rems)) -> E {
        let picture = px_of(PICTURES_SIDE);
        match (has_the_picture, self.at_left) {
            (false, _) => row.pl(left).pr(right),
            (true, true) => row.pl(picture).pr(right),
            (true, false) => row.pl(left).pr(picture),
        }
    }

    pub(crate) fn beside_the_picture<E: Styled>(&self, row: E, far: Rems) -> E {
        self.clear(row, true, (far, far))
    }

    /// The row over all else that is open.
    pub(crate) fn at_the_head<E: Styled>(&self, row: E, ends: (Rems, Rems)) -> E {
        let row = self.clear(row, self.at_top, ends);
        row.pt(px_of(self.over_the_name()))
    }

    /// The row the field stands in, under all else that is open.
    pub(crate) fn at_the_foot<E: Styled>(&self, row: E, ends: (Rems, Rems)) -> E {
        self.clear(row, !self.at_top, ends).min_h(px_of(FIELD))
    }

    /// Where the conversation's field stands on the ground that is drawn here for it.
    pub(crate) fn ground(&self) -> Ground {
        let clear = |has_the_picture| match has_the_picture {
            true => PICTURES_SIDE as u16,
            false => 0,
        };
        Ground {
            field: FIELD as u16,
            left: clear(!self.at_top & self.at_left),
            right: clear(!self.at_top & !self.at_left),
            ..Ground::default()
        }
    }

    /// `strip` along this edge of what is open, over the line of its outline there.
    pub(crate) fn along<E: Styled>(&self, strip: E, edge: Edge) -> E {
        let far = px_of(0.);
        let (line, corner, out) = (px_of(LINE), px_of(CORNER), px_of(-CORNER / 2.));
        let strip = strip.absolute();
        let across = |strip: E, far: Rems| match self.at_left {
            true => strip.right(far),
            false => strip.left(far),
        };
        let down = |strip: E, far: Rems| match self.at_top {
            true => strip.bottom(far),
            false => strip.top(far),
        };
        match edge {
            Edge::Across => across(strip, far).top(far).bottom(far).w(line),
            Edge::Down => down(strip, far).left(far).right(far).h(line),
            Edge::Corner => down(across(strip, out), out).size(corner),
        }
    }

    pub(crate) fn cursor(&self, edge: Edge) -> CursorStyle {
        match (edge, self.at_left == self.at_top) {
            (Edge::Across, _) => CursorStyle::ResizeLeftRight,
            (Edge::Down, _) => CursorStyle::ResizeUpDown,
            (Edge::Corner, true) => CursorStyle::ResizeUpLeftDownRight,
            (Edge::Corner, false) => CursorStyle::ResizeUpRightDownLeft,
        }
    }

    /// An edge of what is open in a hand that has yet to move, with what stands under the head this tall.
    pub(crate) fn taken(&self, holds: f32) -> Pulled {
        Pulled {
            from: (self.wide, self.drawn_tall(holds)),
            by: (0., 0.),
        }
    }

    /// How large `extent` becomes by this edge where the hand has pulled it. It goes no further than there
    /// is room, and one pulled past that waits there for the hand to come back.
    pub(crate) fn pulled(&self, edge: Edge, pulled: &Pulled, extent: Extent) -> Extent {
        let away = |is_away: bool, by: f32| match is_away {
            true => by,
            false => -by,
        };
        let within = |side: f32, least: f32, room: f32| side.max(least).min(room).round();
        let wide = pulled.from.0 + away(self.at_left, pulled.by.0);
        let tall = pulled.from.1 + away(self.at_top, pulled.by.1);
        let wide = Some(within(wide, LEAST_WIDE, self.room.0));
        let tall = Some(within(tall, LEAST_TALL, self.room.1));
        match edge {
            Edge::Across => Extent { wide, ..extent },
            Edge::Down => Extent { tall, ..extent },
            Edge::Corner => Extent { wide, tall },
        }
    }

    /// What is clear over the name at the head, which stands beside the middle of the picture where that
    /// is there.
    pub(crate) fn over_the_name(&self) -> f32 {
        let row = match self.at_top {
            true => ROW,
            false => HEAD,
        };
        (row - self.control) / 2.
    }

    /// How far down the name and the marks beside it reach, right under which a talk begins.
    fn head(&self) -> f32 {
        self.over_the_name() + self.control
    }

    /// The most a talk's conversation may take of the shape it stands in.
    pub(crate) fn frame_at_most(&self) -> f32 {
        (self.tall - 2. * LINE - self.head()).max(0.)
    }

    /// The most the words may take there over the field.
    pub(crate) fn words_at_most(&self) -> f32 {
        (self.frame_at_most() - FIELD).max(0.)
    }
}

pub(crate) fn px_of(design_pixels: f32) -> Rems {
    design::rem(f64::from(design_pixels))
}

/// What a hand pulls to make what is open larger or smaller: the edge away from the picture across the
/// screen, the one away from it up or down, or the corner where the two meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Across,
    Down,
    Corner,
}

const CORNER: f32 = 8.;

/// How large what is open was as a hand took an edge of it, and how far the hand has come since.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pulled {
    from: (f32, f32),
    by: (f32, f32),
}

impl Pulled {
    pub(crate) fn goes(&mut self, by: (f32, f32)) {
        self.by = (self.by.0 + by.0, self.by.1 + by.1);
    }
}

/// The circle in a person's hand, and how far it has come from where they took it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Held {
    from: (f32, f32),
    by: (f32, f32),
    /// Whether it went further than a press may.
    pub(crate) is_lifted: bool,
}

const A_PRESS_MAY_GO: f32 = 4.;
const NEAR: f32 = 52.;

impl Held {
    pub(crate) fn from(from: (f32, f32)) -> Self {
        Held {
            from,
            by: (0., 0.),
            is_lifted: false,
        }
    }

    pub(crate) fn goes(&mut self, by: (f32, f32)) {
        self.by = (self.by.0 + by.0, self.by.1 + by.1);
        self.is_lifted |= self.by.0.hypot(self.by.1) >= A_PRESS_MAY_GO;
    }

    /// Where it would stand if it were let go here, with all that is open round it.
    pub(crate) fn stands_in(&self, extent: Extent, screen: &Screen) -> Stands {
        Place::dropped(self.at(screen), screen).in_a_hand(extent, screen)
    }

    pub(crate) fn at(&self, screen: &Screen) -> (f32, f32) {
        screen.holds((self.from.0 + self.by.0, self.from.1 + self.by.1))
    }

    pub(crate) fn is_near_the_drop(&self, screen: &Screen) -> bool {
        let (at, target) = (self.at(screen), screen.drop_target());
        (at.0 - target.0).hypot(at.1 - target.1) < NEAR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: Screen = Screen {
        width: 1440.,
        height: 900.,
        touch: false,
        a_few_words_wide: false,
        control: 28.,
    };
    const PHONE: Screen = Screen {
        width: 390.,
        height: 780.,
        touch: true,
        a_few_words_wide: false,
        control: 44.,
    };

    const AS_IT_COMES: Extent = Extent {
        wide: None,
        tall: None,
    };

    fn at(across: f32, down: f32, (at_left, at_top): (bool, bool)) -> Place {
        Place {
            at_left,
            at_top,
            across,
            down,
        }
    }

    #[test]
    fn it_keeps_its_distance_from_the_edges_it_was_dropped_nearest() {
        for (dropped, place) in [
            ((1300., 800.), at(140., 100., (false, false))),
            ((330., 120.), at(330., 120., (true, true))),
            ((300., 700.), at(300., 200., (true, false))),
            ((5., 2.), at(32., 32., (true, true))),
        ] {
            assert_eq!(Place::dropped(dropped, &DESK), place, "{dropped:?}");
        }
        let place = Place::dropped((1300., 800.), &DESK);
        let smaller = Screen {
            width: 1000.,
            height: 640.,
            ..DESK
        };
        let stands = place.stands_in(AS_IT_COMES, &smaller);
        assert_eq!(stands.centre(&smaller), (860., 540.));
        let tiny = Screen {
            width: 700.,
            height: 90.,
            ..DESK
        };
        assert_eq!(
            place.stands_in(AS_IT_COMES, &tiny).centre(&tiny),
            (560., 32.)
        );
    }

    #[test]
    fn a_narrow_screen_docks_it_at_its_side_and_opens_as_wide_as_the_screen() {
        let left = Place::dropped((120., 500.), &PHONE).stands_in(AS_IT_COMES, &PHONE);
        assert_eq!(left.centre(&PHONE), (44., 500.));
        assert_eq!(left.wide, 390. - 2. * 16.);
        let right = Place::dropped((300., 90.), &PHONE).stands_in(AS_IT_COMES, &PHONE);
        assert_eq!(right.centre(&PHONE), (346., 90.));
        assert_eq!(right.wide, left.wide);
    }

    #[test]
    fn on_a_phone_it_rests_over_what_is_pressed_in_a_field_and_opens_where_there_is_more_room() {
        let large_letters = Screen {
            width: 200.,
            height: 433.,
            a_few_words_wide: true,
            ..PHONE
        };
        let largest = Screen {
            width: 125.,
            height: 271.,
            ..large_letters
        };
        for (screen, hangs) in [(PHONE, false), (large_letters, false), (largest, true)] {
            let rests = Place::at_rest(&screen).stands_in(AS_IT_COMES, &screen);
            let (_, middle) = rests.centre(&screen);
            let lowest = screen.height - (middle + HALF);
            let pressed = pressed_up_to(screen.a_few_words_wide);
            assert!(lowest > pressed, "{screen:?}: {lowest}");
            assert_eq!(rests.at_top, hangs, "{screen:?}");
            assert!(
                rests.tall > screen.height / 2.,
                "{screen:?}: {}",
                rests.tall
            );
        }
    }

    #[test]
    fn the_field_keeps_clear_of_the_picture_where_that_stands_beside_it() {
        let stands = Place::dropped((120., 500.), &PHONE).stands_in(AS_IT_COMES, &PHONE);
        let over_it = Ground {
            field: 55,
            ..Ground::default()
        };
        let beside_it = Ground {
            left: 60,
            ..over_it
        };
        assert_eq!(stands.ground(), beside_it);
        let hangs = Place::dropped((1200., 90.), &DESK).stands_in(AS_IT_COMES, &DESK);
        assert_eq!(hangs.ground(), over_it, "the picture is at the head");
    }

    #[test]
    fn a_talk_is_as_tall_as_the_room_over_it_and_no_taller_than_reads_well() {
        let stands = Place::at_rest(&DESK).stands_in(AS_IT_COMES, &DESK);
        assert_eq!((stands.wide, stands.tall), (400., 520.));
        let low = Screen {
            height: 400.,
            ..DESK
        };
        let lowered = Place::at_rest(&low).stands_in(AS_IT_COMES, &low);
        assert_eq!(lowered.tall, 400. - 108. + 28. - 16.);
        let (frame, words) = (stands.frame_at_most(), stands.words_at_most());
        assert_eq!((frame, words), (520. - 2. - 36., 520. - 2. - 36. - 55.));
        let hangs = Place::dropped((330., 120.), &DESK).stands_in(AS_IT_COMES, &DESK);
        assert_eq!(hangs.frame_at_most(), 520. - 2. - 41.);
    }

    #[test]
    fn a_talk_begins_right_under_the_name_and_clear_of_the_round_corner_wherever_that_is() {
        for (at_left, at_top) in [(false, false), (false, true), (true, false), (true, true)] {
            let head = |screen: &Screen| {
                let place = at(300., 300., (at_left, at_top));
                place.stands_in(AS_IT_COMES, screen).head()
            };
            let heads = [&DESK, &PHONE].map(head);
            let feet = match at_top {
                true => [13. + 28., 5. + 44.],
                false => [8. + 28., 44.],
            };
            assert_eq!(heads, feet, "{at_left} {at_top}");
            assert!(heads.iter().all(|head| LINE + head > HALF));
        }
    }

    #[test]
    fn a_hand_carries_it_off_its_dock_as_wide_as_it_was_and_turns_it_past_the_middle() {
        let docked = Place::at_rest(&PHONE).stands_in(AS_IT_COMES, &PHONE);
        let mut held = Held::from(docked.centre(&PHONE));
        held.goes((-100., -10.));
        let carried = held.stands_in(AS_IT_COMES, &PHONE);
        assert_eq!(carried.centre(&PHONE), (246., 626.));
        assert_eq!((carried.at_left, carried.at_top), (false, false));
        assert_eq!(carried.wide, docked.wide);
        held.goes((-100., -400.));
        let carried = held.stands_in(AS_IT_COMES, &PHONE);
        assert_eq!(carried.centre(&PHONE), (146., 226.));
        assert_eq!((carried.at_left, carried.at_top), (true, true));
    }

    #[test]
    fn it_stands_on_whole_pixels_wherever_it_is_held_or_dropped() {
        let mut held = Held::from((1300., 800.));
        held.goes((-3.4, 7.3));
        assert_eq!(
            held.stands_in(AS_IT_COMES, &DESK).centre(&DESK),
            (1297., 807.)
        );
        let dropped = Place::dropped(held.at(&DESK), &DESK);
        assert_eq!((dropped.across, dropped.down), (143., 93.));
        let left_by_an_older_build = at(142.6, 92.7, (false, false));
        let stands = left_by_an_older_build.stands_in(AS_IT_COMES, &DESK);
        assert_eq!(stands.centre(&DESK), (1297., 807.));
    }

    #[test]
    fn a_hand_that_moves_less_than_a_press_may_go_lifts_nothing() {
        let mut held = Held::from((700., 700.));
        held.goes((2., 1.));
        held.goes((-1., 1.));
        assert!(!held.is_lifted);
        held.goes((20., 100.));
        held.goes((-20., -100.));
        assert!(held.is_lifted, "it is no press once it went and came back");
        assert!(!held.is_near_the_drop(&DESK));
        held.goes((18., 112.));
        assert!(held.is_near_the_drop(&DESK));
        assert_eq!(held.at(&DESK), (719., 814.));
    }

    fn sized(wide: f32, tall: f32) -> Extent {
        Extent {
            wide: Some(wide),
            tall: Some(tall),
        }
    }

    #[test]
    fn an_edge_goes_with_the_hand_that_pulls_it_away_from_the_picture_wherever_that_stands() {
        for (at_left, at_top) in [(false, false), (false, true), (true, false), (true, true)] {
            let stands = at(300., 108., (at_left, at_top)).stands_in(AS_IT_COMES, &DESK);
            let out = |is_away: bool| if is_away { 1. } else { -1. };
            let (across, down) = (out(at_left), out(at_top));
            let mut pulled = stands.taken(160.);
            pulled.goes((30. * across, 40. * down));
            pulled.goes((20. * across, 60. * down));
            let was = 2. + if at_top { 41. } else { 36. } + 160.;
            let is = |edge| stands.pulled(edge, &pulled, AS_IT_COMES);
            let (wide, tall) = (Some(450.), Some(was + 100.));
            assert_eq!(is(Edge::Corner), Extent { wide, tall });
            assert_eq!(is(Edge::Across), Extent { wide, tall: None });
            assert_eq!(is(Edge::Down), Extent { wide: None, tall });
        }
    }

    #[test]
    fn a_hand_makes_it_no_larger_than_there_is_room_and_no_smaller_than_can_be_used() {
        let stands = Place::at_rest(&DESK).stands_in(AS_IT_COMES, &DESK);
        let mut pulled = stands.taken(408.);
        pulled.goes((-3000., -3000.));
        let most = sized(1440. - 52. + 28. - 16., 900. - 108. + 28. - 16.);
        assert_eq!(stands.pulled(Edge::Corner, &pulled, AS_IT_COMES), most);
        pulled.goes((2900., 2900.));
        let back = stands.pulled(Edge::Corner, &pulled, most);
        assert_eq!(back, sized(500., 546.), "it was past its most by the rest");
        pulled.goes((3000., 3000.));
        let least = stands.pulled(Edge::Corner, &pulled, back);
        assert_eq!(least, sized(LEAST_WIDE, LEAST_TALL));
    }

    #[test]
    fn it_is_as_large_as_a_person_made_it_and_gives_way_to_a_smaller_screen_alone() {
        let place = Place::at_rest(&DESK);
        let extent = sized(700., 640.);
        let stands = place.stands_in(extent, &DESK);
        assert_eq!((stands.wide, stands.drawn_tall(20.)), (700., 640.));
        assert_eq!(stands.frame_at_most(), 640. - 2. - 36.);
        let small = Screen {
            width: 640.,
            height: 480.,
            ..DESK
        };
        let given_way = place.stands_in(extent, &small);
        assert_eq!((given_way.wide, given_way.tall), (600., 384.));
        assert_eq!(place.stands_in(extent, &DESK), stands);
        let mut held = Held::from(stands.centre(&DESK));
        held.goes((-900., -500.));
        let carried = held.stands_in(extent, &DESK);
        assert_eq!((carried.wide, carried.tall), (700., 620.), "it hangs now");
    }
}
