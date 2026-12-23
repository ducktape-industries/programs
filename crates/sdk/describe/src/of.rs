//! An op described from its own type alone: its variant's name as the title, and each field by its
//! name, read from the op's bytes by its schema. What a program's `describe` answers for an op it
//! has no better words for.
use borsh::schema::{BorshSchemaContainer, Declaration, Definition, Fields};
use borsh::{BorshSchema, BorshSerialize};

use crate::{Description, Field, MAX_DEPTH, Value, field};

pub fn of<T: BorshSerialize + BorshSchema>(op: &T) -> Description {
    let schema = BorshSchemaContainer::for_type::<T>();
    let bytes = borsh::to_vec(op).expect("borsh encodes an in-memory value");
    let mut reader = Reader {
        schema: &schema,
        rest: &bytes,
    };
    let mut fields = Vec::new();
    let title = reader
        .op(schema.declaration(), &mut fields)
        .expect("a value reads back by its own schema");
    Description { title, fields }
}

struct Reader<'a> {
    schema: &'a BorshSchemaContainer,
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn op(&mut self, declaration: &str, fields: &mut Vec<Field>) -> Option<String> {
        if let Some(Definition::Enum {
            tag_width,
            variants,
        }) = self.definition(declaration)
        {
            let (name, of) = self.variant(*tag_width, variants)?;
            self.named(of, "", fields)?;
            return Some(words(name));
        }
        self.named(declaration, "", fields)?;
        Some(words(declaration))
    }

    // A struct's fields each by its name, a nested struct's after the field that holds it.
    fn named(&mut self, declaration: &str, at: &str, fields: &mut Vec<Field>) -> Option<()> {
        match self.definition(declaration) {
            Some(Definition::Struct { fields: held }) => match held {
                Fields::NamedFields(held) => {
                    for (name, of) in held {
                        let name = name.replace('_', " ");
                        let label = match at.is_empty() {
                            true => name,
                            false => format!("{at} {name}"),
                        };
                        self.named(of, &label, fields)?;
                    }
                }
                Fields::UnnamedFields(held) => {
                    for of in held {
                        self.named(of, at, fields)?;
                    }
                }
                Fields::Empty => {}
            },
            _ => {
                let value = self.value(declaration, 0)?;
                let label = match at.is_empty() {
                    true => "value",
                    false => at,
                };
                fields.push(field(label, value));
            }
        }
        Some(())
    }

    fn value(&mut self, declaration: &str, depth: u32) -> Option<Value> {
        match self.definition(declaration)? {
            Definition::Primitive(size) => self.primitive(declaration, *size),
            Definition::Sequence {
                length_width,
                length_range,
                elements,
            } => {
                let len = match length_width {
                    0 => *length_range.start(),
                    width => self.number(*width)?,
                };
                if elements == "u8" {
                    let bytes = self.take(usize::try_from(len).ok()?)?;
                    let text = match declaration {
                        "String" => std::str::from_utf8(bytes).ok(),
                        _ => None,
                    };
                    return Some(text.map_or_else(|| Value::bytes(bytes), Value::text));
                }
                let mut items = Vec::new();
                for _ in 0..len {
                    items.push(self.value(elements, depth + 1)?);
                }
                Some(list(items, depth))
            }
            Definition::Tuple { elements } => self.values(elements.iter(), depth),
            Definition::Enum {
                tag_width,
                variants,
            } => {
                let (name, of) = self.variant(*tag_width, variants)?;
                match (declaration.starts_with("Option<"), name) {
                    (true, "None") => Some(Value::text("none")),
                    (true, _) => self.value(of, depth),
                    (false, name) => {
                        let held = self.held(of, depth + 1)?;
                        if held.is_empty() {
                            return Some(Value::text(words(name)));
                        }
                        let mut items = vec![Value::text(words(name))];
                        items.extend(held);
                        Some(list(items, depth))
                    }
                }
            }
            Definition::Struct { fields } => {
                let of: Vec<&Declaration> = declared(fields);
                self.values(of.into_iter(), depth)
            }
        }
    }

    fn held(&mut self, declaration: &str, depth: u32) -> Option<Vec<Value>> {
        match self.definition(declaration) {
            Some(Definition::Struct { fields }) => declared(fields)
                .into_iter()
                .map(|of| self.value(of, depth))
                .collect(),
            _ => Some(vec![self.value(declaration, depth)?]),
        }
    }

    fn values<'d>(
        &mut self,
        of: impl Iterator<Item = &'d Declaration>,
        depth: u32,
    ) -> Option<Value> {
        let mut items = of
            .map(|of| self.value(of, depth + 1))
            .collect::<Option<Vec<_>>>()?;
        match items.len() {
            1 => items.pop(),
            _ => Some(list(items, depth)),
        }
    }

    fn variant<'d>(
        &mut self,
        tag_width: u8,
        variants: &'d [(i64, String, Declaration)],
    ) -> Option<(&'d str, &'d Declaration)> {
        let tag = i64::try_from(self.number(tag_width)?).ok()?;
        variants
            .iter()
            .find(|(of, ..)| *of == tag)
            .map(|(_, name, of)| (name.as_str(), of))
    }

    fn primitive(&mut self, declaration: &str, size: u8) -> Option<Value> {
        let bytes = self.take(usize::from(size))?;
        let mut wide = [0; 16];
        wide.get_mut(..bytes.len())?.copy_from_slice(bytes);
        let value = u128::from_le_bytes(wide);
        Some(match declaration {
            "bool" => Value::text(if value == 0 { "no" } else { "yes" }),
            "()" => Value::text("nothing"),
            "f32" => Value::text(f32::from_bits(value as u32).to_string()),
            "f64" => Value::text(f64::from_bits(value as u64).to_string()),
            signed if signed.starts_with('i') => {
                let unused = 128 - 8 * u32::from(size);
                Value::text(((value << unused) as i128 >> unused).to_string())
            }
            _ => Value::Amount { value, decimals: 0 },
        })
    }

    fn number(&mut self, width: u8) -> Option<u64> {
        let mut wide = [0; 8];
        let bytes = self.take(usize::from(width))?;
        wide.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(u64::from_le_bytes(wide))
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(len)?;
        self.rest = rest;
        Some(taken)
    }

    fn definition(&self, declaration: &str) -> Option<&'a Definition> {
        self.schema.get_definition(declaration)
    }
}

fn declared(fields: &Fields) -> Vec<&Declaration> {
    match fields {
        Fields::NamedFields(fields) => fields.iter().map(|(_, of)| of).collect(),
        Fields::UnnamedFields(fields) => fields.iter().collect(),
        Fields::Empty => Vec::new(),
    }
}

// A reader refuses a list nested past `MAX_DEPTH`, so one there says how many it holds.
fn list(items: Vec<Value>, depth: u32) -> Value {
    match depth < MAX_DEPTH {
        true => Value::List(items),
        false => Value::text(format!("{} items", items.len())),
    }
}

// `AddKey` reads `Add key`.
fn words(name: &str) -> String {
    let mut words = String::new();
    for (at, letter) in name.chars().enumerate() {
        match (at, letter.is_uppercase()) {
            (0, _) => words.push(letter),
            (_, true) => {
                words.push(' ');
                words.extend(letter.to_lowercase());
            }
            (_, false) => words.push(letter),
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use borsh::BorshDeserialize;

    use super::*;

    #[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    enum Op {
        Clear = 0,
        AddKey {
            account_number: u64,
            key: Vec<u8>,
            label: Option<String>,
            until: Until,
            step: i32,
        } = 4,
        Swap(Pair, Vec<(u8, bool)>) = 5,
        Nested(Vec<Vec<Vec<Vec<Vec<u16>>>>>) = 6,
    }

    #[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
    enum Until {
        Forever,
        Height(u64),
    }

    #[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
    struct Pair {
        from: [u8; 4],
        to: String,
    }

    fn named(description: &Description) -> Vec<(&str, Value)> {
        let fields = description.fields.iter();
        fields
            .map(|field| (field.label.as_str(), field.value.clone()))
            .collect()
    }

    #[test]
    fn an_ops_variant_is_its_title_and_each_field_is_named_as_it_is_written() {
        assert_eq!(of(&Op::Clear).title, "Clear");
        assert!(of(&Op::Clear).fields.is_empty());
        let added = of(&Op::AddKey {
            account_number: 7,
            key: vec![1, 2],
            label: None,
            until: Until::Height(9),
            step: -3,
        });
        assert_eq!(added.title, "Add key");
        assert_eq!(
            named(&added),
            [
                ("account number", Value::count(7)),
                ("key", Value::bytes(&[1, 2])),
                ("label", Value::text("none")),
                (
                    "until",
                    Value::List(vec![Value::text("Height"), Value::count(9)])
                ),
                ("step", Value::text("-3")),
            ]
        );
    }

    #[test]
    fn a_struct_a_variant_holds_gives_its_own_fields() {
        let pair = Pair {
            from: [9; 4],
            to: "ada".into(),
        };
        let swapped = of(&Op::Swap(pair, vec![(1, true)]));
        assert_eq!(
            named(&swapped),
            [
                ("from", Value::bytes(&[9; 4])),
                ("to", Value::text("ada")),
                (
                    "value",
                    Value::List(vec![Value::List(vec![Value::count(1), Value::text("yes")])])
                ),
            ]
        );
    }

    #[test]
    fn a_list_deeper_than_a_reader_takes_says_what_it_holds_and_still_reads() {
        let deep = of(&Op::Nested(vec![vec![vec![vec![vec![1, 2]]]]]));
        let read = Description::decode(&borsh::to_vec(&deep).unwrap());
        assert_eq!(read.as_ref(), Some(&deep));
        assert!(format!("{deep:?}").contains("2 items"));
    }
}
