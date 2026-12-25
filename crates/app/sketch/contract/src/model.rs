//! The drawing and its edit vocabulary, shared by the program and its readers.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

macro_rules! records {
    ($($item:item)*) => {$(
        #[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Serialize, Deserialize)]
        $item
    )*};
}

records! {
    #[derive(Copy, Default)]
    pub struct Point { pub x: i32, pub y: i32 }
    #[derive(Copy, Default)]
    pub struct Area { pub origin: Point, pub width: u32, pub height: u32 }
    #[derive(Copy)]
    pub enum Kind { Rectangle, Diamond, Ellipse, Note, Text, Stroke, Line, Arrow }
    #[derive(Copy)]
    pub enum Color { Ink, Gray, Purple, Red, Green, Ochre, LightViolet, Blue, LightBlue, Orange, LightGreen, LightRed }
    #[derive(Copy)]
    pub enum Dash { Draw, Dashed, Dotted, Solid }
    #[derive(Copy)]
    pub enum Font { Draw, Sans, Serif, Mono }
    #[derive(Copy)]
    pub enum Shade { Semi, Solid, Pattern }
    #[derive(Copy)]
    pub enum Side { Top, Right, Bottom, Left }
    pub enum Target { Object(u64), New(String) }
    pub enum End { Free(Point), Bound { target: Target, side: Side } }
    #[derive(Copy, PartialOrd, Ord)]
    pub enum Field {
        Life, Area, Text, Color, Fill, Weight, Rough, Size, Layer, Group, Start, End, Links, Rotation,
        Dash, Font, Shade,
    }
    pub enum Value {
        Life(bool), Area(Area), Text(String), Color(Color), Fill(Option<Color>), Weight(u32),
        Rough(bool), Size(u32), Layer(i64), Group(Option<String>), Start(End), End(End), Links(u64),
        Rotation(i32), Dash(Dash), Font(Font), Shade(Shade),
    }
    pub struct Cell { pub value: Value, pub version: u64, pub origin: u64 }
    pub struct Object { pub id: u64, pub kind: Kind, pub points: u64, pub cells: Vec<Cell> }
    pub struct Board {
        pub id: u64, pub title: String, pub titled: u64, pub title_origin: u64, pub change: u64,
        pub last: u64,
    }
    #[derive(Default, Copy)]
    pub struct Cursor { pub undo: Option<u64>, pub redo: Option<u64> }
    pub struct Head { pub board: Board, pub cursor: Cursor }
    pub struct Guard { pub object: u64, pub fields: Vec<Field>, pub since: u64 }
    pub enum Action {
        Add { name: String, kind: Kind, values: Vec<Value>, points: Vec<Point> },
        Set { object: u64, since: u64, values: Vec<Value> },
        Delete { object: u64, since: u64 },
        Rename { title: String, since: u64 },
        /// Choices, any value but a text: the later in chain order stands.
        Put { object: u64, values: Vec<Value> },
        /// Where a shape's area starts, at the size it has when this lands.
        Move { object: u64, to: Point },
        /// The board's name: the later in chain order stands.
        Title { title: String },
    }
    pub struct Edit { pub board: u64, pub guards: Vec<Guard>, pub actions: Vec<Action> }
    pub enum Reversal { Latest(u64), Specific(u64), Redo(u64) }
    /// An edit's result; `change` is 0 where it asked for what already stood and wrote nothing.
    pub struct Receipt { pub board: u64, pub change: u64, pub added: Vec<(String, u64)> }
    pub enum Reason { Edit, Undo(u64), Redo(u64) }
    pub struct Change {
        pub number: u64, pub by: u64, pub request: String, pub reason: Reason, pub objects: u64,
        pub title: Option<String>,
    }
    pub struct Snapshot { pub object: Object, pub detached: Vec<(u64, Area)>, pub ink: Vec<Point> }
    pub struct Packet { pub change: Change, pub first: u64, pub objects: Vec<Snapshot> }
    pub enum Find {
        Drawing { through: u64 }, Objects(Vec<u64>), Word(String), Group(String), Attached(u64),
        Changed(u64),
    }
}

impl Point {
    pub fn shift(self, by: Self) -> Self {
        Self {
            x: self.x.saturating_add(by.x),
            y: self.y.saturating_add(by.y),
        }
    }
}

impl Area {
    pub fn corner(self) -> Point {
        Point {
            x: self.origin.x.saturating_add_unsigned(self.width),
            y: self.origin.y.saturating_add_unsigned(self.height),
        }
    }
    pub fn turn(self, p: Point, millidegrees: i32) -> Point {
        if millidegrees == 0 {
            return p;
        }
        let (sin, cos) = (f64::from(millidegrees) / 1000.).to_radians().sin_cos();
        let hi = self.corner();
        let (cx, cy) = (self.origin.x.midpoint(hi.x), self.origin.y.midpoint(hi.y));
        let (x, y) = (
            f64::from(p.x) - f64::from(cx),
            f64::from(p.y) - f64::from(cy),
        );
        Point {
            x: cx.saturating_add((x * cos - y * sin).round() as i32),
            y: cy.saturating_add((x * sin + y * cos).round() as i32),
        }
    }
    pub fn turned_site(self, side: Side, millidegrees: i32) -> Point {
        self.turn(self.site(side), millidegrees)
    }
    pub fn site(self, side: Side) -> Point {
        let lo = self.origin;
        let hi = self.corner();
        let mid = Point {
            x: lo.x.midpoint(hi.x),
            y: lo.y.midpoint(hi.y),
        };
        match side {
            Side::Top => Point { y: lo.y, ..mid },
            Side::Right => Point { x: hi.x, ..mid },
            Side::Bottom => Point { y: hi.y, ..mid },
            Side::Left => Point { x: lo.x, ..mid },
        }
    }
}

impl End {
    pub fn bound(&self) -> Option<u64> {
        match self {
            Self::Bound {
                target: Target::Object(id),
                ..
            } => Some(*id),
            _ => None,
        }
    }
    pub fn position(&self, shape: impl FnOnce(u64) -> Option<(Area, i32)>) -> Option<Point> {
        match self {
            Self::Free(point) => Some(*point),
            Self::Bound { side, .. } => {
                let (area, rotation) = shape(self.bound()?)?;
                Some(area.turned_site(*side, rotation))
            }
        }
    }
}

impl Value {
    pub fn field(&self) -> Field {
        match self {
            Self::Life(_) => Field::Life,
            Self::Area(_) => Field::Area,
            Self::Text(_) => Field::Text,
            Self::Color(_) => Field::Color,
            Self::Fill(_) => Field::Fill,
            Self::Weight(_) => Field::Weight,
            Self::Rough(_) => Field::Rough,
            Self::Size(_) => Field::Size,
            Self::Layer(_) => Field::Layer,
            Self::Group(_) => Field::Group,
            Self::Start(_) => Field::Start,
            Self::End(_) => Field::End,
            Self::Links(_) => Field::Links,
            Self::Rotation(_) => Field::Rotation,
            Self::Dash(_) => Field::Dash,
            Self::Font(_) => Field::Font,
            Self::Shade(_) => Field::Shade,
        }
    }
}

impl Field {
    pub fn words(self) -> &'static str {
        match self {
            Self::Life => "life",
            Self::Area => "place",
            Self::Text => "text",
            Self::Color => "color",
            Self::Fill => "fill",
            Self::Weight => "line weight",
            Self::Rough | Self::Dash => "line style",
            Self::Size => "text size",
            Self::Layer => "layer",
            Self::Group => "group",
            Self::Start => "start",
            Self::End => "end",
            Self::Links => "connections",
            Self::Rotation => "rotation",
            Self::Font => "font",
            Self::Shade => "shade",
        }
    }
}

impl Kind {
    pub fn connector(self) -> bool {
        matches!(self, Self::Arrow | Self::Line)
    }
    pub fn anchor(self) -> bool {
        !self.connector() && self != Self::Stroke
    }
    pub fn takes(self, value: &Value) -> bool {
        match value {
            Value::Area(_) | Value::Rotation(_) => !self.connector(),
            Value::Start(_) | Value::End(_) => self.connector(),
            Value::Shade(_) => self.anchor(),
            _ => true,
        }
    }
}

impl Object {
    pub fn cell(&self, field: Field) -> Option<&Cell> {
        self.cells.iter().find(|c| c.value.field() == field)
    }
    pub fn value(&self, field: Field) -> Option<&Value> {
        Some(&self.cell(field)?.value)
    }
    pub fn alive(&self) -> bool {
        matches!(self.value(Field::Life), Some(Value::Life(true)))
    }
    pub fn text(&self) -> &str {
        match self.value(Field::Text) {
            Some(Value::Text(t)) => t,
            _ => "",
        }
    }
    pub fn area(&self) -> Option<Area> {
        match self.value(Field::Area) {
            Some(Value::Area(a)) => Some(*a),
            _ => None,
        }
    }
    pub fn group(&self) -> Option<&str> {
        match self.value(Field::Group) {
            Some(Value::Group(g)) => g.as_deref(),
            _ => None,
        }
    }
    pub fn ends(&self) -> impl Iterator<Item = &End> {
        [Field::Start, Field::End]
            .into_iter()
            .filter_map(|field| match self.value(field)? {
                Value::Start(e) | Value::End(e) => Some(e),
                _ => None,
            })
    }
    pub fn links(&self) -> u64 {
        match self.value(Field::Links) {
            Some(Value::Links(n)) => *n,
            _ => 0,
        }
    }
    pub fn rotation(&self) -> i32 {
        match self.value(Field::Rotation) {
            Some(Value::Rotation(r)) => *r,
            _ => 0,
        }
    }
    pub fn dash(&self) -> Dash {
        match (self.value(Field::Dash), self.value(Field::Rough)) {
            (Some(Value::Dash(d)), _) => *d,
            (None, Some(Value::Rough(false))) => Dash::Solid,
            _ => Dash::Draw,
        }
    }
    pub fn layer(&self) -> i64 {
        match self.value(Field::Layer) {
            Some(Value::Layer(z)) => *z,
            _ => 0,
        }
    }
    pub fn write(&mut self, cell: Cell) {
        let field = cell.value.field();
        if let Some(old) = self.cells.iter_mut().find(|c| c.value.field() == field) {
            *old = cell;
        } else {
            self.cells.push(cell);
        }
    }
}
