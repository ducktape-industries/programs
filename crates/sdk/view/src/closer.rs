//! A picture looked at closer in the room it is drawn in: how large it is drawn and where it lies
//! then. Whoever draws one keeps the `Closer` and asks `InRoom` what a hand's zoom or move makes
//! of it. Places are from the room's upper left corner.
use crate::{Bounds, Pixels, Point, Size, px};

/// How large a picture's longer side is drawn, however many pixels it has, and how far its middle
/// is from the room's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closer {
    side: f32,
    dx: f32,
    dy: f32,
}

/// A picture in the room it is drawn in, and the scale it is seen whole at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InRoom {
    w: f32,
    h: f32,
    width: f32,
    height: f32,
    whole: f32,
}

impl InRoom {
    pub fn filling(room: Size<Pixels>, (width, height): (u32, u32)) -> Option<Self> {
        let (w, h) = (f32::from(room.width), f32::from(room.height));
        let (width, height) = (width as f32, height as f32);
        let usable = w > 0. && h > 0. && width > 0. && height > 0.;
        usable.then(|| Self {
            w,
            h,
            width,
            height,
            whole: (w / width).min(h / height),
        })
    }

    pub fn no_larger_than_it_is(self) -> Self {
        Self {
            whole: self.whole.min(1.),
            ..self
        }
    }

    fn longer(&self) -> f32 {
        self.width.max(self.height)
    }

    fn at_whole(&self) -> Closer {
        Closer {
            side: self.longer() * self.whole,
            dx: 0.,
            dy: 0.,
        }
    }

    pub fn keeps(&self, closer: Closer) -> Option<Closer> {
        if closer.side <= self.at_whole().side {
            return None;
        }
        let scale = closer.side / self.longer();
        let bound = |offset: f32, side: f32, room: f32| {
            let edge = ((side * scale - room) / 2.).max(0.);
            offset.clamp(-edge, edge)
        };
        Some(Closer {
            side: closer.side,
            dx: bound(closer.dx, self.width, self.w),
            dy: bound(closer.dy, self.height, self.h),
        })
    }

    pub fn zoomed(&self, held: Option<Closer>, by: f32, at: Point<Pixels>) -> Option<Closer> {
        let from = held.unwrap_or_else(|| self.at_whole());
        let side = from.side * by;
        let finite = side.is_finite() && (side / self.at_whole().side).is_finite();
        if !finite {
            return held;
        }
        let x = f32::from(at.x) - self.w / 2.;
        let y = f32::from(at.y) - self.h / 2.;
        self.keeps(Closer {
            side,
            dx: x + (from.dx - x) * by,
            dy: y + (from.dy - y) * by,
        })
    }

    pub fn moved(&self, held: Option<Closer>, by: Point<Pixels>) -> Option<Closer> {
        let held = held?;
        self.keeps(Closer {
            dx: held.dx + f32::from(by.x),
            dy: held.dy + f32::from(by.y),
            ..held
        })
    }

    pub fn middle(&self) -> Point<Pixels> {
        Point {
            x: px(self.w / 2.),
            y: px(self.h / 2.),
        }
    }

    pub fn lies(&self, held: Option<Closer>) -> Bounds<Pixels> {
        let scale = held.map_or(self.whole, |held| held.side / self.longer());
        let (width, height) = (self.width * scale, self.height * scale);
        let (dx, dy) = held.map_or((0., 0.), |held| (held.dx, held.dy));
        Bounds {
            origin: Point {
                x: px((self.w - width) / 2. + dx),
                y: px((self.h - height) / 2. + dy),
            },
            size: Size {
                width: px(width),
                height: px(height),
            },
        }
    }

    pub fn times(&self, held: Option<Closer>) -> f32 {
        held.map_or(1., |held| held.side / self.at_whole().side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Point<Pixels> {
        Point { x: px(x), y: px(y) }
    }

    fn room(width: f32, height: f32) -> Size<Pixels> {
        Size {
            width: px(width),
            height: px(height),
        }
    }

    fn lies(picture: InRoom, held: Option<Closer>) -> [f32; 4] {
        let Bounds { origin, size } = picture.lies(held);
        [origin.x, origin.y, size.width, size.height].map(f32::from)
    }

    #[test]
    fn whole_a_picture_fills_its_room_or_is_as_large_as_it_is() {
        let icon = InRoom::filling(room(400., 300.), (40, 60)).unwrap();
        assert_eq!(lies(icon, None), [100., 0., 200., 300.]);
        assert_eq!(
            lies(icon.no_larger_than_it_is(), None),
            [180., 120., 40., 60.]
        );
        assert!(InRoom::filling(room(0., 300.), (40, 60)).is_none());
        assert!(InRoom::filling(room(400., 300.), (0, 60)).is_none());
    }

    #[test]
    fn what_is_zoomed_round_stays_and_the_edges_never_come_in() {
        let screen = InRoom::filling(room(800., 450.), (1600, 900)).unwrap();
        let held = screen.zoomed(None, 2., at(200., 112.5));
        assert_eq!(lies(screen, held), [-200., -112.5, 1600., 900.]);
        assert_eq!(screen.times(held), 2.);
        let moved = screen.moved(held, at(1000., -10.));
        assert_eq!(lies(screen, moved), [0., -122.5, 1600., 900.]);
        assert_eq!(screen.zoomed(moved, 0.5, screen.middle()), None);
        assert_eq!(screen.moved(None, at(10., 10.)), None);
    }

    #[test]
    fn a_zoom_past_what_a_number_holds_changes_nothing() {
        let screen = InRoom::filling(room(800., 450.), (1600, 900)).unwrap();
        let held = screen.zoomed(None, 2., screen.middle());
        assert_eq!(screen.zoomed(held, f32::MAX, screen.middle()), held);
    }

    #[test]
    fn a_picture_told_in_fewer_pixels_is_drawn_as_large_in_the_same_place() {
        let within = |size| InRoom::filling(room(800., 450.), size).unwrap();
        let screen = within((1920, 1080));
        let held = screen.zoomed(None, 4., at(200., 112.5)).unwrap();
        for size in [(1280, 720), (960, 540)] {
            let fewer = within(size);
            assert_eq!(fewer.keeps(held), Some(held));
            let [was, now] = [screen, fewer].map(|picture| lies(picture, Some(held)));
            let apart = was.iter().zip(now).map(|(was, now)| (was - now).abs());
            assert!(apart.fold(0., f32::max) < 0.01, "{was:?} {now:?}");
        }
    }

    #[test]
    fn a_room_that_grows_past_how_close_it_was_shows_it_whole() {
        let screen = InRoom::filling(room(800., 450.), (1600, 900)).unwrap();
        let held = screen.zoomed(None, 2., screen.middle()).unwrap();
        let large = InRoom::filling(room(1600., 900.), (1600, 900)).unwrap();
        assert_eq!(large.keeps(held), None);
        assert_eq!(screen.keeps(held), Some(held));
    }
}
