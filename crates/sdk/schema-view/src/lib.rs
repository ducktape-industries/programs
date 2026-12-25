//! A `.schema` record, the baseline JSON of a borsh schema (a protocol version's `(Op, Answer)`, a
//! program's interface), read as its parts and each struct's fields and enum's variants, and drawn
//! the same way in every view that opens one; which types stand open is the caller's [`Folds`].
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open;
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};
use view::design::{self, Ladder, TextType, space, widths};
use view::prelude::*;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    container: BorshSchemaContainer,
    pub sha256: [u8; 32],
}

/// One top-level part of a record: a tuple's element or a struct's field, named as the record names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub ty: Declaration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// an enum: its variants in tag order
    Enum(Vec<Variant>),
    /// a struct: its fields in order
    Struct(Vec<Field>),
    /// a primitive, sequence or tuple, read by its name alone
    Named,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub tag: i64,
    pub name: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: Option<String>,
    pub ty: Declaration,
    pub opens: Option<Declaration>,
}

impl Record {
    pub fn read(bytes: &[u8]) -> Option<Record> {
        let container = protocol::from_baseline(bytes).ok()?;
        Some(Record {
            container,
            sha256: protocol::version_of(bytes),
        })
    }

    pub fn declaration(&self) -> &str {
        self.container.declaration()
    }

    pub fn types(&self) -> usize {
        self.container.definitions().count()
    }

    pub fn parts(&self) -> Vec<Part> {
        let whole = self.declaration().to_owned();
        let part = |name: &str, ty: &Declaration| Part {
            name: name.to_owned(),
            ty: ty.clone(),
        };
        match self.container.get_definition(&whole) {
            Some(Definition::Tuple { elements }) => {
                elements.iter().map(|ty| part(ty, ty)).collect()
            }
            Some(Definition::Struct {
                fields: Fields::NamedFields(fields),
            }) => fields.iter().map(|(name, ty)| part(name, ty)).collect(),
            Some(Definition::Struct {
                fields: Fields::UnnamedFields(elements),
            }) => elements.iter().map(|ty| part(ty, ty)).collect(),
            _ => vec![part(&whole, &whole)],
        }
    }

    pub fn shape(&self, ty: &str) -> Shape {
        match self.container.get_definition(ty) {
            Some(Definition::Enum { variants, .. }) => Shape::Enum(
                variants
                    .iter()
                    .map(|(tag, name, decl)| Variant {
                        tag: *tag,
                        name: name.clone(),
                        fields: self.fields_of_variant(decl),
                    })
                    .collect(),
            ),
            Some(Definition::Struct { fields }) => Shape::Struct(self.fields(fields)),
            _ => Shape::Named,
        }
    }

    fn fields_of_variant(&self, decl: &str) -> Vec<Field> {
        match self.container.get_definition(decl) {
            Some(Definition::Struct { fields }) => self.fields(fields),
            Some(Definition::Primitive(0)) => Vec::new(),
            Some(Definition::Tuple { elements }) if elements.is_empty() => Vec::new(),
            _ => vec![self.field(None, decl)],
        }
    }

    fn fields(&self, fields: &Fields) -> Vec<Field> {
        match fields {
            Fields::NamedFields(named) => named
                .iter()
                .map(|(name, ty)| self.field(Some(name.clone()), ty))
                .collect(),
            Fields::UnnamedFields(unnamed) => {
                unnamed.iter().map(|ty| self.field(None, ty)).collect()
            }
            Fields::Empty => Vec::new(),
        }
    }

    fn field(&self, name: Option<String>, ty: &str) -> Field {
        Field {
            name,
            ty: ty.to_owned(),
            opens: self.opens(ty),
        }
    }

    fn fields_under(&self, key: &str, ty: &str) -> Vec<(String, Field)> {
        let keyed = |key: &str, fields: Vec<Field>| {
            let fields = fields.into_iter().enumerate();
            let fields = fields.map(|(at, field)| (field_key(key, at), field));
            fields.collect::<Vec<_>>()
        };
        match self.shape(ty) {
            Shape::Enum(variants) => (variants.into_iter())
                .flat_map(|variant| keyed(&variant_key(key, &variant.name), variant.fields))
                .collect(),
            Shape::Struct(fields) => keyed(key, fields),
            Shape::Named => keyed(key, vec![self.field(None, ty)]),
        }
    }

    fn opens(&self, ty: &str) -> Option<Declaration> {
        if let Some(held) = open::held(ty).or_else(|| open::later(ty)) {
            return self.opens(held);
        }
        match self.container.get_definition(ty)? {
            Definition::Sequence { elements, .. } => self.opens(elements),
            Definition::Enum { variants, .. } if is_option(variants) => self.opens(&variants[1].2),
            Definition::Enum { .. } => Some(ty.to_owned()),
            Definition::Struct { fields } => {
                let holds_fields = !matches!(fields, Fields::Empty);
                holds_fields.then(|| ty.to_owned())
            }
            _ => None,
        }
    }
}

fn is_option(variants: &[(i64, String, Declaration)]) -> bool {
    let names: Vec<&str> = variants.iter().map(|(_, name, _)| name.as_str()).collect();
    names == ["None", "Some"]
}

fn field_key(key: &str, at: usize) -> String {
    format!("{key}/{at}")
}

fn variant_key(key: &str, name: &str) -> String {
    format!("{key}/{name}")
}

/// What a person did on the fields that open, each named by its key, its place from the part down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    /// the arrows met it
    Meets(String),
    /// it was opened or shut
    Flips { key: String, by_keys: bool },
}

/// What a person holds of one record: the fields that stand open, and the one the arrows are on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    open: BTreeSet<String>,
    at: String,
    by_keys: bool,
}

static NOTHING: Held = Held {
    open: BTreeSet::new(),
    at: String::new(),
    by_keys: false,
};

impl Held {
    pub fn is_open(&self, key: &str) -> bool {
        self.open.contains(key)
    }

    fn turns(&mut self, turn: &Turn) {
        let (key, by_keys) = match turn {
            Turn::Meets(key) => (key, true),
            Turn::Flips { key, by_keys } => {
                if !self.open.remove(key) {
                    self.open.insert(key.clone());
                }
                (key, *by_keys)
            }
        };
        self.at.clone_from(key);
        self.by_keys = by_keys;
    }
}

/// What is held of the file on screen, kept by the view that draws it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folds {
    file: String,
    held: Held,
}

impl Folds {
    pub fn held_in(&self, file: &str) -> &Held {
        match self.file == file {
            true => &self.held,
            false => &NOTHING,
        }
    }

    pub fn turns(&mut self, file: &str, turn: &Turn) {
        if self.file != file {
            *self = Self {
                file: file.to_owned(),
                held: Held::default(),
            };
        }
        self.held.turns(turn);
    }
}

pub type OnTurn = Rc<dyn Fn(&Turn, &mut Window, &mut App)>;

/// A field that opens, as the arrows meet it.
struct Met {
    key: String,
    level: usize,
    is_open: bool,
}

fn met(record: &Record, held: &Held) -> Vec<Met> {
    fn under(record: &Record, key: &str, ty: &str, level: usize, held: &Held, met: &mut Vec<Met>) {
        for (key, field) in record.fields_under(key, ty) {
            let Some(target) = &field.opens else {
                continue;
            };
            let is_open = held.is_open(&key);
            met.push(Met {
                key: key.clone(),
                level,
                is_open,
            });
            if is_open {
                under(record, &key, target, level + 1, held, met);
            }
        }
    }
    let mut met = Vec::new();
    for part in record.parts() {
        under(record, &part.name, &part.ty, 1, held, &mut met);
    }
    met
}

fn sideways(met: &[Met], at: usize, key: &str) -> Option<(usize, Turn)> {
    let here = &met[at];
    let flips = || {
        let key = here.key.clone();
        (at, Turn::Flips { key, by_keys: true })
    };
    let meets = |to: usize| (to, Turn::Meets(met[to].key.clone()));
    match (key, here.is_open) {
        ("right", false) | ("left", true) => Some(flips()),
        ("right", true) => {
            let into = met.get(at + 1).filter(|next| next.level > here.level);
            into.map(|_| meets(at + 1))
        }
        ("left", false) => {
            let out = met[..at].iter().rposition(|row| row.level < here.level);
            out.map(meets)
        }
        _ => None,
    }
}

pub fn draw(
    name: &str,
    record: &Record,
    held: &Held,
    on_turn: &OnTurn,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let met: Rc<[Met]> = met(record, held).into();
    let active = met.iter().position(|row| row.key == held.at).unwrap_or(0);
    let list = tree(name, record, &met, active, on_turn);
    let places = met.iter().enumerate();
    let drawing = Drawing {
        name,
        record,
        held,
        made: list.items(),
        places: places.map(|(at, row)| (row.key.as_str(), at)).collect(),
        active,
        ladder,
        theme,
    };
    let root = match met.is_empty() {
        true => div().id(id(name.to_owned())),
        false => list.build(),
    };
    root.flex()
        .flex_col()
        .gap(space::BLOCK)
        .text_color(theme.foreground)
        .child(drawing.head())
        .children(record.parts().iter().map(|part| drawing.part(part)))
        .into_any_element()
}

fn tree(
    name: &str,
    record: &Record,
    met: &Rc<[Met]>,
    active: usize,
    on_turn: &OnTurn,
) -> design::Composite {
    let now = Rc::new(Cell::new(active));
    let moves = {
        let (met, now, on_turn) = (met.clone(), now.clone(), on_turn.clone());
        move |to: usize, window: &mut Window, cx: &mut App| {
            now.set(to);
            on_turn(&Turn::Meets(met[to].key.clone()), window, cx);
        }
    };
    let presses = {
        let (met, on_turn) = (met.clone(), on_turn.clone());
        move |press: &design::Press, window: &mut Window, cx: &mut App| {
            let key = met[press.index].key.clone();
            let by_keys = matches!(press.click, ClickEvent::Keyboard(_));
            on_turn(&Turn::Flips { key, by_keys }, window, cx);
        }
    };
    let goes = {
        let (met, on_turn) = (met.clone(), on_turn.clone());
        move |event: KeyDownEvent, window: &mut Window, cx: &mut App| {
            let pressed = &event.keystroke;
            let key = pressed.key.as_str();
            let is_sideways = matches!(key, "left" | "right");
            if pressed.modifiers.modified() | !is_sideways {
                return false;
            }
            if let Some((to, turn)) = sideways(&met, now.get(), key) {
                now.set(to);
                on_turn(&turn, window, cx);
            }
            true
        }
    };
    let said = format!("{}, what each field holds", record.declaration());
    design::composite(id(name.to_owned()), Role::Tree, said)
        .active(active, met.len())
        .on_move(moves)
        .on_press(presses)
        .first(goes)
}

const DECLARED: usize = 2;
const PART: usize = 3;
const VARIANT: usize = 4;
const DEEPEST: usize = 6;

struct Drawing<'a> {
    name: &'a str,
    record: &'a Record,
    held: &'a Held,
    made: design::Items,
    places: BTreeMap<&'a str, usize>,
    active: usize,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

impl Drawing<'_> {
    fn head(&self) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let sha256 = self
            .record
            .sha256
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(
                div()
                    .id(id(format!("{}-declaration", self.name)))
                    .role(Role::Heading)
                    .aria_level(DECLARED)
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_type(ladder.title)
                    .child(self.record.declaration().to_owned()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(space::SM)
                    .child(design::eyebrow("sha256", ladder, theme))
                    .child(
                        div()
                            .id(id(format!("{}-sha256", self.name)))
                            .font_family(design::fonts::FAMILY_MONO)
                            .text_type(ladder.code)
                            .max_w_full()
                            .child(sha256),
                    ),
            )
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(design::plural(self.record.types() as u64, "type", "types")),
            )
            .into_any_element()
    }

    fn part(&self, part: &Part) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let shape = self.record.shape(&part.ty);
        let count = match &shape {
            Shape::Enum(variants) => design::plural(variants.len() as u64, "variant", "variants"),
            Shape::Struct(fields) => design::plural(fields.len() as u64, "field", "fields"),
            Shape::Named => part.ty.clone(),
        };
        div()
            .id(id(format!("{}-{}", self.name, part.name)))
            .flex()
            .flex_col()
            .pt(space::LG)
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .id(id(format!("{}-{}-head", self.name, part.name)))
                    .role(Role::Heading)
                    .aria_level(PART)
                    .aria_label(format!("{}, {count}", part.name))
                    .flex()
                    .items_baseline()
                    .gap(space::SM)
                    .pb(space::SM)
                    .child(design::eyebrow(part.name.clone(), ladder, theme))
                    .child(
                        div()
                            .text_type(ladder.caption)
                            .text_color(theme.muted)
                            .child(count),
                    ),
            )
            .child(self.shape(&part.name, &part.ty, shape, VARIANT))
            .into_any_element()
    }

    fn shape(&self, key: &str, ty: &str, shape: Shape, level: usize) -> AnyElement {
        let column = div().flex().flex_col();
        match shape {
            Shape::Enum(variants) => column
                .gap(space::XS)
                .children((variants.iter()).map(|variant| self.variant(key, variant, level)))
                .into_any_element(),
            Shape::Struct(_) => column
                .children(self.fields(self.record.fields_under(key, ty), ty, level))
                .into_any_element(),
            Shape::Named => column
                .children(self.fields(self.record.fields_under(key, ty), "", level))
                .into_any_element(),
        }
    }

    fn fields(&self, fields: Vec<(String, Field)>, within: &str, level: usize) -> Vec<AnyElement> {
        let drawn = fields.iter();
        drawn
            .map(|(key, field)| self.field(key, field, within, level))
            .collect()
    }

    fn variant(&self, key: &str, variant: &Variant, level: usize) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let key = variant_key(key, &variant.name);
        let said = match variant.fields.is_empty() {
            true => format!("{}, {}, no fields", variant.name, variant.tag),
            false => format!("{}, {}", variant.name, variant.tag),
        };
        let head = div()
            .id(id(format!("{}-{key}-head", self.name)))
            .role(Role::Heading)
            .aria_level(level)
            .aria_label(said)
            .flex()
            .items_baseline()
            .child(
                div()
                    .w(space::XL)
                    .flex_none()
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_type(ladder.code)
                    .text_color(theme.muted)
                    .child(variant.tag.to_string()),
            )
            .child(
                div()
                    .text_type(ladder.body)
                    .font_weight(design::weight::MEDIUM)
                    .child(variant.name.clone()),
            )
            .when(variant.fields.is_empty(), |head| {
                head.child(
                    div()
                        .pl(space::SM)
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                        .child("no fields"),
                )
            });
        div()
            .id(id(format!("{}-{key}", self.name)))
            .flex()
            .flex_col()
            .child(head)
            .child(div().pl(space::XL).flex().flex_col().children(
                (variant.fields.iter().enumerate()).map(|(at, field)| {
                    self.field(&field_key(&key, at), field, &variant.name, level)
                }),
            ))
            .into_any_element()
    }

    fn field(&self, key: &str, field: &Field, within: &str, level: usize) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let said = match &field.name {
            Some(name) => format!("{name}: {}", field.ty),
            None => field.ty.clone(),
        };
        let row = div()
            .id(id(format!("{}-{key}", self.name)))
            .flex()
            .items_baseline()
            .gap(space::SM)
            .when(ladder.touch, |row| row.min_h(ladder.hit).items_center())
            .py(space::XXS)
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(ladder.code)
            .child(
                div()
                    .min_w(widths::LABEL)
                    .flex_none()
                    .text_color(theme.muted)
                    .child(field.name.clone().unwrap_or_default()),
            );
        let opening = field.opens.as_ref().zip(self.places.get(key));
        let Some((target, &at)) = opening else {
            return row
                .role(Role::Label)
                .aria_label(said)
                .child(div().min_w(px(0.)).child(field.ty.clone()))
                .into_any_element();
        };
        let is_open = self.held.is_open(key);
        let is_met = at == self.active;
        let said = match within {
            "" => said,
            within => format!("{said}, in {within}"),
        };
        let row = design::pressed_row(row, ladder)
            .when(is_met & self.held.by_keys, |row| row.bg(theme.hover));
        let row = (self.made.item(at, row, Role::TreeItem))
            .aria_label(said)
            .aria_expanded(is_open)
            .aria_selected(is_met)
            .cursor_pointer()
            .child(
                div()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .gap(space::XXS)
                    .text_color(theme.link)
                    .child(field.ty.clone())
                    .child(design::fold_mark(is_open, ladder.icon_row)),
            );
        let opened = is_open.then(|| self.opened(key, target, level));
        div()
            .flex()
            .flex_col()
            .child(row)
            .child(design::unfolded(format!("{key}-held"), opened))
            .into_any_element()
    }

    fn opened(&self, key: &str, ty: &str, level: usize) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let shape = self.record.shape(ty);
        let kind = match &shape {
            Shape::Enum(variants) => format!(
                "enum · {}",
                design::plural(variants.len() as u64, "variant", "variants")
            ),
            Shape::Struct(fields) => format!(
                "struct · {}",
                design::plural(fields.len() as u64, "field", "fields")
            ),
            Shape::Named => String::new(),
        };
        div()
            .id(id(format!("{}-{key}-opened", self.name)))
            .flex()
            .flex_col()
            .gap(space::XS)
            .ml(space::BLOCK)
            .my(space::XS)
            .pl(space::LG)
            .border_l_2()
            .border_color(theme.border_strong)
            .child(
                div()
                    .id(id(format!("{}-{key}-opened-head", self.name)))
                    .role(Role::Label)
                    .aria_label(design::heard([ty.to_owned(), kind.clone()]))
                    .flex()
                    .items_baseline()
                    .gap(space::SM)
                    .child(
                        div()
                            .font_family(design::fonts::FAMILY_MONO)
                            .text_type(ladder.code)
                            .font_weight(design::weight::MEDIUM)
                            .child(ty.to_owned()),
                    )
                    .child(
                        div()
                            .text_type(ladder.caption)
                            .text_color(theme.muted)
                            .child(kind),
                    ),
            )
            .child(self.shape(key, ty, shape, (level + 1).min(DEEPEST)))
            .into_any_element()
    }
}

fn id(text: impl Into<String>) -> ElementId {
    ElementId::Name(text.into().into())
}
