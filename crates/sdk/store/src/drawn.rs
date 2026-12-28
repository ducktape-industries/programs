//! The look a program gives what stands of it outside the app, a panel or how far along one thing is: a
//! drawing for each size it draws, made of a few pieces every device knows how to draw, so a new look
//! needs no new build of an app.
//!
//! A device leaves out a piece it has no name for, with all the piece holds, and whatever stands deeper
//! than `DEEPEST` or after the first `MOST` pieces of one drawing.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, BlobId};
use sentence::kit::Pack;

pub const DEEPEST: usize = 12;
pub const MOST: usize = 200;

abi::words! {
    pub enum PanelFrame {
        /// A square of a home screen or a desktop.
        Small = 0,
        /// Two squares beside each other.
        Medium = 1,
        /// Two squares by two.
        Large = 2,
        /// A round one of a lock screen, which draws what stands on it in one colour.
        Circle = 3,
        /// A wide one of a lock screen, in one colour too.
        Strip = 4,
        /// The line over a lock screen's clock: the words of the drawing alone, one after another.
        Line = 5,
        /// A card of a lock screen, as wide as the screen and as high as what it holds.
        Card = 6,
        /// The one sign of that card, where there is no room for the card.
        Sign = 7,
        /// A few letters or a time across from that sign.
        Tail = 8,
    }
}

abi::words! {
    /// A colour by what it says, which each device has its own for, on a light ground and on a dark one.
    pub enum PanelTone {
        Plain = 0,
        Quiet = 1,
        Accent = 2,
        Good = 3,
        Warning = 4,
        Danger = 5,
    }
}

abi::words! {
    pub enum PanelWay {
        Across = 0,
        Down = 1,
        /// Over one another, the first of them undermost.
        Over = 2,
    }
}

abi::words! {
    pub enum PanelAt {
        Start = 0,
        Middle = 1,
        End = 2,
    }
}

abi::words! {
    pub enum PanelTime {
        /// As a clock or a calendar says it, in the time zone and the words of whoever reads it.
        Said = 0,
        /// How long until then or since, which counts on by itself.
        Counts = 1,
        /// The same as a clock says it that runs, by the second.
        Runs = 2,
    }
}

abi::words! {
    pub enum PanelGraph {
        Bars = 0,
        Line = 1,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelDrawn {
    pub frame: PanelFrame,
    /// Behind it all, and none for the device's own.
    pub ground: Option<PanelInk>,
    pub piece: Open<PanelPiece>,
}

/// What one press does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelPress {
    /// What the press says, whole, in the words of the one who presses.
    pub says: String,
    /// An op of the program whose drawing or row it stands on, which a device sends to that program
    /// alone, signed by the one it is shown to.
    pub op: Vec<u8>,
}

/// A tone, or a colour of the program's own in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelInk {
    pub tone: PanelTone,
    pub own: Option<PanelColor>,
}

/// Red, green and blue, on a light ground and on a dark one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelColor {
    pub light: [u8; 3],
    pub dark: [u8; 3],
}

/// How words stand. Lengths here and in every piece are in points, a phone's body text being 17.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelStyle {
    /// Where the reader's text is at its usual size: it grows with theirs.
    pub size: u8,
    pub bold: bool,
    pub ink: PanelInk,
    /// How many lines they take at most, 0 for as many as they need.
    pub lines: u8,
}

/// What a program says in English, in another language, by its tag, like ko: a device shows the one its
/// reader picked. Someone's own words, such as a title they wrote, are said in none but theirs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelTongue {
    pub tag: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum PanelPiece {
    Group(PanelGroup),
    Words {
        text: String,
        also: Vec<PanelTongue>,
        style: PanelStyle,
    },
    /// A time (ms).
    Time {
        at: u64,
        how: PanelTime,
        style: PanelStyle,
    },
    /// The face of an account, round.
    Face {
        account: AccountNumber,
        side: u8,
    },
    /// A square of a picture, whose file is these blobs one after another.
    Picture {
        blobs: Vec<BlobId>,
        side: u8,
        round: u8,
    },
    /// How much of something there is, in millionths, along a line as long as the room.
    Bar {
        part: u32,
        ink: PanelInk,
        thick: u8,
    },
    /// The same around a ring as wide as the room, with something in it.
    Ring {
        part: u32,
        ink: PanelInk,
        thick: u8,
        of: Option<Open<PanelPiece>>,
    },
    /// Values beside each other over the whole room, the greatest of them as high as it is.
    Graph {
        values: Vec<u32>,
        how: PanelGraph,
        ink: PanelInk,
    },
    /// All the room the pieces beside it leave.
    Space,
    /// The first of these that fits the room whole, as the reader's text is larger than usual or not.
    Fits(Vec<Open<PanelPiece>>),
    /// A button that looks like what it holds.
    Press {
        press: PanelPress,
        of: Open<PanelPiece>,
    },
    /// Opens a link where it is pressed. In a small panel and on a lock screen a press anywhere opens
    /// the panel's own link instead.
    Opens {
        link: String,
        of: Open<PanelPiece>,
    },
}

/// Pieces beside, under or over one another.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PanelGroup {
    pub way: PanelWay,
    pub of: Vec<Open<PanelPiece>>,
    /// Between one piece and the next.
    pub gap: u8,
    /// Where they stand against each other the other way.
    pub at: PanelAt,
    /// Whether it takes all the width there is, shared evenly with others beside it that do.
    pub fills: bool,
    pub inset: u8,
    pub ground: Option<PanelInk>,
    /// How round the corners of its ground are.
    pub round: u8,
}

impl PanelTongue {
    /// What `say` says, in English, and in each other language its crate's `pack` brings.
    pub fn each<T: Into<String>>(pack: &Pack, say: impl Fn() -> T) -> (String, Vec<PanelTongue>) {
        let mut said = pack.in_each(|| say().into()).into_iter();
        let (_, english) = said.next().unwrap_or_default();
        let also = said.map(|(tag, text)| PanelTongue {
            tag: tag.to_owned(),
            text,
        });
        (english, also.collect())
    }
}

impl PanelInk {
    pub const PLAIN: PanelInk = PanelInk::of(PanelTone::Plain);
    pub const QUIET: PanelInk = PanelInk::of(PanelTone::Quiet);

    pub const fn of(tone: PanelTone) -> PanelInk {
        PanelInk { tone, own: None }
    }
}

impl PanelStyle {
    /// One plain line.
    pub const fn sized(size: u8) -> PanelStyle {
        PanelStyle {
            size,
            bold: false,
            ink: PanelInk::PLAIN,
            lines: 1,
        }
    }

    pub const fn bold(self) -> PanelStyle {
        PanelStyle { bold: true, ..self }
    }

    pub const fn quiet(self) -> PanelStyle {
        PanelStyle {
            ink: PanelInk::QUIET,
            ..self
        }
    }
}

impl PanelGroup {
    pub fn along(way: PanelWay, of: Vec<PanelPiece>) -> PanelGroup {
        PanelGroup {
            way,
            of: of.into_iter().map(Open::from).collect(),
            gap: 0,
            at: PanelAt::Start,
            fills: false,
            inset: 0,
            ground: None,
            round: 0,
        }
    }
}

impl PanelPiece {
    pub fn across(gap: u8, of: Vec<PanelPiece>) -> PanelPiece {
        PanelPiece::Group(PanelGroup {
            gap,
            ..PanelGroup::along(PanelWay::Across, of)
        })
    }

    pub fn down(gap: u8, of: Vec<PanelPiece>) -> PanelPiece {
        PanelPiece::Group(PanelGroup {
            gap,
            ..PanelGroup::along(PanelWay::Down, of)
        })
    }

    /// Words that read the same in every language: a name, a number, what someone wrote.
    pub fn words(text: impl Into<String>, style: PanelStyle) -> PanelPiece {
        PanelPiece::said(text, Vec::new(), style)
    }

    pub fn said(text: impl Into<String>, also: Vec<PanelTongue>, style: PanelStyle) -> PanelPiece {
        PanelPiece::Words {
            text: text.into(),
            also,
            style,
        }
    }

    pub fn time(at: u64, style: PanelStyle) -> PanelPiece {
        PanelPiece::Time {
            at,
            how: PanelTime::Said,
            style,
        }
    }
}

impl PanelDrawn {
    pub fn of(frame: PanelFrame, piece: PanelPiece) -> Open<PanelDrawn> {
        Open::from(PanelDrawn {
            frame,
            ground: None,
            piece: piece.into(),
        })
    }
}
