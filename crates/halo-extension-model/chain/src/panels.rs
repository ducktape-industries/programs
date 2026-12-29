//! How much is left of the network's AI accounts, as the notifications role asks it for a phone's home
//! screen: those that answer calls now first, as a call would take them, then the rest by when each is
//! full again. Its rows say what is left of each, and its own drawing shows it.
use ::program::{Error, QueryCtx};
use abi::open::{Later, Open};
use contract::usage::FULL_IN_MILLIONTHS;
use notifier_trait::{
    Panel, PanelAbout, PanelAt, PanelDrawn, PanelFrame, PanelGroup, PanelInk, PanelMark,
    PanelPiece, PanelRoom, PanelRow, PanelStyle, PanelTone, PanelTongue, PanelWay, PanelsFor,
};

use crate::in_short::{Left, left};
use crate::sentences::PACK;
use crate::status::LABELS;
use crate::{ACCOUNTS, Held, Kept, Key, Off, State, held, ordered, readings, status};

const WHOLE: u32 = FULL_IN_MILLIONTHS as u32;
const LOW: u32 = WHOLE / 5;

struct Seen {
    name: String,
    mark: PanelMark,
    left: Option<Left>,
}

impl Seen {
    fn of(ctx: &QueryCtx, off: &mut Off, key: Key, kept: Kept) -> Result<Seen, Error> {
        let label = LABELS.get(ctx, &key)?.filter(|label| !label.is_empty());
        let windows = readings::windows(ctx, &key)?;
        let Held { account, limited } = held(ctx, off, key, kept)?;
        let restricted_until = status::restricted_until(ctx, limited);
        let ready = account.state == State::Ready;
        let left = left(windows.iter(), restricted_until, ctx.env().time);
        Ok(Seen {
            mark: match (&account.state, restricted_until) {
                (State::Lapsed(_), _) => PanelMark::Due,
                (State::Ready, None) => PanelMark::Works,
                (State::Ready, Some(_)) => PanelMark::Waits,
                (State::Waiting | State::Failed(_), _) => PanelMark::Rests,
            },
            left: left.filter(|_| ready),
            name: label.unwrap_or(account.name),
        })
    }

    fn fills(&self) -> Option<u64> {
        self.left.and_then(|left| left.fills)
    }

    fn row(&self) -> Open<PanelRow> {
        Open::from(PanelRow {
            who: None,
            text: self.name.clone(),
            mark: self.mark,
            link: None,
            line: Later(self.left.map(percent).unwrap_or_default()),
            at: Later(self.fills()),
            more: Later(0),
            press: Later(None),
            clears: Later(None),
        })
    }

    fn part(&self) -> PanelPiece {
        PanelPiece::words(
            self.left.map(percent).unwrap_or_default(),
            PanelStyle::sized(12),
        )
    }

    fn bar(&self) -> PanelPiece {
        let part = self.left.map_or(0, |left| left.part);
        PanelPiece::Bar {
            part,
            ink: PanelInk::of(match part < LOW {
                true => PanelTone::Warning,
                false => PanelTone::Good,
            }),
            thick: 6,
        }
    }

    /// Its name over its bar, and what is left of it, or once nothing is, when it is full again.
    fn narrow(&self) -> PanelPiece {
        let empty = self.left.filter(|left| left.part == 0);
        let end = match empty.and_then(|left| left.fills) {
            Some(fills) => PanelPiece::time(fills, PanelStyle::sized(12).quiet()),
            None => self.part(),
        };
        let name = PanelPiece::words(&self.name, PanelStyle::sized(12));
        let said = PanelPiece::across(6, vec![name, PanelPiece::Space, end]);
        PanelPiece::down(3, vec![said, self.bar()])
    }

    fn whole(&self) -> PanelPiece {
        let name = PanelPiece::words(&self.name, PanelStyle::sized(13));
        let fills = self.fills();
        let fills = fills.map(|at| PanelPiece::time(at, PanelStyle::sized(13).quiet()));
        let said = [name, PanelPiece::Space, self.part()].into_iter();
        let said = PanelPiece::across(8, said.chain(fills).collect());
        PanelPiece::down(4, vec![said, self.bar()])
    }
}

fn percent(left: Left) -> String {
    format!("{}%", left.part / (WHOLE / 100))
}

fn drawn(seen: &[Seen], count: &str) -> Vec<Open<PanelDrawn>> {
    let parts: Vec<u32> = (seen.iter().filter_map(|seen| seen.left))
        .map(|left| left.part)
        .collect();
    if parts.is_empty() {
        return Vec::new();
    }
    let sum: u64 = parts.iter().copied().map(u64::from).sum();
    let average = u32::try_from(sum / parts.len() as u64).unwrap_or(WHOLE);
    let on_average = percent(Left {
        part: average,
        fills: None,
    });
    let ring = |ink: PanelTone, thick: u8, size: u8| PanelPiece::Ring {
        part: average,
        ink: PanelInk::of(ink),
        thick,
        of: Some(PanelPiece::words(&on_average, PanelStyle::sized(size).bold()).into()),
    };
    let head = || {
        let (title, also) = PanelTongue::each(&PACK, || say!(ai_accounts));
        let title = PanelPiece::said(title, also, PanelStyle::sized(13).bold().quiet());
        let count = PanelPiece::words(count, PanelStyle::sized(13).bold());
        PanelPiece::across(6, vec![title, PanelPiece::Space, count])
    };
    let empty = seen
        .iter()
        .filter(|seen| seen.left.is_some_and(|left| left.part == 0));
    let next = empty.filter_map(Seen::fills).min().map(|at| {
        let (said, also) = PanelTongue::each(&PACK, || say!(next_full));
        let said = PanelPiece::said(said, also, PanelStyle::sized(11).quiet());
        let at = PanelPiece::time(at, PanelStyle::sized(11));
        PanelPiece::across(6, vec![said, PanelPiece::Space, at])
    });
    let small = [head(), ring(PanelTone::Good, 10, 20)]
        .into_iter()
        .chain(next);
    let small = PanelPiece::Group(PanelGroup {
        gap: 7,
        at: PanelAt::Middle,
        ..PanelGroup::along(PanelWay::Down, small.collect())
    });
    let column = |some: &[Seen]| {
        PanelPiece::Group(PanelGroup {
            gap: 7,
            fills: true,
            ..PanelGroup::along(PanelWay::Down, some.iter().map(Seen::narrow).collect())
        })
    };
    let shown = &seen[..seen.len().min(8)];
    let columns = shown.chunks(4).map(column).collect();
    let medium = PanelPiece::down(8, vec![head(), PanelPiece::across(20, columns)]);
    let whole = |many: usize| {
        let rows = seen.iter().take(many).map(Seen::whole);
        PanelPiece::down(9, [head()].into_iter().chain(rows).collect())
    };
    let large = PanelPiece::Fits([9, 7, 5].map(whole).map(Open::from).to_vec());
    let strip = seen.iter().take(3).map(|seen| {
        let name = PanelPiece::words(&seen.name, PanelStyle::sized(14));
        PanelPiece::across(6, vec![name, PanelPiece::Space, seen.part()])
    });
    let line = PanelPiece::words(format!("AI {on_average}"), PanelStyle::sized(14));
    vec![
        PanelDrawn::of(PanelFrame::Small, small),
        PanelDrawn::of(PanelFrame::Medium, medium),
        PanelDrawn::of(PanelFrame::Large, large),
        PanelDrawn::of(PanelFrame::Circle, ring(PanelTone::Plain, 6, 16)),
        PanelDrawn::of(PanelFrame::Strip, PanelPiece::down(1, strip.collect())),
        PanelDrawn::of(PanelFrame::Line, line),
    ]
}

pub(crate) fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Panel>, Error> {
    let mut providers: Vec<String> = Vec::new();
    for ((provider, _), _) in ACCOUNTS.all(ctx)? {
        if !providers.contains(&provider) {
            providers.push(provider);
        }
    }
    let mut off = Off::default();
    let mut seen = Vec::new();
    for provider in providers {
        for (key, kept) in ordered(ctx, &provider)? {
            seen.push(Seen::of(ctx, &mut off, key, kept)?);
        }
    }
    if seen.is_empty() {
        return Ok(Vec::new());
    }
    seen.sort_by_key(|seen| match seen.mark {
        PanelMark::Works => (0, 0),
        PanelMark::Waits => (1, seen.fills().unwrap_or(u64::MAX)),
        _ => (2, 0),
    });
    let answers = seen.iter().filter(|seen| seen.mark == PanelMark::Works);
    let count = format!("{}/{}", answers.count(), seen.len());
    let (title, titles) = PanelTongue::each(&PACK, || say!(ai_accounts));
    let panel = Panel {
        name: "accounts".into(),
        title,
        room: PanelRoom::Square,
        rows: seen.iter().take(of.rows.into()).map(Seen::row).collect(),
        link: ducklink::path(&ctx.env().program, &[]),
        titles: Later(titles),
        about: Later(Some(PanelAbout::Levels)),
        progress: Later(None),
        drawn: Later(drawn(&seen, &count)),
        count: Some(count),
    };
    Ok(vec![panel])
}
