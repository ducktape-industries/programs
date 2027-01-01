//! Which clock the reader goes by: their device's, until they say another city's. An app tells a view
//! how far its clock is from UTC and names no place, and places whose clocks are alike today part in
//! half a year, so the place of a device is the likeliest one in the country it is set to.
use recurring::zones::{Zone, alike};
use view::prelude::*;

use crate::days::{Day, FULL, Minute};
use crate::offers::Over;
use crate::{Calendar, places};

/// How far apart a year of clocks is looked at (ms), often enough to meet each summer time.
const MONTH: i64 = 30 * 24 * 60 * 60 * 1000;

/// Where a device is, as far as it can be known.
struct Here {
    /// How many minutes its clock is ahead of UTC.
    ahead: i32,
    /// UTC for a clock that no place on earth goes by.
    zone: Zone,
    /// Every place it could be in has this clock all year.
    is_sure: bool,
}

#[derive(Default)]
pub(crate) struct Clocks {
    /// The country the device is set to.
    pub(crate) country: Option<String>,
    here: Option<Here>,
    /// The place the reader said.
    said: Option<Zone>,
}

fn goes_alike(one: &Zone, other: &str, at: i64) -> bool {
    let year = (0..=12).map(|month| at + month * MONTH);
    let other = Zone::named(other);
    other.is_ok_and(|other| year.into_iter().all(|at| one.ahead(at) == other.ahead(at)))
}

impl Here {
    fn of(ahead: i32, at: i64, country: Option<&str>) -> Here {
        let mut among = alike(ahead, at);
        let theirs = country.map(places::zones_of).unwrap_or_default();
        if among.iter().any(|zone| theirs.contains(zone)) {
            among.retain(|zone| theirs.contains(zone));
        }
        let first = among.first().and_then(|zone| Zone::named(zone).ok());
        let zone = first.unwrap_or_else(Zone::utc);
        Here {
            ahead,
            is_sure: among.iter().all(|other| goes_alike(&zone, other, at)),
            zone,
        }
    }
}

impl Clocks {
    fn zone(&self) -> Option<&Zone> {
        self.said.as_ref().or(Some(&self.here.as_ref()?.zone))
    }
}

impl Calendar {
    /// The place whose clock the days are drawn by, once it is known whether the reader said one.
    pub(crate) fn zone(&self) -> Option<&'static str> {
        self.kept.as_ref()?;
        self.clocks.zone().map(Zone::name)
    }

    /// The place the device is in.
    pub(crate) fn zone_here(&self) -> Option<&'static str> {
        self.clocks.here.as_ref().map(|here| here.zone.name())
    }

    pub(crate) fn goes_by_the_device(&self) -> bool {
        self.clocks.said.is_none()
    }

    /// Whether the days are drawn by another clock than the device shows.
    pub(crate) fn is_elsewhere(&self) -> bool {
        let clocks = &self.clocks;
        let both = clocks.said.as_ref().zip(clocks.here.as_ref());
        both.is_some_and(|(said, here)| said.ahead(self.now as i64) != here.ahead)
    }

    /// Whether an event that is made now has to say which place's clock it goes by, since that isn't
    /// the one its maker sees everywhere else, or may be another place's.
    pub(crate) fn names_the_clock(&self) -> bool {
        let here = self.clocks.here.as_ref();
        let is_guessed = self.goes_by_the_device() & here.is_some_and(|here| !here.is_sure);
        self.is_elsewhere() | is_guessed
    }

    /// What a place's clock says now.
    pub(crate) fn hour_in(&self, zone: &str) -> Option<Minute> {
        let zone = Zone::named(zone).ok()?;
        Some(Self::clock_in(&zone, self.now)?.1)
    }

    /// The day and minute by the reader's clock, using the offset then, not today's.
    pub(crate) fn clock_at(&self, at: u64) -> Option<(Day, Minute)> {
        Self::clock_in(self.clocks.zone()?, at)
    }

    fn clock_in(zone: &Zone, at: u64) -> Option<(Day, Minute)> {
        let at = i64::try_from(at).ok()?;
        let minutes = at / 60_000 + i64::from(zone.ahead(at));
        let full = i64::from(FULL);
        Some((
            Day::try_from(minutes.div_euclid(full)).ok()?,
            minutes.rem_euclid(full) as Minute,
        ))
    }

    /// The device's clock is so many minutes ahead. Whether that is another than before: somebody
    /// travelled, or summer time began.
    pub(crate) fn hears_the_clock(&mut self, ahead: i32) -> bool {
        let is_as_before = self
            .clocks
            .here
            .as_ref()
            .is_some_and(|here| here.ahead == ahead);
        if !is_as_before {
            let country = self.clocks.country.as_deref();
            self.clocks.here = Some(Here::of(ahead, self.now as i64, country));
        }
        !is_as_before
    }

    /// Reads the day and the minute off the clock the reader goes by.
    pub(crate) fn reads_the_clock(&mut self) {
        if let Some(now) = self.clock_at(self.now) {
            (self.today, self.minute) = now;
        }
    }

    /// Takes up the place the reader's device kept.
    pub(crate) fn takes_the_place(&mut self) {
        let said = self.kept.as_ref().and_then(|kept| kept.zone.as_deref());
        self.clocks.said = said.and_then(|zone| Zone::named(zone).ok());
        self.reads_the_clock();
    }

    /// The reader goes by this place's clock from now on, or by their device's again.
    pub(crate) fn goes_by(&mut self, zone: Option<&'static str>, cx: &mut Context<Self>) {
        self.keeps(|kept| kept.zone = zone.map(str::to_owned), cx);
        self.takes_the_place();
        let zone = self.zone();
        let form = self.form.as_mut().filter(|form| form.is_new());
        if let Some((form, zone)) = form.zip(zone) {
            form.zone = zone.to_owned();
        }
        self.over = None;
        self.goes_by_another_clock(cx);
    }

    /// Everything that is drawn by a clock is asked for by the one that holds now. Nothing that was read
    /// by another stands meanwhile: a time taken from it would be sent as one of this clock.
    pub(crate) fn goes_by_another_clock(&mut self, cx: &mut Context<Self>) {
        if self.held.zone().is_some_and(|was| Some(was) != self.zone()) {
            self.open.whole = Reread::default();
            self.drag = None;
            self.over.take_if(|over| matches!(over, Over::Move(_)));
        }
        self.finds_its_place();
        self.read_days(cx);
        self.read_open(cx);
        self.the_form_moved(cx);
        self.begins_asked(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 31 December 2026, when it is summer in the south.
    const AT: i64 = 1_798_675_200_000;

    fn here(ahead: i32, country: Option<&str>) -> (&'static str, bool) {
        let here = Here::of(ahead, AT, country);
        (here.zone.name(), here.is_sure)
    }

    #[test]
    fn a_device_is_in_the_country_it_is_set_to() {
        assert_eq!(here(13 * 60, Some("NZ")), ("Pacific/Auckland", true));
        assert_eq!(here(60, Some("DE")), ("Europe/Berlin", true));
        assert_eq!(here(9 * 60, Some("KR")), ("Asia/Seoul", true));
        // set to another country than it is in, so any place with its clock may be meant
        let (zone, is_sure) = here(13 * 60, Some("KR"));
        assert_eq!(Zone::named(zone).unwrap().ahead(AT), 13 * 60);
        assert!(!is_sure, "Auckland and Tonga part in April");
        assert_eq!(here(13 * 60 + 7, None).0, "UTC");
    }

    #[test]
    fn a_country_with_two_clocks_alike_today_leaves_it_open() {
        // Denver has summer time and Phoenix has none
        assert_eq!(here(-7 * 60, Some("US")), ("America/Denver", false));
    }
}
