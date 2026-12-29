//! Where the circle stands and where what belongs to it goes round it, in design pixels. It keeps its
//! distance from the two edges nearest it, and what it opens goes towards the middle of the screen.
use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::frame::{CLEAR_OF_THE_EDGES, RoomLeft};
use view::prelude::*;

pub(crate) const FACE: f32 = 48.;
pub(crate) const BESIDE: f32 = 34.;
pub(crate) const DROP: f32 = 56.;
pub(crate) const DROP_FOOT: f32 = 56.;
pub(crate) const PEEK_AT_MOST: f32 = 320.;
pub(crate) const HALF: f32 = FACE / 2.;
/// How tall the conversation's own field stands with one line in it.
pub(crate) const TALKS_FIELD: f32 = 46.;

const TITLE_WHERE_NARROW: f32 = 224.;
const REACH: f32 = 32.;
const CLEAR: f32 = CLEAR_OF_THE_EDGES;
const FROM_THE_FACE: f32 = 16.;
const WIDE: f32 = 380.;
const TALLEST: f32 = 480.;
const NARROW: f32 = 600.;
const TOOL: f32 = 28.;
const TOOL_UNDER_A_FINGER: f32 = 44.;
const FIELD: f32 = 42.;
const FIELD_UNDER_A_FINGER: f32 = 56.;
const DOCKS: f32 = 42.;
const BETWEEN_DOCKED: f32 = 12.;
const UNDER_THE_TOOLS: f32 = 10.;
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
        let within = |at: f32, side: f32| at.max(REACH).min((side - REACH).max(REACH));
        (within(at.0, self.width), within(at.1, self.height))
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
        let is_narrow = screen.is_narrow();
        let within = |from: f32, side: f32| from.max(REACH).min((side - REACH).max(REACH));
        Stands {
            at_left: self.at_left,
            at_top: self.at_top,
            across: match is_narrow {
                true => DOCKS,
                false => within(self.across, screen.width),
            },
            down: within(self.down, screen.height),
            is_narrow,
            touch: screen.touch,
        }
    }
}

/// The circle as it stands on a screen of some size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stands {
    pub(crate) at_left: bool,
    at_top: bool,
    across: f32,
    down: f32,
    pub(crate) is_narrow: bool,
    pub(crate) touch: bool,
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

    pub(crate) fn round<E: Styled>(&self, circle: E, side: f32) -> E {
        self.pins(circle, self.across - side / 2., self.down - side / 2.)
    }

    /// Where a line of its own may stand beside the circle, level with it.
    pub(crate) fn beside<E: Styled>(&self, line: E) -> E {
        let away = self.across + HALF + FROM_THE_FACE;
        let line = self.pins(line.h(px_of(FACE)), away, self.down - HALF);
        match (self.is_narrow, self.at_left) {
            (false, _) => line.max_w(px_of(PEEK_AT_MOST)),
            (true, true) => line.right(px_of(CLEAR)),
            (true, false) => line.left(px_of(CLEAR)),
        }
    }

    pub(crate) fn title_at_most(&self) -> f32 {
        match self.is_narrow {
            true => TITLE_WHERE_NARROW,
            false => PEEK_AT_MOST,
        }
    }

    /// The `nth` other talk, over the circle or, where that is in the upper half, under it.
    pub(crate) fn other<E: Styled>(&self, face: E, nth: usize) -> E {
        let away = FIRST_BESIDE + NEXT_BESIDE * nth as f32;
        let half = BESIDE / 2.;
        self.pins(face, self.across - half, self.down + away - half)
    }

    /// How tall the field of a question that opens a talk stands.
    pub(crate) fn asking_field(&self) -> f32 {
        match self.touch {
            true => FIELD_UNDER_A_FINGER,
            false => FIELD,
        }
    }

    pub(crate) fn tool(&self) -> f32 {
        match self.touch {
            true => TOOL_UNDER_A_FINGER,
            false => TOOL,
        }
    }

    /// How far the end of a talk that is level with the circle is from the edge: the foot of its field,
    /// this tall, or its top where the circle is in the upper half.
    fn level(&self, field: f32) -> f32 {
        if !self.at_top {
            return (self.down - field / 2.).max(CLEAR);
        }
        match self.is_narrow {
            true => self.down + HALF + BETWEEN_DOCKED,
            false => self.down - FIELD / 2.,
        }
    }

    /// What the view draws of a talk itself: its field, this tall, and what stands over that.
    pub(crate) fn talk<E: Styled>(&self, talk: E, field: f32) -> E {
        if !self.is_narrow {
            let away = self.across + HALF + FROM_THE_FACE;
            return self.pins(talk.w(px_of(WIDE)), away, self.level(field));
        }
        let beside = match self.at_top {
            true => CLEAR,
            false => DOCKS + HALF + BETWEEN_DOCKED,
        };
        let talk = self.pins(talk, beside, self.level(field));
        match self.at_left {
            true => talk.right(px_of(CLEAR)),
            false => talk.left(px_of(CLEAR)),
        }
    }

    /// The conversation's frame, whose words stand where `talk` would draw them: it keeps
    /// `CLEAR_OF_THE_EDGES` round them itself, but over them.
    pub(crate) fn frame<E: Styled>(&self, frame: E) -> E {
        let foot = self.frame_foot();
        if !self.is_narrow {
            let away = self.across + HALF + FROM_THE_FACE - CLEAR;
            return self.pins(frame.w(px_of(WIDE + 2. * CLEAR)), away, foot);
        }
        let frame = self.pins(frame, 0., foot);
        match self.at_left {
            true => frame.right(px_of(0.)),
            false => frame.left(px_of(0.)),
        }
    }

    fn frame_foot(&self) -> f32 {
        let level = self.level(TALKS_FIELD);
        match self.at_top {
            true => level,
            false => level - CLEAR,
        }
    }

    pub(crate) fn tallest(&self, screen: &Screen) -> f32 {
        (screen.height - self.frame_foot() - CLEAR).clamp(0., TALLEST)
    }

    /// Whether the tools stand in a row right over the field, which grows.
    pub(crate) fn tools_are_over_the_field(&self) -> bool {
        self.is_narrow & !self.at_top
    }

    pub(crate) fn room_left(&self) -> RoomLeft {
        if !self.tools_are_over_the_field() {
            return RoomLeft::default();
        }
        let circle = (DOCKS + HALF + BETWEEN_DOCKED - CLEAR) as u16;
        RoomLeft {
            left: if self.at_left { circle } else { 0 },
            right: if self.at_left { 0 } else { circle },
            over: (self.tool() + UNDER_THE_TOOLS) as u16,
        }
    }

    pub(crate) fn tools<E: Styled>(&self, tools: E, field: f32) -> E {
        let edged = self.tool() + 2.;
        if !self.is_narrow {
            let away = self.down + HALF + FROM_THE_FACE;
            return self.pins(tools.flex_col(), self.across - edged / 2., away);
        }
        match self.at_top {
            true => {
                let away = self.across + HALF + BETWEEN_DOCKED;
                self.pins(tools, away, self.down - edged / 2.)
            }
            false => {
                let foot = self.level(TALKS_FIELD);
                self.pins(tools, CLEAR, foot + field + UNDER_THE_TOOLS)
            }
        }
    }
}

pub(crate) fn px_of(design_pixels: f32) -> view::Rems {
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
    fn a_narrow_screen_docks_it_at_its_side_and_lays_the_talk_under_or_over_it() {
        let place = Place::dropped((120., 500.), &PHONE);
        let stands = place.stands_in(&PHONE);
        assert_eq!(stands.centre(&PHONE), (42., 500.));
        let room = RoomLeft {
            left: 62,
            right: 0,
            over: 54,
        };
        assert_eq!(stands.room_left(), room);
        let above = Place::dropped((300., 90.), &PHONE).stands_in(&PHONE);
        assert_eq!(above.centre(&PHONE), (348., 90.));
        assert_eq!(above.room_left(), RoomLeft::default());
        assert!(!above.tools_are_over_the_field());
    }

    #[test]
    fn a_talk_is_as_tall_as_the_room_over_it_and_no_taller_than_reads_well() {
        let stands = Place::at_rest(false).stands_in(&DESK);
        assert_eq!(stands.tallest(&DESK), 480.);
        let low = Screen {
            height: 400.,
            ..DESK
        };
        assert_eq!(stands.tallest(&low), 400. - 69. - 16.);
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
