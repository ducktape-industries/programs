//! Which clock the reader goes by. An app tells a view how far its clock is from UTC and names no
//! place, and places whose clocks are alike today part in half a year, so the reader says once
//! which it is.
use calendar_contract::{Zones, ask};
use view::prelude::*;

use crate::Calendar;

#[derive(Default)]
pub(crate) struct Clocks {
    /// How many minutes the reader's clock is ahead of UTC, and when that was first seen (Unix ms).
    ahead: Option<(i32, u64)>,
    /// The places whose clock is that far ahead now, the likeliest first.
    alike: Reread<Zones>,
}

impl Clocks {
    pub(crate) fn alike(&self) -> &[String] {
        self.alike
            .ready()
            .map_or(&[], |zones| zones.names.as_slice())
    }

    pub(crate) fn is_known(&self) -> bool {
        self.alike.ready().is_some()
    }

    pub(crate) fn refused(&self) -> Option<&view::host::Error> {
        self.alike.failed()
    }

    pub(crate) fn asks_again(&mut self) {
        self.alike = Reread::default();
    }
}

impl Calendar {
    /// Asks which places have the reader's clock, once and again when that clock is another:
    /// somebody travelled, or summer time began.
    pub(crate) fn reads_clocks(&mut self, ahead: i32, cx: &mut Context<Self>) {
        let is_asked = self.clocks.ahead.is_some_and(|(asked, _)| asked == ahead);
        if !is_asked {
            self.clocks.ahead = Some((ahead, self.now));
            self.reads_alike(cx);
        }
    }

    pub(crate) fn reads_alike(&mut self, cx: &mut Context<Self>) {
        let Some((ahead, at)) = self.clocks.ahead else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.clocks.alike,
            ask::Zones {
                ahead: Some(ahead),
                at,
            },
            |zones| zones.read().unwrap_or_default(),
            Self::knows_the_clocks,
        );
    }

    fn knows_the_clocks(&mut self, cx: &mut Context<Self>) {
        self.read_days(cx);
        self.read_open(cx);
        self.begins_asked(cx);
        cx.notify();
    }

    /// The place the reader goes by: the one they said while its clock is still theirs, or the only
    /// one there is.
    pub(crate) fn zone(&self) -> Option<&str> {
        let alike = self.clocks.alike();
        if let [only] = alike {
            return Some(only);
        }
        let said = self.kept.as_ref()?.zone.as_deref()?;
        alike.iter().any(|one| one == said).then_some(said)
    }

    /// By which place the days are drawn: the reader's, and until they said it the likeliest, whose
    /// clock is the same today. A clock that no place on earth goes by draws them as UTC's.
    pub(crate) fn drawn_by(&self) -> Option<String> {
        let likeliest = self.clocks.alike().first().map(String::as_str);
        let known = self.clocks.is_known().then_some("UTC");
        self.zone().or(likeliest).or(known).map(str::to_owned)
    }

    /// Whether the reader is yet to say which place it is.
    pub(crate) fn asks_which_clock(&self) -> bool {
        !self.clocks.alike().is_empty() & self.kept.is_some() & self.zone().is_none()
    }

    pub(crate) fn goes_by(&mut self, zone: String, cx: &mut Context<Self>) {
        self.keeps(|kept| kept.zone = Some(zone), cx);
        self.read_days(cx);
        self.read_open(cx);
        self.begins_asked(cx);
        cx.notify();
    }
}
