//! A `.schema` record, the baseline JSON of a borsh schema (a protocol version's `(Op, Answer)`, a
//! program's interface), read as its parts and each struct's fields and enum's variants, and drawn
//! the same way in every view that opens one; which types stand open is the caller's [`Folds`].
use std::collections::BTreeSet;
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

/// Which fields of which file stand open: a key per field, its place from the part down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folds {
    file: String,
    open: BTreeSet<String>,
}

static NONE_OPEN: BTreeSet<String> = BTreeSet::new();

impl Folds {
    pub fn open_in(&self, file: &str) -> &BTreeSet<String> {
        match self.file == file {
            true => &self.open,
            false => &NONE_OPEN,
        }
    }

    pub fn flip(&mut self, file: &str, key: &str) {
        if self.file != file {
            self.file = file.to_owned();
            self.open.clear();
        }
        if !self.open.remove(key) {
            self.open.insert(key.to_owned());
        }
    }
}

pub type OnFold = Rc<dyn Fn(&String, &mut Window, &mut App)>;

pub fn draw(
    name: &str,
    record: &Record,
    open: &BTreeSet<String>,
    on_fold: &OnFold,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let drawing = Drawing {
        name,
        record,
        open,
        on_fold,
        ladder,
        theme,
    };
    div()
        .id(id(name.to_owned()))
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .text_color(theme.foreground)
        .child(drawing.head())
        .children(record.parts().iter().map(|part| drawing.part(part)))
        .into_any_element()
}

struct Drawing<'a> {
    name: &'a str,
    record: &'a Record,
    open: &'a BTreeSet<String>,
    on_fold: &'a OnFold,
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
            .child(self.shape(&part.name, &part.ty, shape))
            .into_any_element()
    }

    fn shape(&self, key: &str, ty: &str, shape: Shape) -> AnyElement {
        let column = div().flex().flex_col();
        match shape {
            Shape::Enum(variants) => column
                .gap(space::XS)
                .children(variants.iter().map(|variant| self.variant(key, variant)))
                .into_any_element(),
            Shape::Struct(fields) => column
                .children(
                    fields
                        .iter()
                        .enumerate()
                        .map(|(at, field)| self.field(&format!("{key}/{at}"), field)),
                )
                .into_any_element(),
            Shape::Named => column
                .child(self.field(
                    &format!("{key}/0"),
                    &Field {
                        name: None,
                        ty: ty.to_owned(),
                        opens: self.record.opens(ty),
                    },
                ))
                .into_any_element(),
        }
    }

    fn variant(&self, key: &str, variant: &Variant) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let key = format!("{key}/{}", variant.name);
        let head = div()
            .flex()
            .items_baseline()
            .child(
                div()
                    .w(space::XL)
                    .flex_none()
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_type(ladder.code)
                    .text_color(theme.faint)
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
            .child(
                div().pl(space::XL).flex().flex_col().children(
                    variant
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(at, field)| self.field(&format!("{key}/{at}"), field)),
                ),
            )
            .into_any_element()
    }

    fn field(&self, key: &str, field: &Field) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let is_open = self.open.contains(key);
        let row = div()
            .id(id(format!("{}-{key}", self.name)))
            .flex()
            .items_baseline()
            .gap(space::SM)
            .py(match ladder.touch {
                true => space::SM,
                false => space::XXS,
            })
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(ladder.code)
            .child(
                div()
                    .min_w(widths::LABEL)
                    .flex_none()
                    .text_color(theme.muted)
                    .child(field.name.clone().unwrap_or_default()),
            );
        let Some(target) = &field.opens else {
            return row.child(div().child(field.ty.clone())).into_any_element();
        };
        let chevron = match is_open {
            true => "chevron-down",
            false => "chevron-right",
        };
        let fold = self.on_fold.clone();
        let held = key.to_owned();
        let said = format!("{} {}", field.name.as_deref().unwrap_or_default(), field.ty);
        let row = design::pressed_row(row, ladder)
            .role(Role::Button)
            .aria_label(said.trim().to_owned())
            .aria_expanded(is_open)
            .focusable()
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, window, cx| fold(&held, window, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::XXS)
                    .text_color(theme.link)
                    .child(field.ty.clone())
                    .child(design::icon(chevron, ladder.icon_row)),
            );
        let opened = is_open.then(|| self.opened(key, target));
        div()
            .flex()
            .flex_col()
            .child(row)
            .children(opened)
            .into_any_element()
    }

    fn opened(&self, key: &str, ty: &str) -> AnyElement {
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
            .child(self.shape(key, ty, shape))
            .into_any_element()
    }
}

fn id(text: impl Into<String>) -> ElementId {
    ElementId::Name(text.into().into())
}
