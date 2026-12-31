//! What is said of a canvas: the steps of a draw, the places they put things at, and what is
//! answered of it. Every number is in pixels of the canvas.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, BlobId};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Drawing {
    pub canvas: String,
    pub frames: Option<Vec<String>>,
    pub steps: Vec<Step>,
    pub said: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Step {
    /// An empty screen under the others, on the app's ground in the light or in the dark. The steps
    /// after it may name it.
    Frame {
        name: String,
        width: u32,
        height: u32,
        dark: Option<bool>,
    },
    Add {
        name: String,
        what: What,
        at: Place,
    },
    Change {
        node: String,
        set: Set,
    },
    Move {
        node: String,
        to: Place,
    },
    Remove {
        node: String,
        /// true: what stood under it moves up to where it stood.
        close: Option<bool>,
    },
}

impl Step {
    /// The node it is about, or is told from.
    pub fn node(&self) -> Option<&str> {
        match self {
            Step::Frame { .. } => None,
            Step::Add { at, .. } => Some(at.node()),
            Step::Change { node, .. } | Step::Move { node, .. } | Step::Remove { node, .. } => {
                Some(node)
            }
        }
    }
}

/// What is put down.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum What {
    /// The app's own button, as wide as its words need where no width is given.
    Button {
        words: String,
        kind: Option<ButtonKind>,
        width: Option<u32>,
        /// One of Lucide's icons before the words, or alone in a square where words is empty.
        icon: Option<String>,
    },
    /// Words. They stand on one line where no width is given, and break in it where one is.
    Text {
        words: String,
        width: Option<u32>,
        look: Option<Look>,
    },
    /// An empty box to put other things within: a card, a field, a line 1 high.
    Box {
        width: u32,
        height: u32,
        look: Option<Look>,
    },
    /// One of Lucide's icons, which are the app's own, by its name there: trash, chevron-right. It is
    /// as large as the app draws one beside words where no size is given, and the fill of its look
    /// is the colour of its lines.
    Icon {
        lucide: String,
        size: Option<u32>,
        look: Option<Look>,
    },
    /// A line or a figure of your own, as an SVG path says it. It is put down by the corner of what
    /// its lines cover, wherever the path begins.
    Shape { path: String, look: Option<Look> },
    /// A picture by its path in files: a png, a jpeg, a gif or a webp. Left out, its width is the
    /// picture's own and its height what that width makes it. In a box of other proportions it is
    /// cut at the edges, never stretched.
    Picture {
        file: String,
        width: Option<u32>,
        height: Option<u32>,
        look: Option<Look>,
    },
    /// Another node with all inside it, once more, a whole screen too. `words` are said in it in
    /// place of what its texts say, in their order.
    Copy {
        of: String,
        /// The canvas it stands on, where that is another.
        from: Option<String>,
        words: Option<Vec<String>>,
        /// Whether it is to be in the dark or in the light: each of the app's colours in it turns to
        /// the one it is there. Left out, as what it is put in is; a screen stays as it was.
        dark: Option<bool>,
    },
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum ButtonKind {
    /// What a screen offers.
    #[default]
    Outline,
    /// The one action a screen leads with.
    Primary,
    /// One among many.
    Quiet,
    /// What takes something away.
    Danger,
}

/// How a box or a text looks. A colour is one of the app's by its name (background, surface,
/// surface_raised, border, border_strong, foreground, muted, faint, primary, primary_foreground,
/// success, warning, danger, agent, which is its blue, and the _soft of these four), light or dark as
/// the ground under it is, or #rrggbb. `none` is no colour.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Look {
    /// The ground of a box, the letters of a text, the lines of an icon, the inside of a shape.
    pub fill: Option<String>,
    /// The edge of a box, the line of a shape.
    pub border: Option<String>,
    /// How thick the border is, 1 where that is left out.
    pub thick: Option<u32>,
    pub corner: Option<u32>,
    pub size: Option<u32>,
    /// 400 is regular, 500 what is meant to stand out.
    pub weight: Option<u32>,
    pub align: Option<Side>,
    /// true: the letters of code, each as wide as the next.
    pub mono: Option<bool>,
    pub underline: Option<bool>,
    /// How high a line of words is, 1.4 times their size where that is left out.
    pub line: Option<u32>,
    /// How much of it is seen, in hundredths.
    pub opacity: Option<u32>,
    /// true: the shadow the app gives what floats, such as a menu.
    pub shadow: Option<bool>,
}

impl Look {
    /// Which of its fields say something.
    pub fn says(&self) -> impl Iterator<Item = &'static str> + use<> {
        let said = [
            ("fill", self.fill.is_some()),
            ("border", self.border.is_some()),
            ("thick", self.thick.is_some()),
            ("corner", self.corner.is_some()),
            ("size", self.size.is_some()),
            ("weight", self.weight.is_some()),
            ("align", self.align.is_some()),
            ("mono", self.mono.is_some()),
            ("underline", self.underline.is_some()),
            ("line", self.line.is_some()),
            ("opacity", self.opacity.is_some()),
            ("shadow", self.shadow.is_some()),
        ];
        said.into_iter()
            .filter(|(_, is_said)| *is_said)
            .map(|(name, _)| name)
    }
}

/// Where words stand in their width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Side {
    Left,
    Center,
    Right,
}

/// What is set of a node; what is left out stays.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Set {
    pub name: Option<String>,
    /// Of a text, or of a box with one text in it, such as a button.
    pub words: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub look: Option<Look>,
    /// The colours of the app's button of this kind, for a box and the words in it.
    pub kind: Option<ButtonKind>,
    /// Another of Lucide's icons, of an icon, or of a box with one icon in it, such as a button.
    pub icon: Option<String>,
    /// true: it stays in the file and nobody sees it.
    pub hidden: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Place {
    Under(Beside),
    Over(Beside),
    RightOf(Beside),
    LeftOf(Beside),
    Within { node: String, x: i32, y: i32 },
}

impl Place {
    /// The node it is told from.
    pub fn node(&self) -> &str {
        match self {
            Place::Under(beside)
            | Place::Over(beside)
            | Place::RightOf(beside)
            | Place::LeftOf(beside) => &beside.node,
            Place::Within { node, .. } => node,
        }
    }

    pub fn beside(&self) -> Option<&Beside> {
        match self {
            Place::Under(beside)
            | Place::Over(beside)
            | Place::RightOf(beside)
            | Place::LeftOf(beside) => Some(beside),
            Place::Within { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Beside {
    pub node: String,
    pub gap: u32,
    /// Along the node it stands beside: start, its left or upper edge, where it is left out.
    pub align: Option<Align>,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    /// As long as the node it stands beside.
    Fill,
}

/// What stands on a canvas after a draw.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Drawn {
    /// Its number, none where nothing changed and of a take_back.
    pub edit: Option<u64>,
    /// The canvas, for whoever is to look at it.
    pub link: String,
    /// What was touched as it stands now, a line each.
    pub stands: String,
    pub faults: Vec<String>,
}

/// What a canvas holds, or one of its nodes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stands {
    pub lines: String,
    /// Where to continue, none after the last line.
    pub next: Option<Vec<u8>>,
}

/// One draw.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Edit {
    pub edit: u64,
    pub canvas: String,
    pub by: AccountNumber,
    /// When it landed, in milliseconds.
    pub at: u64,
    pub said: Option<String>,
    /// The ids of the nodes it added, changed or moved.
    pub nodes: Vec<String>,
    /// Who took it back.
    pub taken_back: Option<AccountNumber>,
}

/// What a new file is worked out for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asked {
    /// The nodes made go by `stem`, which no other draw has.
    Draw {
        drawing: Drawing,
        stem: String,
    },
    TakeBack {
        edit: u64,
    },
}

/// A canvas's file as it would be, and what is kept of the way there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    /// The file it was worked out on, none for a new drawing.
    pub on: Option<BlobId>,
    /// None where it says what stands already.
    pub file: Option<Vec<u8>>,
    pub nodes: Vec<String>,
    /// The frame it was done in, the first of them.
    pub frame: Option<String>,
    pub stands: String,
    pub faults: Vec<String>,
    /// What takes it back, as the program keeps it.
    pub back: Vec<u8>,
}
