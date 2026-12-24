//! The faces of Now: an agent at work inside a rim that goes round, one at rest asleep, and one that
//! goes from the first to the second before the reader's eyes, or back.
use identity_contract::Being;
use view::StyleRefinement;
use view::design::{CHANGE, Rim, SINK, Stirs, rem};
use view::faces::Known;
use view::motion::Pose;
use view::prelude::*;

use super::Look;
use super::measures::{Measures, SLEEPER};
use crate::Now;

struct Stands {
    side: f64,
    middle: [f64; 2],
}

impl Stands {
    fn at_work(measures: &Measures) -> Self {
        let half = measures.face / 2.;
        Self {
            side: measures.face,
            middle: [half, measures.above + half],
        }
    }

    fn at_rest(measures: &Measures) -> Self {
        let half = measures.rest_face / 2.;
        Self {
            side: measures.rest_face,
            middle: [half, measures.rest_above + 1. + half],
        }
    }

    fn seen_from(&self, there: &Stands) -> Pose {
        let off = |axis: usize| (self.middle[axis] - there.middle[axis]) as f32;
        Pose {
            scale: Some((self.side / there.side) as f32),
            translate: Some([off(0), off(1)]),
            ..Default::default()
        }
    }
}

impl Now {
    pub(super) fn is_an_agent(&self, account: u64) -> bool {
        let being = self.accounts.faces().of(account).being;
        matches!(being, Known::Is(Being::Agent { .. }))
    }

    pub(super) fn face_at_work(&self, agent: u64, called: Option<u64>, look: &Look) -> AnyElement {
        let (theme, measures) = (&look.theme, &look.measures);
        let size = rem(measures.face);
        let stirs = Stirs::AtWork {
            called: called.is_some(),
        };
        let worn = self.accounts.faces().stirring(agent, Some(stirs));
        let face = design::stirring(worn, size, theme);
        let face = design::rimmed(
            format!("now-{agent}-face"),
            face,
            size,
            Some(Rim::Runs),
            theme,
        );
        let Some(times) = called else {
            return face.into_any_element();
        };
        let slept = Stands::at_rest(measures).seen_from(&Stands::at_work(measures));
        div()
            .id(("called", times))
            .flex_none()
            .size(size)
            .motion(design::comes_from(slept, CHANGE))
            .child(face)
            .into_any_element()
    }

    pub(super) fn face_at_rest(
        &self,
        account: u64,
        finished: Option<u64>,
        is_told: bool,
        look: &Look,
    ) -> AnyElement {
        let measures = &look.measures;
        let worked = Stands::at_work(measures).seen_from(&Stands::at_rest(measures));
        let finished = finished.map(|times| (times, worked));
        self.sleeper(account, measures.rest_face, finished, is_told, look)
    }

    pub(super) fn sleeper_in_a_row(
        &self,
        agent: u64,
        finished: Option<u64>,
        look: &Look,
    ) -> AnyElement {
        let finished = finished.map(|times| (times, Pose::default()));
        self.sleeper(agent, SLEEPER, finished, true, look)
    }

    fn sleeper(
        &self,
        account: u64,
        side: f64,
        finished: Option<(u64, Pose)>,
        is_told: bool,
        look: &Look,
    ) -> AnyElement {
        let theme = &look.theme;
        let size = rem(side);
        let stirs = is_told.then_some(match finished {
            Some(_) => Stirs::Finished,
            None => Stirs::Asleep { nods_off: None },
        });
        let worn = self.accounts.faces().stirring(account, stirs);
        let face = design::stirring(worn, size, theme);
        let Some((times, worked)) = finished else {
            return face.into_any_element();
        };
        let rim = Some(Rim::Finished(times));
        let rim = design::rimmed("closes", div().size(size), size, rim, theme);
        let seen = StyleRefinement::default().opacity(1.);
        let rim = div()
            .id("leaves")
            .absolute()
            .inset_0()
            .opacity(0.)
            .motion(design::clears_from(seen, SINK))
            .child(rim);
        let snores = stirs.and_then(Stirs::nods_off);
        let snores = snores.map(|after_ms| design::snores(after_ms, size, theme));
        div()
            .id(("finished", times))
            .relative()
            .flex_none()
            .size(size)
            .motion(design::comes_from(worked, SINK))
            .child(face)
            .child(rim)
            .children(snores)
            .into_any_element()
    }
}
