//! Whether the comment box opened at a block stands in sight. The app tells where the page's paper is
//! and where the block's line and its box are, the page moves by what the paper hides of the box's
//! foot as it opens and grows while it stands still, and one the reader scrolls away is left there.
use view::prelude::*;

const A_PIXEL: Pixels = px(1.);

type Place = Bounds<Pixels>;

#[derive(Default)]
pub(crate) struct Sight {
    asked: u64,
    stands: Option<Stands>,
}

/// What is owed for the places told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Owed {
    /// The page moves by what is hidden.
    Move(Pixels),
    /// The places are asked for anew.
    Look,
}

/// What becomes of the box as the paper hides its foot.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Keeps {
    /// The page moves to bring it back.
    #[default]
    InSight,
    /// The page was moved, and the app has not told it stands there yet.
    Moving,
    /// The page was turned to its block, and the app tells the places before where the list stands.
    Turned,
    /// It moved with the page as the reader scrolled, and is hidden there.
    Left,
}

#[derive(Default)]
struct Stands {
    paper: Option<Place>,
    line_and_box: Option<Place>,
    keeps: Keeps,
}

impl Stands {
    fn below(&self) -> Option<Pixels> {
        Some(self.line_and_box?.bottom() - self.paper?.bottom())
    }

    fn has_moved(&mut self) {
        let is_hidden = self.below().is_some_and(|below| below >= A_PIXEL);
        self.keeps = match (self.keeps, is_hidden) {
            (Keeps::Turned, _) => Keeps::Turned,
            (Keeps::Moving, _) | (_, false) => Keeps::InSight,
            (Keeps::InSight | Keeps::Left, true) => Keeps::Left,
        };
    }
}

impl Sight {
    pub(crate) fn opens(&mut self) {
        self.asks_for(Keeps::InSight);
    }

    pub(crate) fn opens_turned_to(&mut self) {
        self.asks_for(Keeps::Turned);
    }

    fn asks_for(&mut self, keeps: Keeps) {
        self.asked += 1;
        self.stands = Some(Stands {
            keeps,
            ..Stands::default()
        });
    }

    pub(crate) fn rests(&mut self) {
        self.stands = None;
    }

    pub(crate) fn asks(&self) -> Option<u64> {
        self.stands.as_ref().map(|_| self.asked)
    }

    pub(crate) fn paper_told(&mut self, place: Place) -> Option<Owed> {
        self.stands.as_mut()?.paper = Some(place);
        self.owed()
    }

    pub(crate) fn box_told(&mut self, place: Place) -> Option<Owed> {
        let stands = self.stands.as_mut()?;
        let was = stands.line_and_box.replace(place);
        if was.is_some_and(|was| was.origin.y != place.origin.y) {
            stands.has_moved();
        }
        self.owed()
    }

    fn owed(&mut self) -> Option<Owed> {
        let stands = self.stands.as_mut()?;
        let below = stands.below()?;
        match (stands.keeps, below >= A_PIXEL) {
            (Keeps::InSight, true) => {
                stands.keeps = Keeps::Moving;
                Some(Owed::Move(below))
            }
            (Keeps::Turned, true) => {
                self.asks_for(Keeps::InSight);
                Some(Owed::Look)
            }
            (Keeps::Turned, false) => {
                stands.keeps = Keeps::InSight;
                None
            }
            (Keeps::InSight, false) | (Keeps::Moving | Keeps::Left, _) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(top: f32, height: f32) -> Place {
        Bounds {
            origin: view::Point {
                x: px(0.),
                y: px(top),
            },
            size: Size {
                width: px(390.),
                height: px(height),
            },
        }
    }

    fn moves(by: f32) -> Option<Owed> {
        Some(Owed::Move(px(by)))
    }

    fn opened(top: f32, height: f32) -> (Sight, Option<Owed>) {
        let mut sight = Sight::default();
        sight.opens();
        assert_eq!(sight.paper_told(place(100., 600.)), None);
        let owed = sight.box_told(place(top, height));
        (sight, owed)
    }

    #[test]
    fn a_box_that_opens_under_the_papers_edge_is_owed_what_is_hidden_and_one_in_sight_nothing() {
        assert_eq!(opened(650., 250.).1, moves(200.));
        assert_eq!(opened(400., 300.).1, None);
        let mut sight = Sight::default();
        sight.opens();
        assert_eq!(sight.box_told(place(650., 250.)), None);
        assert_eq!(sight.paper_told(place(100., 600.)), moves(200.));
    }

    #[test]
    fn a_box_in_sight_stays_so_as_it_grows_and_as_the_keyboard_takes_the_papers_foot() {
        let (mut sight, _) = opened(650., 250.);
        assert_eq!(sight.box_told(place(450., 250.)), None, "brought up");
        assert_eq!(sight.box_told(place(450., 400.)), moves(150.));
        assert_eq!(sight.box_told(place(300.25, 400.)), None);
        assert_eq!(sight.paper_told(place(100., 299.)), moves(301.25));
    }

    #[test]
    fn a_box_that_grows_before_the_page_has_moved_is_moved_by_the_rest_alone() {
        let (mut sight, owed) = opened(650., 250.);
        assert_eq!(owed, moves(200.));
        assert_eq!(sight.box_told(place(650., 300.)), None);
        assert_eq!(sight.box_told(place(450., 300.)), moves(50.));
    }

    #[test]
    fn a_box_the_reader_scrolled_out_of_sight_is_left_there_until_it_is_back() {
        let (mut sight, _) = opened(300., 250.);
        assert_eq!(sight.box_told(place(600., 250.)), None);
        assert_eq!(sight.box_told(place(600., 300.)), None);
        assert_eq!(sight.box_told(place(350., 300.)), None);
        assert_eq!(sight.box_told(place(350., 400.)), moves(50.));
        let (mut sight, _) = opened(300., 250.);
        let grown_as_the_reader_scrolls = place(500., 300.);
        assert_eq!(sight.box_told(grown_as_the_reader_scrolls), None);
    }

    #[test]
    fn a_box_the_page_was_turned_to_is_looked_at_once_more_before_the_page_moves() {
        let mut sight = Sight::default();
        sight.opens_turned_to();
        let first = sight.asks();
        assert_eq!(sight.box_told(place(650., 250.)), None);
        assert_eq!(sight.paper_told(place(100., 600.)), Some(Owed::Look));
        assert_ne!(sight.asks(), first);
        assert_eq!(sight.paper_told(place(100., 600.)), None);
        assert_eq!(sight.box_told(place(650., 250.)), moves(200.));
        sight.opens_turned_to();
        assert_eq!(sight.paper_told(place(100., 600.)), None);
        assert_eq!(sight.box_told(place(300., 250.)), None);
        assert_eq!(sight.box_told(place(600., 250.)), None, "scrolled away");
    }

    #[test]
    fn a_box_at_rest_asks_nothing_and_one_opened_again_is_asked_for_anew() {
        let (mut sight, _) = opened(300., 250.);
        let first = sight.asks();
        sight.rests();
        assert_eq!(sight.asks(), None);
        assert_eq!(sight.box_told(place(650., 250.)), None);
        sight.opens();
        assert!(sight.asks().is_some());
        assert_ne!(sight.asks(), first);
    }
}
