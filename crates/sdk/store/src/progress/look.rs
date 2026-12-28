//! How a thing that moves looks: on a card of a lock screen, whose words come by a push and so are short,
//! and on a widget that shows it alone. A program sends this look as its own or one it draws itself, and a
//! device draws it for a program that sends none.
use abi::open::Open;
use sentence::say;

use super::{Progress, StageMark, Tone, cut};
use crate::drawn::{
    PanelAt, PanelColor, PanelDrawn, PanelFrame, PanelGroup, PanelInk, PanelPiece, PanelStyle,
    PanelTime, PanelTone, PanelTongue, PanelWay,
};
use crate::sentences::PACK;

/// The most bytes of a line and of a stage's name on a card: more than one line of it shows.
const LINE: usize = 120;
const NAME: usize = 40;
const WHOLE: u32 = 1_000_000;
/// A part of a colour squared, near what light it gives.
const FULL: u64 = 255 * 255;
const READS_ON_BLACK: u64 = FULL * 175 / 1000;

/// `name` is that of the one who does it.
pub fn look(progress: &Progress, name: Option<&str>) -> Vec<Open<PanelDrawn>> {
    let shown = Shown {
        progress,
        name,
        ink: tinted(progress),
    };
    let tail = PanelStyle {
        ink: shown.ink,
        ..PanelStyle::sized(14).bold()
    };
    let sized = [
        (PanelFrame::Small, Some(shown.small())),
        (PanelFrame::Medium, Some(shown.medium())),
        (PanelFrame::Strip, Some(shown.strip())),
        (PanelFrame::Card, Some(shown.card())),
        (PanelFrame::Sign, shown.sign()),
        (PanelFrame::Tail, shown.end(tail)),
    ];
    let drawn = sized.into_iter();
    drawn
        .filter_map(|(frame, piece)| Some(PanelDrawn::of(frame, piece?)))
        .collect()
}

struct Shown<'a> {
    progress: &'a Progress,
    name: Option<&'a str>,
    ink: PanelInk,
}

impl Shown<'_> {
    fn small(&self) -> PanelPiece {
        self.widget(vec![self.title(14, 4)], 12)
    }

    fn medium(&self) -> PanelPiece {
        let line = self.line(13, 3, usize::MAX);
        let said = [Some(self.title(16, 2)), line];
        self.widget(said.into_iter().flatten().collect(), 13)
    }

    fn widget(&self, said: Vec<PanelPiece>, size: u8) -> PanelPiece {
        let quiet = PanelStyle::sized(13).quiet();
        let name = self.name.map(|name| PanelPiece::words(name, quiet));
        let head = [
            self.face(20),
            name,
            Some(PanelPiece::Space),
            self.end(quiet),
        ];
        let mut shown = vec![
            row(7, head.into_iter().flatten().collect()),
            PanelPiece::down(3, said),
            PanelPiece::Space,
        ];
        if let Some(stage) = self.under_way() {
            let stage = PanelPiece::words(called(stage), PanelStyle::sized(size).bold());
            shown.push(PanelPiece::down(5, vec![stage, self.steps()]));
        }
        PanelPiece::down(8, shown)
    }

    fn strip(&self) -> PanelPiece {
        let Some(stage) = self.under_way() else {
            return self.title(14, 3);
        };
        let small = PanelStyle::sized(12);
        let way = [
            Some(PanelPiece::words(stage.name.as_str(), small)),
            Some(PanelPiece::Space),
            self.end(small),
        ];
        let way = row(6, way.into_iter().flatten().collect());
        PanelPiece::down(3, vec![self.title(14, 2), way, self.steps()])
    }

    fn card(&self) -> PanelPiece {
        let title = PanelStyle::sized(16).bold();
        let title = PanelPiece::words(short(&self.progress.title, LINE), title);
        let said = [Some(title), self.line(14, 1, LINE)];
        let said = PanelPiece::Group(PanelGroup {
            gap: 2,
            fills: true,
            ..PanelGroup::along(PanelWay::Down, said.into_iter().flatten().collect())
        });
        let head = [
            self.face(40),
            Some(said),
            self.end(PanelStyle::sized(14).bold()),
        ];
        let mut card = vec![row(12, head.into_iter().flatten().collect())];
        if self.goes() {
            card.push(self.way());
        }
        PanelPiece::down(14, card)
    }

    fn sign(&self) -> Option<PanelPiece> {
        let stage = self.progress.stages.get(self.at());
        let icon = stage.filter(|_| self.progress.over.is_none());
        match icon.and_then(|stage| stage.icon.as_deref()) {
            Some(icon) => Some(PanelPiece::words(icon, PanelStyle::sized(15))),
            None => self.face(22),
        }
    }

    fn face(&self, side: u8) -> Option<PanelPiece> {
        let account = self.progress.who?;
        Some(PanelPiece::Face { account, side })
    }

    fn title(&self, size: u8, lines: u8) -> PanelPiece {
        let style = PanelStyle {
            lines,
            ..PanelStyle::sized(size).bold()
        };
        PanelPiece::words(self.progress.title.as_str(), style)
    }

    /// Who finished it, or what is said of it now, in `most` bytes.
    fn line(&self, size: u8, lines: u8, most: usize) -> Option<PanelPiece> {
        let style = PanelStyle {
            lines,
            ..PanelStyle::sized(size).quiet()
        };
        let over = self.progress.over.as_ref();
        let done = over.is_some_and(|over| over.tone == Tone::Good);
        if let Some(name) = self.name.filter(|_| done) {
            let style = PanelStyle {
                ink: self.ink,
                ..style
            };
            let (said, also) = PanelTongue::each(&PACK, || say!(name_finished_it, name));
            return Some(PanelPiece::said(said, also, style));
        }
        let said = match over {
            Some(over) if self.progress.line.is_empty() => over.word.as_str(),
            _ => self.progress.line.as_str(),
        };
        (!said.is_empty()).then(|| PanelPiece::words(short(said, most), style))
    }

    /// How long it runs, which stage it is at, or that it is over.
    fn end(&self, style: PanelStyle) -> Option<PanelPiece> {
        if let Some(over) = &self.progress.over {
            let done = PanelStyle {
                ink: self.ink,
                ..style.bold()
            };
            return Some(match over.tone {
                Tone::Good => PanelPiece::words("✓", done),
                _ => {
                    let (said, also) = PanelTongue::each(&PACK, || say!(over));
                    PanelPiece::said(said, also, style)
                }
            });
        }
        if let Some(at) = self.progress.running {
            let how = PanelTime::Runs;
            return Some(PanelPiece::Time { at, how, style });
        }
        let many = self.progress.stages.len();
        let at = self.at().saturating_add(1).min(many);
        (many > 0).then(|| PanelPiece::words(format!("{at}/{many}"), style))
    }

    /// Whether it goes by stages, and not by how long it runs.
    fn goes(&self) -> bool {
        !self.progress.stages.is_empty() && self.progress.running.is_none()
    }

    fn at(&self) -> usize {
        usize::try_from(self.progress.at).unwrap_or(usize::MAX)
    }

    fn under_way(&self) -> Option<&StageMark> {
        let goes = self.goes() && self.progress.over.is_none();
        let last = self.progress.stages.len().checked_sub(1)?;
        let stage = self.progress.stages.get(self.at().min(last));
        stage.filter(|_| goes)
    }

    /// How much of the way is behind it, the stage under way counted half done.
    fn behind(&self) -> u32 {
        let halves = u64::from(self.progress.at) * 2 + 1;
        let whole = (self.progress.stages.len() as u64 * 2).max(1);
        let part = halves * u64::from(WHOLE) / whole;
        u32::try_from(part).map_or(WHOLE, |part| part.min(WHOLE))
    }

    fn steps(&self) -> PanelPiece {
        let step = |place: usize| PanelPiece::Bar {
            part: match place <= self.at() {
                true => WHOLE,
                false => 0,
            },
            ink: self.ink,
            thick: 5,
        };
        PanelPiece::across(3, (0..self.progress.stages.len()).map(step).collect())
    }

    /// A bar as far as it is, over the names of the stages, of more than three those next to the one under way.
    fn way(&self) -> PanelPiece {
        let stages = &self.progress.stages;
        let now = self.at().min(stages.len().saturating_sub(1));
        let from = now.saturating_sub(1).min(stages.len().saturating_sub(3));
        let named = |(place, stage): (usize, &StageMark)| {
            let style = PanelStyle {
                bold: place == now,
                ink: match place <= self.at() {
                    true => PanelInk::PLAIN,
                    false => PanelInk::QUIET,
                },
                ..PanelStyle::sized(12)
            };
            let name = PanelPiece::words(short(&called(stage), NAME), style);
            PanelPiece::Group(PanelGroup {
                fills: true,
                ..PanelGroup::along(PanelWay::Down, vec![name])
            })
        };
        let names = stages.iter().enumerate().skip(from).take(3).map(named);
        let bar = PanelPiece::Bar {
            part: self.behind(),
            ink: self.ink,
            thick: 8,
        };
        PanelPiece::down(10, vec![bar, PanelPiece::across(8, names.collect())])
    }
}

/// Pieces beside each other over all the width there is.
fn row(gap: u8, of: Vec<PanelPiece>) -> PanelPiece {
    PanelPiece::Group(PanelGroup {
        gap,
        at: PanelAt::Middle,
        fills: true,
        ..PanelGroup::along(PanelWay::Across, of)
    })
}

fn called(stage: &StageMark) -> String {
    match &stage.icon {
        Some(icon) => format!("{icon} {}", stage.name),
        None => stage.name.clone(),
    }
}

fn short(text: &str, most: usize) -> String {
    let mut text = text.to_owned();
    let excess = text.len().saturating_sub(most);
    cut(&mut text, excess);
    text
}

/// The colour of how it ended, of the stage under way, or a device's own.
fn tinted(progress: &Progress) -> PanelInk {
    if let Some(over) = &progress.over {
        return PanelInk::of(match over.tone {
            Tone::Quiet => PanelTone::Quiet,
            Tone::Good => PanelTone::Good,
            Tone::Warning => PanelTone::Warning,
            Tone::Danger => PanelTone::Danger,
        });
    }
    let at = usize::try_from(progress.at).unwrap_or(usize::MAX);
    let color = progress.stages.get(at).and_then(|stage| stage.color);
    PanelInk {
        tone: PanelTone::Accent,
        own: color.map(|light| PanelColor {
            light,
            dark: lit(light),
        }),
    }
}

/// `color` as light as reads on black.
fn lit(color: [u8; 3]) -> [u8; 3] {
    let light = color.map(|part| u64::from(part).pow(2));
    let [red, green, blue] = light;
    let gives = (2126 * red + 7152 * green + 722 * blue) / 10_000;
    if gives >= READS_ON_BLACK {
        return color;
    }
    let lifted = |part: u64| part + (FULL - part) * (READS_ON_BLACK - gives) / (FULL - gives);
    light.map(|part| u8::try_from(lifted(part).isqrt()).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_colour_is_lifted_until_it_reads_on_black_and_a_light_one_is_left() {
        assert_eq!(lit([0x6d, 0x3f, 0xd0]), [0x78, 0x54, 0xd2]);
        assert_eq!(lit([0, 0, 0]), [0x6a; 3]);
        assert_eq!(lit([0x5b, 0xd1, 0x6b]), [0x5b, 0xd1, 0x6b]);
        assert_eq!(lit([255; 3]), [255; 3]);
    }

    fn progress(at: u32) -> Progress {
        let stage = |name: &str| StageMark {
            name: name.into(),
            icon: None,
            color: None,
        };
        Progress {
            title: "출시 노트 쓰기".into(),
            who: Some(21),
            line: String::new(),
            stages: ["조사", "그림", "만들기", "검토", "출시"]
                .map(stage)
                .to_vec(),
            at,
            running: None,
            over: None,
            drawn: Default::default(),
        }
    }

    /// The words of the drawing for `frame`, and its bars.
    fn drawn(progress: &Progress, frame: PanelFrame) -> (Vec<String>, Vec<u32>) {
        fn read(piece: &Open<PanelPiece>, words: &mut Vec<String>, bars: &mut Vec<u32>) {
            match piece.read().unwrap() {
                PanelPiece::Group(group) => {
                    group.of.iter().for_each(|piece| read(piece, words, bars));
                }
                PanelPiece::Words { text, .. } => words.push(text),
                PanelPiece::Bar { part, .. } => bars.push(part),
                _ => {}
            }
        }
        let (mut words, mut bars) = (Vec::new(), Vec::new());
        let looks = look(progress, Some("tech")).into_iter();
        let mut looks = looks.filter_map(|drawn| drawn.read());
        if let Some(look) = looks.find(|drawn| drawn.frame == frame) {
            read(&look.piece, &mut words, &mut bars);
        }
        (words, bars)
    }

    #[test]
    fn a_card_says_the_stages_next_to_the_one_under_way_under_a_bar_as_far_as_it_is() {
        let card = |at| drawn(&progress(at), PanelFrame::Card);
        let says = |words: [&str; 5], part| (words.map(str::to_owned).to_vec(), vec![part]);
        assert_eq!(
            card(2),
            says(["출시 노트 쓰기", "3/5", "그림", "만들기", "검토"], 500_000)
        );
        assert_eq!(
            card(0),
            says(["출시 노트 쓰기", "1/5", "조사", "그림", "만들기"], 100_000)
        );
        assert_eq!(
            card(4),
            says(["출시 노트 쓰기", "5/5", "만들기", "검토", "출시"], 900_000)
        );
        let (tail, _) = drawn(&progress(2), PanelFrame::Tail);
        assert_eq!(tail, ["3/5"]);
        let (words, steps) = drawn(&progress(1), PanelFrame::Small);
        assert_eq!(words, ["tech", "2/5", "출시 노트 쓰기", "그림"]);
        assert_eq!(steps, [WHOLE, WHOLE, 0, 0, 0]);
    }

    #[test]
    fn a_thing_that_is_over_says_who_finished_it_or_how_it_ended() {
        let over = |word: &str, tone| Progress {
            over: Some(super::super::Over {
                word: word.into(),
                tone,
                stays: 0,
            }),
            stages: Vec::new(),
            ..progress(5)
        };
        let card = |progress: &Progress| drawn(progress, PanelFrame::Card).0;
        let done = over("Done", Tone::Good);
        assert_eq!(card(&done), ["출시 노트 쓰기", "tech finished it", "✓"]);
        let left = over("Cancelled", Tone::Quiet);
        assert_eq!(card(&left), ["출시 노트 쓰기", "Cancelled", "Over"]);
    }

    #[test]
    fn a_thing_that_runs_counts_on_at_its_end_and_has_no_way_to_go() {
        let call = Progress {
            running: Some(1_798_000_000_500),
            ..progress(0)
        };
        assert_eq!(
            drawn(&call, PanelFrame::Card),
            (vec![call.title.clone()], vec![])
        );
        let tail = look(&call, None).pop().unwrap().read().unwrap();
        let PanelPiece::Time { at, how, .. } = tail.piece.read().unwrap() else {
            panic!("it counts on");
        };
        assert_eq!(
            (tail.frame, at, how),
            (PanelFrame::Tail, 1_798_000_000_500, PanelTime::Runs)
        );
    }
}
