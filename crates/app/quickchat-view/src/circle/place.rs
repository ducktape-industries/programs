//! Where the circle stands and where what belongs to it goes round it, in design pixels. It keeps its
//! distance from the two edges nearest it, and what it opens goes towards the middle of the screen from
//! the corner the agent's picture stands in, so the picture never moves as anything opens.
//!
//! What stands on a whole pixel is whole here: the app draws a box from one pixel to another, and a line
//! round a face where it falls, so a half would leave more room on one side of the face than on the other.
use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::frame::Ground;
use view::prelude::*;
use view::{Anchor, Rems};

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
const WIDE: f32 = 436.;
const LINE_AT_MOST: f32 = 380.;
const TALLEST: f32 = 520.;
const NARROW: f32 = 600.;
const DOCKS: f32 = CLEAR + HALF;
const STRIP: f32 = 36.;
const STRIP_UNDER_A_FINGER: f32 = 44.;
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Screen {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) touch: bool,
}

impl Screen {
    pub(crate) fn of(size: Size<Pixels>, rem: Pixels, touch: bool) -> Self {
        Screen {
            width: in_design(size.width, rem),
            height: in_design(size.height, rem),
            touch,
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
    pub(crate) fn at_rest(touch: bool) -> Self {
        let (across, down) = match touch {
            true => (DOCKS, 96.),
            false => (52., 108.),
        };
        Place {
            at_left: false,
            at_top: false,
            across,
            down,
        }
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

    pub(crate) fn stands_in(self, screen: &Screen) -> Stands {
        match screen.is_narrow() {
            true => self.stands_at(DOCKS, DOCKS, screen),
            false => self.in_a_hand(screen),
        }
    }

    /// As it stands dropped here, but that a hand holds it off the side it would dock at.
    fn in_a_hand(self, screen: &Screen) -> Stands {
        let across = within(self.across, screen.width);
        let opens_from = match screen.is_narrow() {
            true => DOCKS,
            false => across,
        };
        self.stands_at(across, opens_from, screen)
    }

    fn stands_at(self, across: f32, opens_from: f32, screen: &Screen) -> Stands {
        let down = within(self.down, screen.height);
        let room = |side: f32, from: f32| (side - from + HALF - CLEAR).max(0.);
        Stands {
            at_left: self.at_left,
            at_top: self.at_top,
            across,
            down,
            wide: WIDE.min(room(screen.width, opens_from)),
            tall: TALLEST.min(room(screen.height, down)),
            touch: screen.touch,
        }
    }
}

fn within(from: f32, side: f32) -> f32 {
    from.max(REACH).min((side - REACH).max(REACH)).round()
}

/// The circle as it stands on a screen of some size, and the most room that what it opens has there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stands {
    pub(crate) at_left: bool,
    /// What it opens hangs down from it.
    pub(crate) at_top: bool,
    across: f32,
    down: f32,
    pub(crate) wide: f32,
    tall: f32,
    touch: bool,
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

    /// `shape` with the two corners at the circle's side as round as this, or that of the two alone in
    /// which the picture stands: every other corner is square.
    fn rounds<E: Styled>(&self, shape: E, radius: f32, is_one_row: bool) -> E {
        let radius = px_of(radius);
        let shape = match (is_one_row | self.at_top, self.at_left) {
            (false, _) => shape,
            (true, true) => shape.rounded_tl(radius),
            (true, false) => shape.rounded_tr(radius),
        };
        match (is_one_row | !self.at_top, self.at_left) {
            (false, _) => shape,
            (true, true) => shape.rounded_bl(radius),
            (true, false) => shape.rounded_br(radius),
        }
    }

    pub(crate) fn picture<E: Styled>(&self, picture: E) -> E {
        self.pins(picture, self.across - HALF, self.down - HALF)
    }

    /// What stands open: one shape with the picture in its corner, whose outline goes round that.
    pub(crate) fn opened<E: Styled>(&self, shape: E, is_one_row: bool) -> E {
        let shape = self.rounds(self.picture(shape), HALF, is_one_row);
        shape.w(px_of(self.wide)).max_h(px_of(self.tall))
    }

    /// The closed circle with one line beside it.
    pub(crate) fn line<E: Styled>(&self, shape: E) -> E {
        let shape = self.rounds(self.picture(shape), HALF, true);
        shape.h(px_of(ZONE)).max_w(px_of(self.line_at_most()))
    }

    /// The `nth` other talk, over the circle or, where that is in the upper half, under it.
    pub(crate) fn other<E: Styled>(&self, shape: E, nth: usize) -> E {
        let away = FIRST_BESIDE + NEXT_BESIDE * nth as f32;
        let shape = self.pins(shape, self.across - HALF, self.down + away - SMALL_HALF);
        let shape = self.rounds(shape, SMALL_HALF, true);
        shape.h(px_of(SMALL_ZONE)).max_w(px_of(self.line_at_most()))
    }

    /// The corner of the picture that the list of agents goes out from.
    pub(crate) fn list_corner(&self) -> Anchor {
        match (self.at_top, self.at_left) {
            (true, true) => Anchor::BottomLeft,
            (true, false) => Anchor::BottomRight,
            (false, true) => Anchor::TopLeft,
            (false, false) => Anchor::TopRight,
        }
    }

    fn line_at_most(&self) -> f32 {
        LINE_AT_MOST.min(self.wide)
    }

    /// `row` clear of the picture at one side, and of this much at the other.
    pub(crate) fn beside_the_picture<E: Styled>(&self, row: E, far: Rems) -> E {
        let picture = px_of(PICTURES_SIDE);
        match self.at_left {
            true => row.pl(picture).pr(far),
            false => row.pl(far).pr(picture),
        }
    }

    /// Where the conversation's field stands on the ground that is drawn here for it.
    pub(crate) fn ground(&self) -> Ground {
        let picture = PICTURES_SIDE as u16;
        Ground {
            is_field_first: self.at_top,
            field: FIELD as u16,
            left: if self.at_left { picture } else { 0 },
            right: if self.at_left { 0 } else { picture },
            between: if self.at_top { self.strip() as u16 } else { 0 },
        }
    }

    /// How tall the strip of buttons over the words is.
    pub(crate) fn strip(&self) -> f32 {
        match self.touch {
            true => STRIP_UNDER_A_FINGER,
            false => STRIP,
        }
    }

    /// The most a talk's conversation may take of the shape it stands in.
    pub(crate) fn frame_at_most(&self) -> f32 {
        let strip = match self.at_top {
            true => 0.,
            false => self.strip(),
        };
        (self.tall - 2. * LINE - strip).max(0.)
    }

    /// The most the words may take there beside the field.
    pub(crate) fn words_at_most(&self) -> f32 {
        (self.tall - 2. * LINE - self.strip() - FIELD).max(0.)
    }
}

pub(crate) fn px_of(design_pixels: f32) -> Rems {
    design::rem(f64::from(design_pixels))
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
    pub(crate) fn stands_in(&self, screen: &Screen) -> Stands {
        Place::dropped(self.at(screen), screen).in_a_hand(screen)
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
    };
    const PHONE: Screen = Screen {
        width: 390.,
        height: 780.,
        touch: true,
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
        let stands = place.stands_in(&smaller);
        assert_eq!(stands.centre(&smaller), (860., 540.));
        let tiny = Screen {
            width: 700.,
            height: 90.,
            ..DESK
        };
        assert_eq!(place.stands_in(&tiny).centre(&tiny), (560., 32.));
    }

    #[test]
    fn a_narrow_screen_docks_it_at_its_side_and_opens_as_wide_as_the_screen() {
        let left = Place::dropped((120., 500.), &PHONE).stands_in(&PHONE);
        assert_eq!(left.centre(&PHONE), (44., 500.));
        assert_eq!(left.wide, 390. - 2. * 16.);
        let right = Place::dropped((300., 90.), &PHONE).stands_in(&PHONE);
        assert_eq!(right.centre(&PHONE), (346., 90.));
        assert_eq!(right.wide, left.wide);
    }

    #[test]
    fn the_field_keeps_clear_of_the_picture_and_of_the_strip_where_that_is_under_it() {
        let stands = Place::dropped((120., 500.), &PHONE).stands_in(&PHONE);
        let ground = Ground {
            is_field_first: false,
            field: 55,
            left: 60,
            right: 0,
            between: 0,
        };
        assert_eq!(stands.ground(), ground);
        let hangs = Place::dropped((1200., 90.), &DESK).stands_in(&DESK);
        let ground = Ground {
            is_field_first: true,
            field: 55,
            left: 0,
            right: 60,
            between: 36,
        };
        assert_eq!(hangs.ground(), ground);
    }

    #[test]
    fn a_talk_is_as_tall_as_the_room_over_it_and_no_taller_than_reads_well() {
        let stands = Place::at_rest(false).stands_in(&DESK);
        assert_eq!((stands.wide, stands.tall), (436., 520.));
        let low = Screen {
            height: 400.,
            ..DESK
        };
        let lowered = Place::at_rest(false).stands_in(&low);
        assert_eq!(lowered.tall, 400. - 108. + 28. - 16.);
        let (frame, words) = (stands.frame_at_most(), stands.words_at_most());
        assert_eq!((frame, words), (520. - 2. - 36., 520. - 2. - 36. - 55.));
        let hangs = Place::dropped((330., 120.), &DESK).stands_in(&DESK);
        assert_eq!(hangs.frame_at_most(), 520. - 2., "the strip is over it");
    }

    #[test]
    fn a_hand_carries_it_off_its_dock_as_wide_as_it_was_and_turns_it_past_the_middle() {
        let docked = Place::at_rest(true).stands_in(&PHONE);
        let mut held = Held::from(docked.centre(&PHONE));
        held.goes((-100., -10.));
        let carried = held.stands_in(&PHONE);
        assert_eq!(carried.centre(&PHONE), (246., 674.));
        assert_eq!((carried.at_left, carried.at_top), (false, false));
        assert_eq!(carried.wide, docked.wide);
        held.goes((-100., -400.));
        let carried = held.stands_in(&PHONE);
        assert_eq!(carried.centre(&PHONE), (146., 274.));
        assert_eq!((carried.at_left, carried.at_top), (true, true));
    }

    #[test]
    fn it_stands_on_whole_pixels_wherever_it_is_held_or_dropped() {
        let mut held = Held::from((1300., 800.));
        held.goes((-3.4, 7.3));
        assert_eq!(held.stands_in(&DESK).centre(&DESK), (1297., 807.));
        let dropped = Place::dropped(held.at(&DESK), &DESK);
        assert_eq!((dropped.across, dropped.down), (143., 93.));
        let left_by_an_older_build = at(142.6, 92.7, (false, false));
        let stands = left_by_an_older_build.stands_in(&DESK);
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
}
