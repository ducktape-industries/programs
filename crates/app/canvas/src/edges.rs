//! Boxes and the room between them: how far what stands in the way of something new moves on, and how
//! much what stands round it grows. Down is worked out as it stands, and to the right with the axes
//! turned over.
use grida::math2::rect::Rectangle;

/// What is less apart than this is not apart.
pub const HAIR: f32 = 0.5;

/// The sides of a box on the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// What happens to one of the things that stand beside each other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moved {
    pub by: f32,
    pub grown: f32,
}

/// Something new, `gap` after the one it stands beside.
#[derive(Clone, Copy, Debug)]
pub struct Put {
    pub after: usize,
    pub is: Edges,
    pub gap: f32,
}

impl From<Rectangle> for Edges {
    fn from(rect: Rectangle) -> Edges {
        Edges {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width,
            bottom: rect.y + rect.height,
        }
    }
}

impl Edges {
    pub fn wide(self) -> f32 {
        self.right - self.left
    }

    pub fn high(self) -> f32 {
        self.bottom - self.top
    }

    pub fn from(self, [x, y]: [f32; 2]) -> Edges {
        Edges {
            left: self.left - x,
            top: self.top - y,
            right: self.right - x,
            bottom: self.bottom - y,
        }
    }

    /// The same with across and down turned over.
    pub fn turned(self) -> Edges {
        Edges {
            left: self.top,
            top: self.left,
            right: self.bottom,
            bottom: self.right,
        }
    }

    pub fn has(self, other: Edges) -> bool {
        self.left <= other.left + HAIR
            && self.top <= other.top + HAIR
            && self.right >= other.right - HAIR
            && self.bottom >= other.bottom - HAIR
    }

    /// Whether one could stand under the other.
    pub fn is_in_line_with(self, other: Edges) -> bool {
        self.left < other.right - HAIR && other.left < self.right - HAIR
    }

    pub fn is_above(self, other: Edges) -> bool {
        self.is_in_line_with(other)
            && self.bottom <= other.top + HAIR
            && self.top < other.top - HAIR
    }

    /// How far two lie over each other.
    pub fn over(self, other: Edges) -> Option<[f32; 2]> {
        let wide = self.right.min(other.right) - self.left.max(other.left);
        let high = self.bottom.min(other.bottom) - self.top.max(other.top);
        (wide > HAIR && high > HAIR).then_some([wide, high])
    }

    fn after(self, moved: Moved) -> Edges {
        Edges {
            top: self.top + moved.by,
            bottom: self.bottom + moved.by + moved.grown,
            ..self
        }
    }
}

/// The room a box keeps inside: what is the least before the first of what stands in it.
fn inset(of: Edges, within: &[Edges]) -> f32 {
    let least = |side: fn(&Edges) -> f32| within.iter().map(side).fold(f32::INFINITY, f32::min);
    let inset = (least(|edges| edges.top) - of.top).max(least(|edges| edges.left) - of.left);
    inset.max(0.)
}

/// Whether a box ends right under the last of what stands in it, as a card does and a screen doesn't.
pub fn is_snug(of: Edges, within: &[Edges]) -> bool {
    let last = within
        .iter()
        .map(|edges| edges.bottom)
        .fold(f32::MIN, f32::max);
    of.bottom - last <= inset(of, within) + HAIR
}

/// How much `of` grows for `now`, what of `was` stood in it: the room under the last keeps as it was,
/// or no less than it keeps elsewhere.
pub fn grown(of: Edges, was: &[Edges], now: &[Edges], gap: f32) -> f32 {
    if was.is_empty() {
        return 0.;
    }
    let last = |all: &[Edges]| (all.iter()).fold(f32::MIN, |last, edges| last.max(edges.bottom));
    let inset = inset(of, was);
    let room = if inset > 0. { inset } else { gap };
    let kept = (of.bottom - last(was)).min(room).max(0.);
    (last(now) + kept - of.bottom).max(0.)
}

/// What moves on and what grows among `stands` for `put`, and for what `moved` already. Each moves as
/// far as it has to and no further, and what stood under another keeps its distance from it. A box
/// round others grows with them where `grows` says that it may.
pub fn make_room(
    stands: &[Edges],
    grows: &[bool],
    put: Option<Put>,
    mut moved: Vec<Moved>,
) -> Vec<Moved> {
    // What moves one moves it after all that stands before it, so each round settles one more.
    for _ in 0..=stands.len() {
        let was = moved.clone();
        for (at, own) in stands.iter().enumerate() {
            let mut by = moved[at].by;
            for (other, edges) in stands.iter().enumerate() {
                if other == at {
                    continue;
                }
                if edges.is_above(*own) {
                    by = by.max(moved[other].by + moved[other].grown);
                }
                let is_round_it = edges.has(*own) && !own.has(*edges);
                if is_round_it {
                    by = by.max(moved[other].by);
                }
            }
            if let Some(put) = put {
                let after = stands[put.after];
                let is_next = own.top >= after.bottom - HAIR && own.is_in_line_with(put.is);
                let makes_room = is_next && at != put.after;
                if makes_room {
                    let kept = (own.top - after.bottom).min(put.gap).max(0.);
                    by = by.max(put.is.bottom + kept - own.top);
                }
            }
            moved[at].by = by;
            if grows[at] {
                let within = |other: &usize| *other != at && own.has(stands[*other]);
                let within: Vec<usize> = (0..stands.len()).filter(within).collect();
                let stood: Vec<Edges> = within.iter().map(|at| stands[*at]).collect();
                let now = within.iter().map(|at| stands[*at].after(moved[*at]));
                let put = put.filter(|put| within.contains(&put.after));
                let gap = put.map_or(0., |put| put.gap);
                let now: Vec<Edges> = now.chain(put.map(|put| put.is)).collect();
                let is = own.after(Moved { by, grown: 0. });
                let was_moved: Vec<Edges> = stood
                    .iter()
                    .map(|edges| edges.after(Moved { by, grown: 0. }))
                    .collect();
                moved[at].grown = moved[at].grown.max(grown(is, &was_moved, &now, gap));
            }
        }
        if moved == was {
            break;
        }
    }
    moved
}

/// Where the first of what stands under a box begins.
pub fn next_under(stands: &[Edges], of: Edges) -> Option<f32> {
    let under = stands.iter().filter(|edges| of.is_above(**edges));
    under.map(|edges| edges.top).min_by(f32::total_cmp)
}

/// How far each moves once `gone` is not there: what stood under it goes `up`, less than nothing, and
/// none of it nearer to what stands beside than it was.
pub fn close(stands: &[Edges], gone: Edges, up: f32) -> Vec<f32> {
    let mut order: Vec<usize> = (0..stands.len()).collect();
    order.sort_by(|one, other| stands[*one].top.total_cmp(&stands[*other].top));
    let mut by = vec![0.; stands.len()];
    for at in order {
        let own = stands[at];
        let above = (0..stands.len()).filter(|other| stands[*other].is_above(own));
        let mut beside = above
            .filter(|other| !stands[*other].is_above(gone))
            .peekable();
        let follows = gone.is_above(own) || beside.peek().is_some();
        if follows {
            by[at] = beside.map(|other| by[other]).fold(up, f32::max);
        }
    }
    by
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges(left: f32, top: f32, wide: f32, high: f32) -> Edges {
        Edges {
            left,
            top,
            right: left + wide,
            bottom: top + high,
        }
    }

    fn put(stands: &[Edges], after: usize, high: f32, gap: f32) -> Vec<Moved> {
        let own = stands[after];
        let is = edges(own.left, own.bottom + gap, 60., high);
        let still = vec![Moved::default(); stands.len()];
        let grows = vec![true; stands.len()];
        make_room(stands, &grows, Some(Put { after, is, gap }), still)
    }

    fn moves(moved: &[Moved]) -> Vec<[f32; 2]> {
        moved.iter().map(|moved| [moved.by, moved.grown]).collect()
    }

    #[test]
    fn what_stands_below_moves_only_as_far_as_the_new_one_needs() {
        let receipt = edges(0., 0., 200., 100.);
        let near = [receipt, edges(0., 112., 200., 20.)];
        assert_eq!(moves(&put(&near, 0, 28., 16.)), [[0., 0.], [44., 0.]]);
        let far = [receipt, edges(0., 200., 200., 20.)];
        assert_eq!(moves(&put(&far, 0, 28., 16.)), [[0., 0.], [0., 0.]]);
    }

    #[test]
    fn what_is_beside_stays_and_what_is_under_what_moved_keeps_its_distance() {
        let stands = [
            edges(0., 0., 200., 100.),
            edges(0., 112., 200., 20.),
            edges(0., 140., 200., 20.),
            edges(300., 112., 50., 20.),
        ];
        let moved = put(&stands, 0, 28., 16.);
        assert_eq!(moves(&moved), [[0., 0.], [44., 0.], [44., 0.], [0., 0.]]);
    }

    #[test]
    fn a_box_drawn_under_its_contents_grows_with_them_and_moves_what_is_under_it() {
        let stands = [
            edges(0., 0., 200., 100.),
            edges(16., 16., 100., 68.),
            edges(0., 112., 200., 20.),
        ];
        let moved = put(&stands, 1, 28., 8.);
        assert_eq!(moves(&moved), [[0., 36.], [0., 0.], [36., 0.]]);
    }

    #[test]
    fn a_box_with_room_to_spare_grows_only_once_it_is_full() {
        let screen = edges(0., 0., 400., 800.);
        let was = [edges(16., 16., 300., 200.)];
        let now = |bottom: f32| [was[0], edges(16., 700., 60., bottom - 700.)];
        assert_eq!(grown(screen, &was, &now(780.), 16.), 0.);
        assert_eq!(grown(screen, &was, &now(790.), 16.), 6.);
    }

    #[test]
    fn a_wide_gap_above_the_new_one_asks_no_more_room_under_it_than_the_box_keeps() {
        let card = edges(0., 0., 440., 452.);
        let was = [edges(24., 24., 392., 356.)];
        let now = [was[0], edges(334., 400., 82., 28.)];
        assert_eq!(grown(card, &was, &now, 46.), 0.);
    }

    #[test]
    fn what_stood_under_one_that_is_gone_closes_up_but_not_past_what_stands_beside_it() {
        let gone = edges(0., 40., 100., 28.);
        let stands = [
            edges(0., 0., 300., 20.),
            edges(0., 80., 100., 28.),
            edges(0., 120., 100., 28.),
            edges(200., 40., 100., 60.),
            edges(0., 160., 300., 20.),
        ];
        assert_eq!(next_under(&stands, gone), Some(80.));
        assert_eq!(close(&stands, gone, -40.), [0., -40., -40., 0., 0.]);
    }
}
